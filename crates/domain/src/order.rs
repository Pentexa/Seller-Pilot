//! Kanonik sipariş modeli: pazaryeri bağımsız.

use std::num::NonZeroU32;

use time::OffsetDateTime;

use crate::{Marketplace, Money, OrderId, TenantId};

/// Pazaryeri bağımsız sipariş durumu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OrderStatus {
    Created,
    Picking,
    Invoiced,
    Shipped,
    Delivered,
    Undelivered,
    Returned,
    Cancelled,
    /// Eşlenmemiş pazaryeri durumu; veri kaybı olmasın diye ham hâliyle saklanır.
    Other(String),
}

impl OrderStatus {
    /// Kanonik kod (DB'de saklanan metin).
    #[must_use]
    pub fn code(&self) -> &str {
        match self {
            Self::Created => "created",
            Self::Picking => "picking",
            Self::Invoiced => "invoiced",
            Self::Shipped => "shipped",
            Self::Delivered => "delivered",
            Self::Undelivered => "undelivered",
            Self::Returned => "returned",
            Self::Cancelled => "cancelled",
            Self::Other(raw) => raw,
        }
    }

    /// Koddan durum; bilinmeyen kod `Other` olarak korunur.
    #[must_use]
    pub fn from_code(code: &str) -> Self {
        match code {
            "created" => Self::Created,
            "picking" => Self::Picking,
            "invoiced" => Self::Invoiced,
            "shipped" => Self::Shipped,
            "delivered" => Self::Delivered,
            "undelivered" => Self::Undelivered,
            "returned" => Self::Returned,
            "cancelled" => Self::Cancelled,
            other => Self::Other(other.to_owned()),
        }
    }
}

/// Sipariş satırı.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OrderLine {
    /// Pazaryerindeki satır kimliği.
    pub external_line_id: Option<String>,
    /// Ürün barkodu/SKU.
    pub barcode: Option<String>,
    /// Adet (her zaman en az 1).
    pub quantity: NonZeroU32,
    /// Satır toplamı.
    pub line_total: Money,
    /// Satır indirimi.
    pub discount: Money,
}

/// Kanonik sipariş.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Order {
    /// İç kimlik.
    pub id: OrderId,
    /// İzolasyon sınırı.
    pub tenant: TenantId,
    /// Kaynak pazaryeri.
    pub marketplace: Marketplace,
    /// Pazaryeri sipariş numarası.
    pub external_id: String,
    /// Kanonik durum.
    pub status: OrderStatus,
    /// Toplam brüt tutar.
    pub gross_total: Money,
    /// Toplam indirim.
    pub total_discount: Money,
    /// Sipariş anı (UTC).
    pub ordered_at: OffsetDateTime,
    /// Satırlar; en az bir tane.
    pub lines: Vec<OrderLine>,
}
