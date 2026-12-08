//! Trendyol pazaryeri istemcisi: onaylı eylemi ilan → barkod → HTTP yazımına çevirir.

use sellerpilot_connectors::trendyol::TrendyolHttpClient;
use sellerpilot_domain::{ApprovedProposal, DomainError, ProposedAction};
use sellerpilot_executor::MarketplaceClient;
use sellerpilot_store::ListingRepo;

/// Trendyol pazaryeri istemcisi.
///
/// Tenant, yürütülecek önerinin kendisinde taşınır; her sorgu o tenant
/// filtresiyle yapılır (AGENTS.md madde 5).
pub struct TrendyolMarketplaceClient {
    listings: ListingRepo,
    http: TrendyolHttpClient,
}

impl TrendyolMarketplaceClient {
    /// İstemciyi kurar.
    #[must_use]
    pub fn new(listings: ListingRepo, http: TrendyolHttpClient) -> Self {
        Self { listings, http }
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

                // Liste fiyatı şimdilik satış fiyatına eşit; ayrı liste fiyatı
                // modeli eklendiğinde buradan ayrılacak.
                self.http
                    .update_price_and_stock(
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
