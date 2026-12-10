//! API anahtarı yönetimi: kendi anahtarlarını listele, üret, iptal et.
//!
//! Tüm uçlar bearer anahtarıyla kimlik doğrulanmış tenant adına çalışır.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use sellerpilot_domain::DomainError;
use sellerpilot_store::ApiKeyInfo;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

use super::extractors::AuthTenant;
use crate::{ApiError, AppState};

/// `POST /api/keys` gövdesi.
#[derive(Debug, Deserialize)]
pub struct CreateKeyRequest {
    label: String,
}

/// `GET /api/keys` - tenant'ın anahtarlarını listeler (özet dönmez).
pub async fn list_keys(
    State(state): State<AppState>,
    AuthTenant(tenant): AuthTenant,
) -> Result<Json<Vec<KeyDto>>, ApiError> {
    let keys = state.api_keys.list(&tenant, 200).await?;
    Ok(Json(keys.into_iter().map(KeyDto::from).collect()))
}

/// `POST /api/keys` - yeni anahtar üretir.
///
/// Düz metin anahtar yalnızca bu yanıtta döner; sonra bir daha gösterilemez.
pub async fn create_key(
    State(state): State<AppState>,
    AuthTenant(tenant): AuthTenant,
    Json(request): Json<CreateKeyRequest>,
) -> Result<(StatusCode, Json<CreatedKeyDto>), ApiError> {
    let created = state.api_keys.create(&tenant, &request.label).await?;
    Ok((
        StatusCode::CREATED,
        Json(CreatedKeyDto {
            id: created.id,
            label: created.label,
            api_key: created.plaintext,
        }),
    ))
}

/// `POST /api/keys/{id}/revoke` - anahtarı iptal eder.
pub async fn revoke_key(
    State(state): State<AppState>,
    AuthTenant(tenant): AuthTenant,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    if !state.api_keys.revoke(&tenant, id).await? {
        return Err(DomainError::NotFound("anahtar").into());
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Anahtar meta verisi.
#[derive(Debug, Serialize)]
pub struct KeyDto {
    pub id: Uuid,
    pub label: String,
    #[serde(with = "time::serde::rfc3339::option")]
    pub revoked_at: Option<OffsetDateTime>,
}

impl From<ApiKeyInfo> for KeyDto {
    fn from(info: ApiKeyInfo) -> Self {
        Self {
            id: info.id,
            label: info.label,
            revoked_at: info.revoked_at,
        }
    }
}

/// Yeni üretilen anahtar (düz metin bir kez).
#[derive(Debug, Serialize)]
pub struct CreatedKeyDto {
    pub id: Uuid,
    pub label: String,
    pub api_key: String,
}
