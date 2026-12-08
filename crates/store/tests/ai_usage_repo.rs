//! AI maliyet defteri ve kota entegrasyon testleri.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use sellerpilot_domain::{DomainError, TenantId};
use sellerpilot_store::ai_usage::{AiUsageRecord, AiUsageRepo};
use sqlx::PgPool;
use time::OffsetDateTime;

fn usage(tenant: TenantId, cost_micros: i64) -> AiUsageRecord {
    AiUsageRecord::new(
        tenant,
        "listing_optimize",
        "small-flash",
        1_000,
        200,
        cost_micros,
    )
    .unwrap()
}

#[sqlx::test(migrations = "../../migrations")]
async fn records_and_sums_usage(pool: PgPool) {
    let repo = AiUsageRepo::new(pool);
    let tenant = TenantId::generate();

    repo.record(&usage(tenant, 100)).await.unwrap();
    repo.record(&usage(tenant, 250)).await.unwrap();

    let spent = repo
        .spent_micros(&tenant, OffsetDateTime::UNIX_EPOCH)
        .await
        .unwrap();
    assert_eq!(spent, 350);
}

#[sqlx::test(migrations = "../../migrations")]
async fn spent_respects_time_window(pool: PgPool) {
    let repo = AiUsageRepo::new(pool);
    let tenant = TenantId::generate();
    repo.record(&usage(tenant, 100)).await.unwrap();

    // Gelecekten başlayan pencere hiçbir kaydı saymaz:
    let future = OffsetDateTime::now_utc() + time::Duration::hours(1);
    assert_eq!(repo.spent_micros(&tenant, future).await.unwrap(), 0);
}

#[sqlx::test(migrations = "../../migrations")]
async fn remaining_budget(pool: PgPool) {
    let repo = AiUsageRepo::new(pool);
    let tenant = TenantId::generate();

    // Kota tanımlı değilken kalan bütçe bilinmez:
    assert_eq!(
        repo.remaining_micros(&tenant, OffsetDateTime::UNIX_EPOCH)
            .await
            .unwrap(),
        None
    );

    repo.set_quota(&tenant, 1_000).await.unwrap();
    repo.record(&usage(tenant, 350)).await.unwrap();

    assert_eq!(
        repo.remaining_micros(&tenant, OffsetDateTime::UNIX_EPOCH)
            .await
            .unwrap(),
        Some(650)
    );

    // Kota güncellenebilir:
    repo.set_quota(&tenant, 2_000).await.unwrap();
    assert_eq!(
        repo.remaining_micros(&tenant, OffsetDateTime::UNIX_EPOCH)
            .await
            .unwrap(),
        Some(1_650)
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn tenant_isolation(pool: PgPool) {
    let repo = AiUsageRepo::new(pool);
    let tenant_a = TenantId::generate();
    let tenant_b = TenantId::generate();
    repo.record(&usage(tenant_a, 100)).await.unwrap();
    repo.set_quota(&tenant_a, 500).await.unwrap();

    assert_eq!(
        repo.spent_micros(&tenant_b, OffsetDateTime::UNIX_EPOCH)
            .await
            .unwrap(),
        0
    );
    assert_eq!(repo.quota(&tenant_b).await.unwrap(), None);
}

#[test]
fn negative_values_are_rejected() {
    assert!(matches!(
        AiUsageRecord::new(TenantId::generate(), "job", "model", -1, 0, 0),
        Err(DomainError::InvariantViolated(_))
    ));
    assert!(matches!(
        AiUsageRecord::new(TenantId::generate(), "job", "model", 0, 0, -1),
        Err(DomainError::InvariantViolated(_))
    ));
}
