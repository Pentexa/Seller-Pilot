//! Outbox deposu entegrasyon testleri: gerçek Postgres üzerinde çalışır.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use sellerpilot_domain::TenantId;
use sellerpilot_store::OutboxRepo;
use sqlx::PgPool;
use uuid::Uuid;

fn payload() -> serde_json::Value {
    serde_json::json!({ "price": "100.00", "currency": "TRY" })
}

#[sqlx::test(migrations = "../../migrations")]
async fn enqueue_and_claim(pool: PgPool) {
    let repo = OutboxRepo::new(pool);
    let tenant = TenantId::generate();
    let aggregate = Uuid::new_v4();

    let id = repo
        .enqueue(&tenant, "price_update", aggregate, &payload())
        .await
        .unwrap();

    let claimed = repo.claim_pending(&tenant, 10, 5).await.unwrap();
    assert_eq!(claimed.len(), 1);
    let item = claimed.first().expect("kayıt var");
    assert_eq!(item.id, id);
    assert_eq!(item.tenant, tenant);
    assert_eq!(item.kind, "price_update");
    assert_eq!(item.attempts, 1);
    assert_eq!(item.payload["price"], "100.00");
}

#[sqlx::test(migrations = "../../migrations")]
async fn dispatched_items_are_not_reclaimed(pool: PgPool) {
    let repo = OutboxRepo::new(pool);
    let tenant = TenantId::generate();
    let id = repo
        .enqueue(&tenant, "price_update", Uuid::new_v4(), &payload())
        .await
        .unwrap();

    let claimed = repo.claim_pending(&tenant, 10, 5).await.unwrap();
    assert_eq!(claimed.len(), 1);
    repo.mark_dispatched(&tenant, id).await.unwrap();

    assert!(repo.claim_pending(&tenant, 10, 5).await.unwrap().is_empty());
}

#[sqlx::test(migrations = "../../migrations")]
async fn unmarked_items_are_reclaimed_at_least_once(pool: PgPool) {
    let repo = OutboxRepo::new(pool);
    let tenant = TenantId::generate();
    let id = repo
        .enqueue(&tenant, "price_update", Uuid::new_v4(), &payload())
        .await
        .unwrap();

    // Gönderim tamamlanmadan yeniden sahiplenme olabilir (at-least-once):
    let first = repo.claim_pending(&tenant, 10, 5).await.unwrap();
    let second = repo.claim_pending(&tenant, 10, 5).await.unwrap();

    assert_eq!(first.first().expect("ilk").id, id);
    assert_eq!(second.first().expect("ikinci").id, id);
    assert_eq!(second.first().expect("ikinci").attempts, 2);
}

#[sqlx::test(migrations = "../../migrations")]
async fn claim_limit_is_respected(pool: PgPool) {
    let repo = OutboxRepo::new(pool);
    let tenant = TenantId::generate();
    for _ in 0..3 {
        repo.enqueue(&tenant, "price_update", Uuid::new_v4(), &payload())
            .await
            .unwrap();
    }

    assert_eq!(repo.claim_pending(&tenant, 2, 5).await.unwrap().len(), 2);
}

#[sqlx::test(migrations = "../../migrations")]
async fn tenant_isolation(pool: PgPool) {
    let repo = OutboxRepo::new(pool);
    let tenant_a = TenantId::generate();
    let tenant_b = TenantId::generate();
    repo.enqueue(&tenant_a, "price_update", Uuid::new_v4(), &payload())
        .await
        .unwrap();

    assert!(
        repo.claim_pending(&tenant_b, 10, 5)
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(repo.claim_pending(&tenant_a, 10, 5).await.unwrap().len(), 1);
}

#[sqlx::test(migrations = "../../migrations")]
async fn mark_failed_keeps_item_pending(pool: PgPool) {
    let repo = OutboxRepo::new(pool);
    let tenant = TenantId::generate();
    let id = repo
        .enqueue(&tenant, "price_update", Uuid::new_v4(), &payload())
        .await
        .unwrap();

    repo.claim_pending(&tenant, 10, 5).await.unwrap();
    repo.mark_failed(&tenant, id, "503").await.unwrap();

    // Başarısız kayıt kaybolmaz; yeniden sahiplenilebilir.
    let claimed = repo.claim_pending(&tenant, 10, 5).await.unwrap();
    assert_eq!(claimed.first().expect("kayıt").id, id);
}

#[sqlx::test(migrations = "../../migrations")]
async fn items_at_attempt_cap_are_not_claimed(pool: PgPool) {
    let repo = OutboxRepo::new(pool);
    let tenant = TenantId::generate();
    repo.enqueue(&tenant, "price_update", Uuid::new_v4(), &payload())
        .await
        .unwrap();

    // cap = 2: iki sahiplenmeden sonra kayıt artık verilmez (sonsuz retry yok).
    assert_eq!(repo.claim_pending(&tenant, 10, 2).await.unwrap().len(), 1);
    assert_eq!(repo.claim_pending(&tenant, 10, 2).await.unwrap().len(), 1);
    assert!(repo.claim_pending(&tenant, 10, 2).await.unwrap().is_empty());
}
