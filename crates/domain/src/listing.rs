//! Kanonik ilan modeli: bir satıcının pazaryerindeki bir ürünü.

use crate::{ListingId, Marketplace, Money, TenantId};

/// Bir pazaryeri ilanı.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listing {
    /// İç kimlik.
    pub id: ListingId,
    /// İzolasyon sınırı.
    pub tenant: TenantId,
    /// Kaynak pazaryeri.
    pub marketplace: Marketplace,
    /// Fiyat/stok yazımında kullanılan barkod (SKU).
    pub barcode: String,
    /// İlan başlığı.
    pub title: String,
    /// Güncel satış fiyatı.
    pub price: Money,
    /// Güncel stok adedi.
    pub quantity: u32,
    /// Birim maliyet (satıcı girmişse). Bilinmiyorsa `None`.
    pub cost: Option<Money>,
}
