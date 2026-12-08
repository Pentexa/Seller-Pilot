//! İlan deposu entegrasyon testleri: gerçek Postgres üzerinde çalışır.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::str::FromStr;

use rust_decimal::Decimal;
use sellerpilot_domain::{Currency, DomainError, Listing, ListingId, Marketplace, Money, TenantId};
use sellerpilot_store::ListingRepo;
use sqlx::PgPool;

fn money(value: &str) -> Money {
    Money::new(Decimal::from_str(value).unwrap(), Currency::Try).unwrap()
}

fn listing(tenant: TenantId, barcode: &str) -> Listing {
    Listing {
        id: ListingId::generate(),
        tenant,
        marketplace: Marketplace::Trendyol,
        barcode: barcode.to_owned(),
        title: "Pamuklu Tişört".to_owned(),
        price: money("99.90"),
        quantity: 12,
        cost: None,
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn upsert_and_find_roundtrip(pool: PgPool) {
    let repo = ListingRepo::new(pool);
    let tenant = TenantId::generate();
    let listing = listing(tenant, "SKU-1");

    repo.upsert(&tenant, &listing).await.unwrap();

    let found = repo
        .find(&tenant, listing.id)
        .await
        .unwrap()
        .expect("ilan var");
    assert_eq!(found.barcode, "SKU-1");
    assert_eq!(found.quantity, 12);
    assert_eq!(found.price, money("99.90"));

    let by_barcode = repo
        .find_by_barcode(&tenant, Marketplace::Trendyol, "SKU-1")
        .await
        .unwrap()
        .expect("barkodla bulunur");
    assert_eq!(by_barcode.id, listing.id);
}

#[sqlx::test(migrations = "../../migrations")]
async fn upsert_updates_existing(pool: PgPool) {
    let repo = ListingRepo::new(pool);
    let tenant = TenantId::generate();
    let mut listing = listing(tenant, "SKU-1");
    repo.upsert(&tenant, &listing).await.unwrap();

    listing.price = money("120.00");
    listing.quantity = 3;
    repo.upsert(&tenant, &listing).await.unwrap();

    let found = repo
        .find_by_barcode(&tenant, Marketplace::Trendyol, "SKU-1")
        .await
        .unwrap()
        .expect("ilan var");
    assert_eq!(found.price, money("120.00"));
    assert_eq!(found.quantity, 3);
}

#[sqlx::test(migrations = "../../migrations")]
async fn tenant_isolation(pool: PgPool) {
    let repo = ListingRepo::new(pool);
    let tenant_a = TenantId::generate();
    let tenant_b = TenantId::generate();
    let listing = listing(tenant_a, "SKU-1");
    repo.upsert(&tenant_a, &listing).await.unwrap();

    assert!(repo.find(&tenant_b, listing.id).await.unwrap().is_none());
    assert!(
        repo.find_by_barcode(&tenant_b, Marketplace::Trendyol, "SKU-1")
            .await
            .unwrap()
            .is_none()
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn upsert_many_writes_all_in_one_transaction(pool: PgPool) {
    let repo = ListingRepo::new(pool);
    let tenant = TenantId::generate();
    let first = listing(tenant, "SKU-1");
    let mut second = listing(tenant, "SKU-2");

    let written = repo
        .upsert_many(&tenant, &[first.clone(), second.clone()])
        .await
        .unwrap();
    assert_eq!(written, 2);

    // Yeniden senkron: güncelleme yapar, kayıt çoğaltmaz.
    second.price = money("120.00");
    repo.upsert_many(&tenant, &[first, second]).await.unwrap();

    let updated = repo
        .find_by_barcode(&tenant, Marketplace::Trendyol, "SKU-2")
        .await
        .unwrap()
        .expect("ilan var");
    assert_eq!(updated.price, money("120.00"));
}

#[sqlx::test(migrations = "../../migrations")]
async fn cost_roundtrip(pool: PgPool) {
    let repo = ListingRepo::new(pool);
    let tenant = TenantId::generate();
    let mut listing = listing(tenant, "SKU-1");
    listing.cost = Some(money("60.00"));
    repo.upsert(&tenant, &listing).await.unwrap();

    let found = repo
        .find(&tenant, listing.id)
        .await
        .unwrap()
        .expect("ilan var");
    assert_eq!(found.cost, Some(money("60.00")));
}

#[sqlx::test(migrations = "../../migrations")]
async fn list_is_tenant_scoped(pool: PgPool) {
    let repo = ListingRepo::new(pool);
    let tenant_a = TenantId::generate();
    let tenant_b = TenantId::generate();
    repo.upsert(&tenant_a, &listing(tenant_a, "SKU-1"))
        .await
        .unwrap();
    repo.upsert(&tenant_a, &listing(tenant_a, "SKU-2"))
        .await
        .unwrap();

    assert_eq!(repo.list(&tenant_a, 100).await.unwrap().len(), 2);
    assert!(repo.list(&tenant_b, 100).await.unwrap().is_empty());
}

#[sqlx::test(migrations = "../../migrations")]
async fn set_cost_updates_and_clears(pool: PgPool) {
    let repo = ListingRepo::new(pool);
    let tenant = TenantId::generate();
    let listing = listing(tenant, "SKU-1");
    repo.upsert(&tenant, &listing).await.unwrap();

    let updated = repo
        .set_cost(&tenant, listing.id, Some(money("60.00")))
        .await
        .unwrap();
    assert_eq!(updated.cost, Some(money("60.00")));

    let cleared = repo.set_cost(&tenant, listing.id, None).await.unwrap();
    assert_eq!(cleared.cost, None);
}

#[sqlx::test(migrations = "../../migrations")]
async fn set_cost_is_tenant_scoped(pool: PgPool) {
    let repo = ListingRepo::new(pool);
    let tenant_a = TenantId::generate();
    let tenant_b = TenantId::generate();
    let listing = listing(tenant_a, "SKU-1");
    repo.upsert(&tenant_a, &listing).await.unwrap();

    let result = repo
        .set_cost(&tenant_b, listing.id, Some(money("10.00")))
        .await;
    assert!(matches!(result, Err(DomainError::NotFound(_))));
}
