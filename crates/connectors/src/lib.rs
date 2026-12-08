//! Pazaryeri adaptörleri: ham veri → kanonik model.
//!
//! Her pazaryeri bir [`MarketplaceConnector`] implementasyonudur; üst katmanlar
//! yalnızca kanonik modeli görür.

pub mod raw;
pub mod trendyol;

pub use raw::RawPayload;
pub use trendyol::TrendyolConnector;

use sellerpilot_domain::{DomainError, Listing, Marketplace, Order, TenantId};

/// Bir pazaryerinin ham verisini kanonik modele çeviren adaptör.
pub trait MarketplaceConnector {
    /// Bu adaptörün pazaryeri.
    fn marketplace(&self) -> Marketplace;

    /// Ham sipariş sayfasını kanonik siparişlere çevirir.
    ///
    /// Ya hep ya hiç: tek bir bozuk kayıt tüm sayfayı hataya düşürür.
    fn normalize_orders(
        &self,
        tenant: &TenantId,
        raw: &RawPayload,
    ) -> Result<Vec<Order>, DomainError>;

    /// Ham ürün sayfasını kanonik ilanlara çevirir.
    ///
    /// Ya hep ya hiç: tek bir bozuk kayıt tüm sayfayı hataya düşürür.
    fn normalize_products(
        &self,
        tenant: &TenantId,
        raw: &RawPayload,
    ) -> Result<Vec<Listing>, DomainError>;
}
