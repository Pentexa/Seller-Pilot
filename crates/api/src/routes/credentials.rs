//! Pazaryeri kimlik bilgisi uçları.
//!
//! Sırlar asla yanıt olarak dönmez; yalnızca yazılır ve maskelenmiş meta veri listelenir.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use sellerpilot_domain::{DomainError, Marketplace};
use sellerpilot_store::CredentialsInfo;
use sellerpilot_store::credentials::MarketplaceCredentials;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use super::extractors::AuthTenant;
use crate::{ApiError, AppState};

/// `PUT /api/marketplace-credentials/{marketplace}` gövdesi.
#[derive(Debug, Deserialize)]
pub struct UpsertCredentialsRequest {
    seller_id: i64,
    api_key: String,
    api_secret: String,
}

/// `PUT /api/marketplace-credentials/{marketplace}` - kimlik bilgilerini yazar.
pub async fn upsert_credentials(
    State(state): State<AppState>,
    AuthTenant(tenant): AuthTenant,
    Path(marketplace): Path<String>,
    Json(request): Json<UpsertCredentialsRequest>,
) -> Result<Json<ConfiguredCredentialsDto>, ApiError> {
    let marketplace = parse_marketplace(&marketplace)?;
    let credentials = MarketplaceCredentials::new(
        tenant,
        marketplace,
        request.seller_id,
        request.api_key,
        request.api_secret,
    )?;
    state.credentials.upsert(&credentials).await?;

    Ok(Json(ConfiguredCredentialsDto {
        marketplace: marketplace.code(),
        seller_id: credentials.seller_id,
    }))
}

/// `GET /api/marketplace-credentials` - yapılandırılmış pazaryerlerini listeler (sır yok).
pub async fn list_credentials(
    State(state): State<AppState>,
    AuthTenant(tenant): AuthTenant,
) -> Result<Json<Vec<CredentialsInfoDto>>, ApiError> {
    let infos = state.credentials.list_info(&tenant).await?;
    Ok(Json(
        infos.into_iter().map(CredentialsInfoDto::from).collect(),
    ))
}

/// `DELETE /api/marketplace-credentials/{marketplace}` - kimlik bilgilerini siler.
pub async fn delete_credentials(
    State(state): State<AppState>,
    AuthTenant(tenant): AuthTenant,
    Path(marketplace): Path<String>,
) -> Result<StatusCode, ApiError> {
    let marketplace = parse_marketplace(&marketplace)?;
    if !state.credentials.delete(&tenant, marketplace).await? {
        return Err(DomainError::NotFound("kimlik bilgisi").into());
    }
    Ok(StatusCode::NO_CONTENT)
}

fn parse_marketplace(raw: &str) -> Result<Marketplace, ApiError> {
    Marketplace::from_code(raw)
        .ok_or_else(|| DomainError::InvariantViolated("bilinmeyen pazaryeri").into())
}

/// Yazılan kimlik bilgisinin özeti (sırlar yok).
#[derive(Debug, Serialize)]
pub struct ConfiguredCredentialsDto {
    pub marketplace: &'static str,
    pub seller_id: i64,
}

/// Listelenen kimlik bilgisi meta verisi.
#[derive(Debug, Serialize)]
pub struct CredentialsInfoDto {
    pub marketplace: &'static str,
    pub seller_id: i64,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

impl From<CredentialsInfo> for CredentialsInfoDto {
    fn from(info: CredentialsInfo) -> Self {
        Self {
            marketplace: info.marketplace.code(),
            seller_id: info.seller_id,
            updated_at: info.updated_at,
        }
    }
}
