//! Sipariş deposu entegrasyon testleri: gerçek Postgres üzerinde çalışır.
//!
//! `sqlx::test` her test için ayrı veritabanı oluşturur ve migrasyonları uygular.
//! Çalıştırmak için `DATABASE_URL` gerekir (bkz. `.env.example`).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::num::NonZeroU32;
use std::str::FromStr;

use rust_decimal::Decimal;
use sellerpilot_domain::{
    Currency, Marketplace, Money, Order, OrderId, OrderLine, OrderStatus, TenantId,
};
use sellerpilot_store::OrderRepo;
use sqlx::PgPool;
use time::OffsetDateTime;

fn money(value: &str) -> Money {
    Money::new(Decimal::from_str(value).unwrap(), Currency::Try).unwrap()
}

fn order(tenant: TenantId, external_id: &str) -> Order {
    Order {
        id: OrderId::generate(),
        tenant,
        marketplace: Marketplace::Trendyol,
        external_id: external_id.to_owned(),
        status: OrderStatus::Delivered,
        gross_total: money("195.99"),
        total_discount: money("10.00"),
        ordered_at: OffsetDateTime::UNIX_EPOCH,
        lines: vec![OrderLine {
            external_line_id: Some("1234567890".to_owned()),
            barcode: Some("SKU-1001".to_owned()),
            quantity: NonZeroU32::new(2).unwrap(),
            line_total: money("97.995"),
            discount: money("0"),
        }],
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn upsert_and_find_roundtrip(pool: PgPool) {
    let repo = OrderRepo::new(pool);
    let tenant = TenantId::generate();
    let order = order(tenant, "5109320855");

    repo.upsert(&tenant, &order).await.unwrap();

    let found = repo
        .find_by_external_id(&tenant, Marketplace::Trendyol, "5109320855")
        .await
        .unwrap()
        .expect("sipariş bulunmalı");

    assert_eq!(found.external_id, order.external_id);
    assert_eq!(found.status, OrderStatus::Delivered);
    // NUMERIC → Decimal dönüşümü kayıpsız:
    assert_eq!(found.gross_total, money("195.99"));
    assert_eq!(found.lines.len(), 1);
    let line = found.lines.first().expect("satır var");
    assert_eq!(line.quantity.get(), 2);
    assert_eq!(line.line_total, money("97.995"));
}

#[sqlx::test(migrations = "../../migrations")]
async fn tenant_isolation(pool: PgPool) {
    let repo = OrderRepo::new(pool);
    let tenant_a = TenantId::generate();
    let tenant_b = TenantId::generate();
    repo.upsert(&tenant_a, &order(tenant_a, "1")).await.unwrap();

    // B tenant'ı A'nın siparişini hiçbir yoldan göremez:
    assert!(
        repo.find_by_external_id(&tenant_b, Marketplace::Trendyol, "1")
            .await
            .unwrap()
            .is_none()
    );
    assert!(repo.list(&tenant_b, 100).await.unwrap().is_empty());
    assert_eq!(repo.list(&tenant_a, 100).await.unwrap().len(), 1);
}

#[sqlx::test(migrations = "../../migrations")]
async fn upsert_updates_existing_order(pool: PgPool) {
    let repo = OrderRepo::new(pool);
    let tenant = TenantId::generate();
    let mut order = order(tenant, "42");

    repo.upsert(&tenant, &order).await.unwrap();
    order.status = OrderStatus::Cancelled;
    repo.upsert(&tenant, &order).await.unwrap();

    let listed = repo.list(&tenant, 100).await.unwrap();
    assert_eq!(listed.len(), 1, "tek kayıt olmalı");
    assert_eq!(
        listed.first().expect("sipariş var").status,
        OrderStatus::Cancelled
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn list_is_tenant_scoped_and_ordered(pool: PgPool) {
    let repo = OrderRepo::new(pool);
    let tenant = TenantId::generate();
    let mut older = order(tenant, "old");
    older.ordered_at = OffsetDateTime::UNIX_EPOCH;
    let mut newer = order(tenant, "new");
    newer.ordered_at = OffsetDateTime::UNIX_EPOCH + time::Duration::hours(1);

    repo.upsert(&tenant, &older).await.unwrap();
    repo.upsert(&tenant, &newer).await.unwrap();

    let listed = repo.list(&tenant, 100).await.unwrap();
    assert_eq!(listed.len(), 2);
    assert_eq!(listed.first().expect("ilk kayıt").external_id, "new");
}
