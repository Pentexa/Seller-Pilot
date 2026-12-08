//! SellerPilot HTTP API'si (Axum).
//!
//! `build_router` uygulamayı test edilebilir biçimde dışa açar; `main.rs` yalnızca
//! yapılandırma, bağlantı havuzu ve sunucuyu başlatır.

pub mod error;
pub mod routes;
pub mod state;

pub use error::ApiError;
pub use routes::build_router;
pub use state::AppState;
