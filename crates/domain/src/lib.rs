//! Metargon kanonik domain modeli.
//!
//! Bu crate saf Rust'tır: ağ, veritabanı veya async bağımlılığı içermez.
//! Kimlikler Newtype, para `Decimal` tabanlıdır (bkz. `AGENTS.md`).

pub mod error;
pub mod ids;
pub mod listing;
pub mod marketplace;
pub mod money;
pub mod order;
pub mod proposal;

pub use error::DomainError;
pub use ids::{ListingId, OrderId, ProposalId, TenantId, UserId};
pub use listing::Listing;
pub use marketplace::Marketplace;
pub use money::{Currency, Money};
pub use order::{Order, OrderLine, OrderStatus};
pub use proposal::{ApprovedProposal, DraftProposal, ProposalStatus, ProposedAction};
