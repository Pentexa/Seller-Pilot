//! API hata modeli: domain hatalarını HTTP yanıtlarına eşler.
//!
//! İç ayrıntı (SQL metni, bağlantı bilgisi) asla istemciye sızmaz.

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use sellerpilot_domain::DomainError;
use serde_json::json;
use thiserror::Error;

/// API katmanının hata tipi.
#[derive(Debug, Error)]
pub enum ApiError {
    /// `Authorization: Bearer` başlığı yok.
    #[error("Authorization: Bearer <api-key> başlığı gerekli")]
    MissingApiKey,
    /// API anahtarı tanınmadı veya iptal edilmiş.
    #[error("API anahtarı geçersiz")]
    InvalidApiKey,
    /// `X-User-Id` başlığı yok.
    #[error("X-User-Id başlığı gerekli")]
    MissingUser,
    /// `X-User-Id` bir UUID değil.
    #[error("X-User-Id geçersiz")]
    InvalidUser,
    /// Guardrail fiyatı reddetti.
    #[error("guardrail reddetti: {0}")]
    GuardrailRejected(String),
    /// LLM yapılandırılmamış.
    #[error("LLM yapılandırılmamış")]
    LlmNotConfigured,
    /// AI bütçesi yetersiz.
    #[error("AI bütçesi yetersiz: kalan {remaining} mikro-USD, tahmini {estimated}")]
    AiBudgetExceeded {
        /// Kalan bütçe (mikro-USD).
        remaining: i64,
        /// Tahmini maliyet (mikro-USD).
        estimated: i64,
    },
    /// Domain hatası.
    #[error(transparent)]
    Domain(#[from] DomainError),
    /// Veritabanı erişilemez.
    #[error("veritabanı hatası")]
    Database,
}

impl From<sqlx::Error> for ApiError {
    fn from(error: sqlx::Error) -> Self {
        tracing::error!(%error, "veritabanı hatası");
        Self::Database
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, message) = match &self {
            Self::MissingApiKey | Self::MissingUser => (StatusCode::UNAUTHORIZED, self.to_string()),
            Self::InvalidApiKey | Self::InvalidUser => (StatusCode::UNAUTHORIZED, self.to_string()),
            Self::GuardrailRejected(_) => (StatusCode::UNPROCESSABLE_ENTITY, self.to_string()),
            Self::AiBudgetExceeded { .. } => (StatusCode::UNPROCESSABLE_ENTITY, self.to_string()),
            Self::LlmNotConfigured => (StatusCode::SERVICE_UNAVAILABLE, self.to_string()),
            Self::Database | Self::Domain(DomainError::Database) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "sunucu hatası".to_owned(),
            ),
            Self::Domain(DomainError::NotFound(_)) => (StatusCode::NOT_FOUND, self.to_string()),
            Self::Domain(DomainError::Conflict(_)) => (StatusCode::CONFLICT, self.to_string()),
            Self::Domain(error) => (StatusCode::UNPROCESSABLE_ENTITY, error.to_string()),
        };
        (status, Json(json!({ "error": message }))).into_response()
    }
}
