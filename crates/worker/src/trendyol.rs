//! Trendyol pazaryeri istemcisi: onaylı eylemi ilan → barkod → HTTP yazımına çevirir.
//!
//! Tenant kimlik bilgileri veritabanından çözülür; her sorgu önerinin tenant'ı
//! ile filtrelenir (AGENTS.md madde 5).

use std::time::Duration;

use sellerpilot_connectors::trendyol::{TrendyolConfig, TrendyolHttpClient};
use sellerpilot_domain::{ApprovedProposal, DomainError, Marketplace, ProposedAction, TenantId};
use sellerpilot_executor::MarketplaceClient;
use sellerpilot_store::{CredentialsRepo, ListingRepo};

/// Trendyol pazaryeri istemcisi.
pub struct TrendyolMarketplaceClient {
    listings: ListingRepo,
    credentials: CredentialsRepo,
    base_url: String,
    timeout: Duration,
}

impl TrendyolMarketplaceClient {
    /// İstemciyi kurar.
    #[must_use]
    pub fn new(
        listings: ListingRepo,
        credentials: CredentialsRepo,
        base_url: impl Into<String>,
        timeout: Duration,
    ) -> Self {
        Self {
            listings,
            credentials,
            base_url: base_url.into(),
            timeout,
        }
    }

    /// Tenant'ın Trendyol bağlantısını kurar.
    async fn http_for(&self, tenant: &TenantId) -> Result<TrendyolHttpClient, DomainError> {
        let credentials = self
            .credentials
            .get(tenant, Marketplace::Trendyol)
            .await?
            .ok_or(DomainError::NotFound("pazaryeri kimlik bilgisi"))?;
        let seller_id = u64::try_from(credentials.seller_id)
            .map_err(|_| DomainError::InvariantViolated("seller_id pozitif olmalı"))?;
        let config = TrendyolConfig::new(
            self.base_url.clone(),
            credentials.api_key,
            credentials.api_secret,
            seller_id,
            self.timeout,
        )?;
        TrendyolHttpClient::new(config)
    }
}

impl MarketplaceClient for TrendyolMarketplaceClient {
    async fn execute(&self, proposal: &ApprovedProposal) -> Result<(), DomainError> {
        match proposal.action() {
            ProposedAction::UpdatePrice { listing, new_price } => {
                let record = self
                    .listings
                    .find(&proposal.tenant(), *listing)
                    .await?
                    .ok_or(DomainError::NotFound("ilan"))?;

                let http = self.http_for(&proposal.tenant()).await?;

                // Liste fiyatı şimdilik satış fiyatına eşit; ayrı liste fiyatı
                // modeli eklendiğinde buradan ayrılacak.
                http.update_price_and_stock(
                    &record.barcode,
                    record.quantity,
                    *new_price,
                    *new_price,
                )
                .await
            }
            _ => Err(DomainError::MarketplacePermanent(
                "Trendyol istemcisi bu eylemi desteklemiyor".to_owned(),
            )),
        }
    }
}
