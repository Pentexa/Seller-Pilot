//! Kalıcı katman: Postgres erişimi (SQLx).
//!
//! Her repo fonksiyonu `&TenantId` alır; tenant filtresi olmayan sorgu yoktur
//! (`AGENTS.md` madde 5).

pub mod ai_usage;
pub mod api_keys;
pub mod credentials;
pub mod dead_letters;
pub mod listings;
pub mod orders;
pub mod outbox;
pub mod proposals;
pub mod tenants;

pub use ai_usage::{AiUsageRecord, AiUsageRepo};
pub use api_keys::{ApiKeyInfo, ApiKeyRepo, CreatedApiKey};
pub use credentials::{CredentialsInfo, CredentialsRepo, MarketplaceCredentials};
pub use dead_letters::{DeadLetterRecord, DeadLetterRepo};
pub use listings::ListingRepo;
pub use orders::OrderRepo;
pub use outbox::{OutboxItem, OutboxRepo};
pub use proposals::{PriceProposal, ProposalRepo};
pub use tenants::{Tenant, TenantRepo};

use sellerpilot_domain::DomainError;

/// SQL hatasını loglanabilir ama sızdırılamaz domain hatasına çevirir.
pub(crate) fn map_sqlx_error(error: sqlx::Error) -> DomainError {
    // Ayrıntı loglarda kalır; API'ye yalnızca opak hata gider.
    tracing::error!(error = %error, "veritabanı hatası");
    DomainError::Database
}
