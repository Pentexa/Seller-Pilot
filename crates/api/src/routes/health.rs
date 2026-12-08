//! Sağlık uçları.

use axum::extract::State;
use axum::http::StatusCode;

use crate::AppState;

/// Süreç ayakta mı? Bağımlılıkları kontrol etmez.
pub async fn healthz() -> &'static str {
    "ok"
}

/// Veritabanı erişilebilir mi? Değilse 503.
pub async fn readyz(State(state): State<AppState>) -> StatusCode {
    match sqlx::query("SELECT 1").execute(&state.pool).await {
        Ok(_) => StatusCode::OK,
        Err(error) => {
            tracing::error!(%error, "hazırlık kontrolü başarısız");
            StatusCode::SERVICE_UNAVAILABLE
        }
    }
}
