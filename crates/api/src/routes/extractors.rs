//! İstek çıkarıcıları: tenant ve kullanıcı kimliği.
//!
//! Geçici: gerçek kimlik doğrulaması gelene kadar başlıklardan okunur.

use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use sellerpilot_domain::{TenantId, UserId};
use uuid::Uuid;

use crate::ApiError;

/// `X-Tenant-Id: <uuid>` başlığı.
pub struct TenantHeader(pub TenantId);

impl<S> FromRequestParts<S> for TenantHeader
where
    S: Send + Sync,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        let raw = parts
            .headers
            .get("x-tenant-id")
            .ok_or(ApiError::MissingTenant)?
            .to_str()
            .map_err(|_| ApiError::InvalidTenant)?;
        let uuid = Uuid::parse_str(raw).map_err(|_| ApiError::InvalidTenant)?;
        Ok(Self(TenantId::from_uuid(uuid)))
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
