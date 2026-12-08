//! Pazaryeri ürünlerini çekip ilan tablosunu tazeleyen senkron görevi.

use sellerpilot_connectors::trendyol::TrendyolHttpClient;
use sellerpilot_connectors::{MarketplaceConnector, TrendyolConnector};
use sellerpilot_domain::{DomainError, TenantId};
use sellerpilot_store::ListingRepo;

/// Trendyol ürün senkronu.
///
/// Tenant istemciye kurulumda sabitlenir; her istek ve yazma o tenant
/// filtresiyle yapılır (AGENTS.md madde 5).
pub struct TrendyolProductSync {
    tenant: TenantId,
    http: TrendyolHttpClient,
    listings: ListingRepo,
}

impl TrendyolProductSync {
    /// Görevi kurar.
    #[must_use]
    pub fn new(tenant: TenantId, http: TrendyolHttpClient, listings: ListingRepo) -> Self {
        Self {
            tenant,
            http,
            listings,
        }
    }

    /// Tek sayfayı çeker, normalize eder ve toplu yazar; yazılan ilan sayısını döner.
    pub async fn sync_page(&self, page: u32, size: u32) -> Result<u64, DomainError> {
        let raw = self.http.fetch_products(page, size).await?;
        let listings = TrendyolConnector.normalize_products(&self.tenant, &raw)?;
        self.listings.upsert_many(&self.tenant, &listings).await
    }
}
