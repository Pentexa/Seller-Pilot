//! Trendyol ürün sayfası sözleşme testleri.
//!
//! Fixture **sentetiktir**: Trendyol Ürün API'sinin dokümante edilmiş şemasına
//! göre üretilmiştir, canlı bir hesaptan alınmamıştır.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::str::FromStr;

use rust_decimal::Decimal;
use sellerpilot_connectors::{MarketplaceConnector, RawPayload, TrendyolConnector};
use sellerpilot_domain::{Currency, DomainError, Marketplace, Money, TenantId};
use time::OffsetDateTime;

fn payload(body: &str) -> RawPayload {
    RawPayload::new(
        "GET /integration/product/sellers/{sellerId}/products",
        OffsetDateTime::UNIX_EPOCH,
        body.as_bytes().to_vec(),
    )
}

fn money(value: &str) -> Money {
    Money::new(Decimal::from_str(value).unwrap(), Currency::Try).unwrap()
}

#[test]
fn normalizes_products_page() {
    let tenant = TenantId::generate();
    let raw = payload(include_str!("../fixtures/trendyol/products_page.json"));

    let listings = TrendyolConnector
        .normalize_products(&tenant, &raw)
        .expect("fixture geçerli olmalı");

    assert_eq!(listings.len(), 2);

    let first = listings.first().expect("ilan var");
    assert_eq!(first.tenant, tenant);
    assert_eq!(first.marketplace, Marketplace::Trendyol);
    assert_eq!(first.barcode, "SKU-1001");
    assert_eq!(first.title, "Pamuklu Tişört");
    assert_eq!(first.quantity, 12);
    assert_eq!(first.price, money("99.9"));

    // Sıfır stok geçerlidir:
    let second = listings.get(1).expect("ikinci ilan var");
    assert_eq!(second.quantity, 0);
}

#[test]
fn negative_quantity_is_rejected() {
    let body = r#"{"content":[{"barcode":"X","title":"T","quantity":-1,"salePrice":10.0,"currencyType":"TRY"}]}"#;
    let result = TrendyolConnector.normalize_products(&TenantId::generate(), &payload(body));

    assert!(matches!(result, Err(DomainError::MarketplacePermanent(_))));
}

#[test]
fn unknown_currency_is_rejected() {
    let body = r#"{"content":[{"barcode":"X","title":"T","quantity":1,"salePrice":10.0,"currencyType":"GBP"}]}"#;
    let result = TrendyolConnector.normalize_products(&TenantId::generate(), &payload(body));

    assert!(matches!(result, Err(DomainError::MarketplacePermanent(_))));
}
