//! Pazaryeri istemcisi sözleşmesi.
//!
//! Hatalar tek çıkış noktası olan [`DomainError`] üzerinden taşınır
//! (`AGENTS.md` madde 1): geçici hatalar yeniden denenir, kalıcılar DLQ'ya gider.

use std::future::Future;

use sellerpilot_domain::{ApprovedProposal, DomainError};

/// Onaylı bir eylemi pazaryerine uygulayan istemci.
pub trait MarketplaceClient: Send + Sync {
    /// Eylemi uygular. Yalnızca pazaryeri gerçekten kabul ettiğinde `Ok` dönmelidir.
    ///
    /// Geçici arıza [`DomainError::MarketplaceTransient`], kalıcı hata
    /// [`DomainError::MarketplacePermanent`] ile bildirilir.
    fn execute(
        &self,
        proposal: &ApprovedProposal,
    ) -> impl Future<Output = Result<(), DomainError>> + Send;
}
