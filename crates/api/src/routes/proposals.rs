//! Öneri uçları: oluşturma, onaylama, listeleme.

use std::str::FromStr;

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use rust_decimal::Decimal;
use sellerpilot_domain::{
    Currency, DomainError, ListingId, Money, ProposalId, ProposalStatus, ProposedAction,
};
use sellerpilot_rules::{GuardrailDecision, PriceChange, ProposalGenerator};
use sellerpilot_store::PriceProposal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::dto::MoneyDto;
use super::extractors::{AuthTenant, UserHeader};
use crate::{ApiError, AppState};

/// `POST /api/proposals` gövdesi.
#[derive(Debug, Deserialize)]
pub struct CreateProposalRequest {
    listing_id: Uuid,
    /// Ondalık tutar metni, örn. `"100.00"`.
    amount: String,
    /// ISO 4217 kodu.
    currency: String,
}

/// `POST /api/proposals` - taslak fiyat önerisi oluşturur.
///
/// Gerçek üründe öneriler AI işlerinden doğar; bu uç panel ve testler içindir.
pub async fn create_proposal(
    State(state): State<AppState>,
    AuthTenant(tenant): AuthTenant,
    Json(request): Json<CreateProposalRequest>,
) -> Result<(StatusCode, Json<ProposalDto>), ApiError> {
    let amount = Decimal::from_str(&request.amount)
        .map_err(|_| DomainError::InvalidAmount(request.amount.clone()))?;
    let currency = Currency::from_code(&request.currency)
        .ok_or(DomainError::InvariantViolated("bilinmeyen para birimi"))?;
    let price = Money::new(amount, currency)?;

    let proposal = state
        .proposals
        .create_draft(&tenant, ListingId::from_uuid(request.listing_id), price)
        .await?;

    Ok((StatusCode::CREATED, Json(ProposalDto::from(proposal))))
}

/// `POST /api/proposals/{id}/approve` - öneriyi onaylar ve outbox'a yazar.
///
/// Maliyet biliniyorsa onaydan önce guardrail çalışır; reddedilirse 422 döner.
pub async fn approve_proposal(
    State(state): State<AppState>,
    AuthTenant(tenant): AuthTenant,
    UserHeader(user): UserHeader,
    Path(id): Path<Uuid>,
) -> Result<Json<ProposalDto>, ApiError> {
    let proposal_id = ProposalId::from_uuid(id);
    let proposal = state
        .proposals
        .find(&tenant, proposal_id)
        .await?
        .ok_or(DomainError::NotFound("öneri"))?;

    if let Some(listing) = state.listings.find(&tenant, proposal.listing).await?
        && let Some(cost) = listing.cost
    {
        let change = PriceChange::new(listing.price, proposal.price, cost)?;
        if let GuardrailDecision::Rejected(reason) = state.guardrail.evaluate(&change) {
            return Err(ApiError::GuardrailRejected(format!("{reason:?}")));
        }
    }

    let proposal = state.proposals.approve(&tenant, proposal_id, user).await?;
    Ok(Json(ProposalDto::from(proposal)))
}

/// `POST /api/proposals/{id}/reject` - öneriyi reddeder (outbox'a yazmaz).
pub async fn reject_proposal(
    State(state): State<AppState>,
    AuthTenant(tenant): AuthTenant,
    UserHeader(user): UserHeader,
    Path(id): Path<Uuid>,
) -> Result<Json<ProposalDto>, ApiError> {
    let proposal = state
        .proposals
        .reject(&tenant, ProposalId::from_uuid(id), user)
        .await?;
    Ok(Json(ProposalDto::from(proposal)))
}

/// `POST /api/proposals/generate` - ilanlar için deterministik öneri üretir.
pub async fn generate_proposals(
    State(state): State<AppState>,
    AuthTenant(tenant): AuthTenant,
) -> Result<Json<GenerateReport>, ApiError> {
    let listings = state.listings.list(&tenant, 500).await?;
    let scanned = listings.len();
    let mut created = 0usize;

    for listing in &listings {
        if let Some(ProposedAction::UpdatePrice {
            listing: target,
            new_price,
        }) = state.margin_protector.generate(listing)?
        {
            state
                .proposals
                .create_draft(&tenant, target, new_price)
                .await?;
            created = created.saturating_add(1);
        }
    }

    Ok(Json(GenerateReport { scanned, created }))
}

/// Öneri üretim turunun özeti.
#[derive(Debug, Serialize)]
pub struct GenerateReport {
    /// Taranan ilan sayısı.
    pub scanned: usize,
    /// Oluşturulan taslak öneri sayısı.
    pub created: usize,
}

/// Listeleme parametreleri.
#[derive(Debug, Deserialize)]
pub struct ListProposalsParams {
    status: Option<String>,
    limit: Option<i64>,
}

/// `GET /api/proposals?status=draft` - tenant'ın önerilerini listeler.
pub async fn list_proposals(
    State(state): State<AppState>,
    AuthTenant(tenant): AuthTenant,
    Query(params): Query<ListProposalsParams>,
) -> Result<Json<Vec<ProposalDto>>, ApiError> {
    let status = match params.status.as_deref() {
        None => ProposalStatus::Draft,
        Some(raw) => ProposalStatus::from_code(raw)
            .ok_or(DomainError::InvariantViolated("bilinmeyen öneri durumu"))?,
    };
    let limit = params.limit.unwrap_or(50).clamp(1, 200);

    let proposals = state
        .proposals
        .list_by_status(&tenant, status, limit)
        .await?;
    Ok(Json(proposals.into_iter().map(ProposalDto::from).collect()))
}

/// Önerinin API temsili.
#[derive(Debug, Serialize)]
pub struct ProposalDto {
    pub id: Uuid,
    pub listing_id: Uuid,
    pub price: MoneyDto,
    pub status: &'static str,
}

impl From<PriceProposal> for ProposalDto {
    fn from(proposal: PriceProposal) -> Self {
        Self {
            id: proposal.id.as_uuid(),
            listing_id: proposal.listing.as_uuid(),
            price: proposal.price.into(),
            status: proposal.status.code(),
        }
    }
}
