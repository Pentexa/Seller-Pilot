//! İstek çıkarıcıları: kimlik doğrulama.
//!
//! `Authorization: Bearer <api-key>` başlığı tenant'a çözülür (anahtarın
//! yalnızca SHA-256 özeti saklanır). Kullanıcı kimliği şimdilik `X-User-Id`
//! başlığından okunur; oturum tabanlı kimlik doğrulama sonra gelecek.

use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use sellerpilot_domain::{TenantId, UserId};
use uuid::Uuid;

use crate::{ApiError, AppState};

/// Kimliği doğrulanmış tenant (API anahtarından çözülür).
pub struct AuthTenant(pub TenantId);

impl FromRequestParts<AppState> for AuthTenant {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let header = parts
            .headers
            .get("authorization")
            .ok_or(ApiError::MissingApiKey)?
            .to_str()
            .map_err(|_| ApiError::InvalidApiKey)?;
        let token = header
            .strip_prefix("Bearer ")
            .ok_or(ApiError::InvalidApiKey)?;

        let tenant = state
            .api_keys
            .tenant_for_key(token.trim())
            .await?
            .ok_or(ApiError::InvalidApiKey)?;
        Ok(Self(tenant))
    }
}

/// `X-User-Id: <uuid>` başlığı.
pub struct UserHeader(pub UserId);

impl<S> FromRequestParts<S> for UserHeader
where
    S: Send + Sync,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        let raw = parts
            .headers
            .get("x-user-id")
            .ok_or(ApiError::MissingUser)?
            .to_str()
            .map_err(|_| ApiError::InvalidUser)?;
        let uuid = Uuid::parse_str(raw).map_err(|_| ApiError::InvalidUser)?;
        Ok(Self(UserId::from_uuid(uuid)))
    }
}
