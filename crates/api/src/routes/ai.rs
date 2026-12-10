//! AI destekli öneri ucu: LLM çağrısı, maliyet defteri ve guardrail.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use sellerpilot_ai::{
    BudgetDecision, TokenUsage, build_price_optimization_prompt, check_budget, cost_micros,
    parse_price_suggestion,
};
use sellerpilot_domain::{DomainError, ListingId};
use sellerpilot_rules::{GuardrailDecision, PriceChange};
use sellerpilot_store::AiUsageRecord;
use serde::{Deserialize, Serialize};
use time::{OffsetDateTime, Time};
use uuid::Uuid;

use super::extractors::AuthTenant;
use super::proposals::ProposalDto;
use crate::{ApiError, AppState};

/// `POST /api/proposals/generate-ai` gövdesi.
#[derive(Debug, Deserialize)]
pub struct GenerateAiRequest {
    listing_id: Uuid,
}

/// LLM ile fiyat önerisi üretir, maliyeti deftere yazar ve taslak öneri oluşturur.
pub async fn generate_ai_proposal(
    State(state): State<AppState>,
    AuthTenant(tenant): AuthTenant,
    Json(request): Json<GenerateAiRequest>,
) -> Result<(StatusCode, Json<ProposalDto>), ApiError> {
    let Some(llm) = &state.llm else {
        return Err(ApiError::LlmNotConfigured);
    };

    let listing = state
        .listings
        .find(&tenant, ListingId::from_uuid(request.listing_id))
        .await?
        .ok_or(DomainError::NotFound("ilan"))?;

    let prompt = build_price_optimization_prompt(&listing, &llm.model, 1024);

    // Kota kapısı: kaba tahmin (yaklaşık girdi tokenı + maksimum çıktı).
    let month_start = month_start()?;
    let remaining = state
        .ai_usage
        .remaining_micros(&tenant, month_start)
        .await?;
    let prompt_chars = prompt.system.len().saturating_add(prompt.user.len());
    let estimated = cost_micros(
        TokenUsage {
            // ~4 karakter/token kaba tahmini.
            input_tokens: i64::try_from(prompt_chars).unwrap_or(i64::MAX) / 4,
            output_tokens: i64::from(prompt.max_output_tokens),
        },
        llm.price,
    )?;
    if let BudgetDecision::Rejected {
        remaining_micros,
        estimated_micros,
    } = check_budget(remaining, estimated)?
    {
        return Err(ApiError::AiBudgetExceeded {
            remaining: remaining_micros,
            estimated: estimated_micros,
        });
    }

    let response = llm.client.complete_boxed(&prompt).await?;
    let cost = cost_micros(response.usage, llm.price)?;
    state
        .ai_usage
        .record(&AiUsageRecord::new(
            tenant,
            "price_suggestion",
            llm.model.clone(),
            response.usage.input_tokens,
            response.usage.output_tokens,
            cost,
        )?)
        .await?;

    let new_price = parse_price_suggestion(&response.text, listing.price.currency())?;

    // Onay öncesi guardrail (yalnızca maliyet biliniyorsa).
    if let Some(cost_price) = listing.cost {
        let change = PriceChange::new(listing.price, new_price, cost_price)?;
        if let GuardrailDecision::Rejected(reason) = state.guardrail.evaluate(&change) {
            return Err(ApiError::GuardrailRejected(format!("{reason:?}")));
        }
    }

    let draft = state
        .proposals
        .create_draft(&tenant, listing.id, new_price)
        .await?;
    Ok((StatusCode::CREATED, Json(ProposalDto::from(draft))))
}

/// `GET /api/ai/usage` - bu ayın AI harcaması ve kalan bütçe.
pub async fn ai_usage(
    State(state): State<AppState>,
    AuthTenant(tenant): AuthTenant,
) -> Result<Json<AiUsageDto>, ApiError> {
    let month_start = month_start()?;
    let spent_micros = state.ai_usage.spent_micros(&tenant, month_start).await?;
    let remaining_micros = state
        .ai_usage
        .remaining_micros(&tenant, month_start)
        .await?;
    Ok(Json(AiUsageDto {
        spent_micros,
        remaining_micros,
    }))
}

/// AI kullanım özeti (mikro-USD).
#[derive(Debug, Serialize)]
pub struct AiUsageDto {
    /// Bu ay harcanan.
    pub spent_micros: i64,
    /// Kalan bütçe; kota tanımlı değilse `null`.
    pub remaining_micros: Option<i64>,
}

/// İçinde bulunulan ayın UTC başlangıcı.
fn month_start() -> Result<OffsetDateTime, DomainError> {
    OffsetDateTime::now_utc()
        .replace_day(1)
        .map(|at| at.replace_time(Time::MIDNIGHT))
        .map_err(|_| DomainError::InvariantViolated("ay başı hesaplanamadı"))
}
