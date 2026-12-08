//! Trendyol ürün sayfası DTO'ları ve kanonik ilana eşleme.
//!
//! Şema: `GET /integration/product/sellers/{sellerId}/products` yanıtı.
//! Bilinmeyen alanlar yok sayılır.

use rust_decimal::Decimal;
use sellerpilot_domain::{Currency, DomainError, Listing, ListingId, Marketplace, Money, TenantId};
use serde::Deserialize;

use super::json::decimal_from_json;

/// Trendyol ürün listesi yanıtı.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProductsPageDto {
    content: Vec<ProductDto>,
}

/// Tek ürün.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProductDto {
    barcode: String,
    title: String,
    /// Stok adedi (0 olabilir, negatif olamaz).
    quantity: i32,
    #[serde(deserialize_with = "decimal_from_json")]
    sale_price: Decimal,
    currency_type: String,
}

/// Ürün sayfasını kanonik ilanlara çevirir.
pub(super) fn normalize_products_page(
    tenant: &TenantId,
    body: &[u8],
) -> Result<Vec<Listing>, DomainError> {
    let page: ProductsPageDto = serde_json::from_slice(body).map_err(|error| {
        DomainError::MarketplacePermanent(format!("Trendyol ürün sayfası ayrıştırılamadı: {error}"))
    })?;

    page.content
        .iter()
        .map(|dto| normalize_product(tenant, dto))
        .collect()
}

fn normalize_product(tenant: &TenantId, dto: &ProductDto) -> Result<Listing, DomainError> {
    let quantity = u32::try_from(dto.quantity).map_err(|_| {
        DomainError::MarketplacePermanent(format!("negatif stok: {}", dto.quantity))
    })?;
    let currency = Currency::from_code(&dto.currency_type).ok_or_else(|| {
        DomainError::MarketplacePermanent(format!("bilinmeyen para birimi: {}", dto.currency_type))
    })?;

    Ok(Listing {
        id: ListingId::generate(),
        tenant: *tenant,
        marketplace: Marketplace::Trendyol,
        barcode: dto.barcode.clone(),
        title: dto.title.clone(),
        price: Money::new(dto.sale_price, currency)?,
        quantity,
        cost: None,
    })
}
