//! Ölü mektup deposu entegrasyon testleri.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use sellerpilot_domain::{ProposalId, TenantId};
use sellerpilot_store::DeadLetterRepo;
use sqlx::PgPool;

#[sqlx::test(migrations = "../../migrations")]
async fn records_and_lists(pool: PgPool) {
    let repo = DeadLetterRepo::new(pool);
    let tenant = TenantId::generate();
    let first = repo
        .record(&tenant, ProposalId::generate(), 5, "503")
        .await
        .unwrap();
    let second = repo
        .record(&tenant, ProposalId::generate(), 1, "400")
        .await
        .unwrap();

    let listed = repo.list(&tenant, 10).await.unwrap();
    assert_eq!(listed.len(), 2);
    let ids: Vec<_> = listed.iter().map(|record| record.id).collect();
    assert!(ids.contains(&first));
    assert!(ids.contains(&second));
    assert_eq!(listed.first().expect("kayıt var").tenant, tenant);
}

#[sqlx::test(migrations = "../../migrations")]
async fn tenant_isolation(pool: PgPool) {
    let repo = DeadLetterRepo::new(pool);
    let tenant_a = TenantId::generate();
    let tenant_b = TenantId::generate();
    repo.record(&tenant_a, ProposalId::generate(), 3, "500")
        .await
        .unwrap();

    assert!(repo.list(&tenant_b, 10).await.unwrap().is_empty());
    assert_eq!(repo.list(&tenant_a, 10).await.unwrap().len(), 1);
}

#[sqlx::test(migrations = "../../migrations")]
async fn zero_attempts_is_rejected(pool: PgPool) {
    let repo = DeadLetterRepo::new(pool);

    let result = repo
        .record(&TenantId::generate(), ProposalId::generate(), 0, "x")
        .await;
    assert!(matches!(
        result,
        Err(sellerpilot_domain::DomainError::InvariantViolated(_))
    ));
}
