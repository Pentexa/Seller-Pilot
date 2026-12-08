//! Trendyol sipariş sayfası sözleşme testleri.
//!
//! Fixture **sentetiktir**: Trendyol Sipariş API'sinin dokümante edilmiş şemasına
//! göre üretilmiştir, canlı bir hesaptan alınmamıştır. Gerçek yanıt örnekleri
//! geldikçe buraya eklenecek.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::str::FromStr;

use rust_decimal::Decimal;
use sellerpilot_connectors::{MarketplaceConnector, RawPayload, TrendyolConnector};
use sellerpilot_domain::{Currency, DomainError, Marketplace, Money, OrderStatus, TenantId};
use time::OffsetDateTime;

fn payload(body: &str) -> RawPayload {
    RawPayload::new(
        "GET /integration/order/sellers/{sellerId}/orders",
        OffsetDateTime::UNIX_EPOCH,
        body.as_bytes().to_vec(),
    )
}

fn money(value: &str) -> Money {
    Money::new(Decimal::from_str(value).unwrap(), Currency::Try).unwrap()
}

#[test]
fn normalizes_orders_page() {
    let tenant = TenantId::generate();
    let raw = payload(include_str!("../fixtures/trendyol/orders_page.json"));

    let orders = TrendyolConnector
        .normalize_orders(&tenant, &raw)
        .expect("fixture geçerli olmalı");

    assert_eq!(orders.len(), 2);

    let first = orders.first().expect("en az bir sipariş var");
    assert_eq!(first.tenant, tenant);
    assert_eq!(first.marketplace, Marketplace::Trendyol);
    assert_eq!(first.external_id, "5109320855");
    assert_eq!(first.status, OrderStatus::Delivered);
    assert_eq!(first.gross_total, money("195.99"));
    assert_eq!(first.total_discount, money("10.0"));
    assert_eq!(
        first.ordered_at.unix_timestamp_nanos(),
        1_685_971_271_000_000_000_i128
    );

    assert_eq!(first.lines.len(), 2);
    let first_line = first.lines.first().expect("satır var");
    assert_eq!(first_line.quantity.get(), 2);
    assert_eq!(first_line.barcode.as_deref(), Some("SKU-1001"));
    // 97.995 kayan nokta gürültüsü olmadan birebir okunur.
    assert_eq!(first_line.line_total, money("97.995"));

    let second = orders.get(1).expect("ikinci sipariş var");
    assert_eq!(second.status, OrderStatus::Cancelled);
    assert_eq!(second.external_id, "5109320856");
}

#[test]
fn malformed_json_is_a_domain_error() {
    let result = TrendyolConnector.normalize_orders(&TenantId::generate(), &payload("{not json"));

    assert!(matches!(result, Err(DomainError::MarketplacePermanent(_))));
}

#[test]
fn missing_required_field_is_a_domain_error() {
    let body = r#"{"content":[{"orderNumber":"1","status":"Created","orderDate":0,"lines":[]}]}"#;
    let result = TrendyolConnector.normalize_orders(&TenantId::generate(), &payload(body));

    // `grossAmount` yok: serde hatası → DomainError::MarketplacePermanent.
    assert!(matches!(result, Err(DomainError::MarketplacePermanent(_))));
}

#[test]
fn order_without_lines_is_rejected() {
    let body = r#"{"content":[{"orderNumber":"1","grossAmount":10.0,"status":"Created","orderDate":0,"lines":[]}]}"#;
    let result = TrendyolConnector.normalize_orders(&TenantId::generate(), &payload(body));

    assert!(matches!(result, Err(DomainError::EmptyCollection)));
}
