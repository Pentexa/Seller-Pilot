//! Öneri deposu entegrasyon testleri: gerçek Postgres üzerinde çalışır.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use std::str::FromStr;

use rust_decimal::Decimal;
use sellerpilot_domain::{
    Currency, DomainError, ListingId, Money, ProposalId, ProposalStatus, TenantId, UserId,
};
use sellerpilot_store::{OutboxRepo, ProposalRepo};
use sqlx::PgPool;

fn money(value: &str) -> Money {
    Money::new(Decimal::from_str(value).unwrap(), Currency::Try).unwrap()
}

#[sqlx::test(migrations = "../../migrations")]
async fn approve_enqueues_outbox_in_same_transaction(pool: PgPool) {
    let proposals = ProposalRepo::new(pool.clone());
    let outbox = OutboxRepo::new(pool);
    let tenant = TenantId::generate();
    let listing = ListingId::generate();

    let draft = proposals
        .create_draft(&tenant, listing, money("100.00"))
        .await
        .unwrap();
    assert_eq!(draft.status, ProposalStatus::Draft);

    let approved = proposals
        .approve(&tenant, draft.id, UserId::generate())
        .await
        .unwrap();
    assert_eq!(approved.status, ProposalStatus::Approved);

    let pending = outbox.claim_pending(&tenant, 10, 5).await.unwrap();
    assert_eq!(pending.len(), 1);
    let item = pending.first().expect("kayıt var");
    assert_eq!(item.kind, "price_update");
    assert_eq!(item.payload["listing_id"], listing.as_uuid().to_string());
    // 100.0000 → kanonik "100"
    assert_eq!(item.payload["amount"], "100");
}

#[sqlx::test(migrations = "../../migrations")]
async fn approving_twice_conflicts_without_extra_outbox(pool: PgPool) {
    let outbox = OutboxRepo::new(pool.clone());
    let repo = ProposalRepo::new(pool);
    let tenant = TenantId::generate();
    let draft = repo
        .create_draft(&tenant, ListingId::generate(), money("10"))
        .await
        .unwrap();
    repo.approve(&tenant, draft.id, UserId::generate())
        .await
        .unwrap();

    let second = repo.approve(&tenant, draft.id, UserId::generate()).await;
    assert!(matches!(second, Err(DomainError::Conflict(_))));

    // Başarısız onay outbox'a ek kayıt yazmaz:
    assert_eq!(outbox.claim_pending(&tenant, 10, 5).await.unwrap().len(), 1);
}

#[sqlx::test(migrations = "../../migrations")]
async fn approving_unknown_is_not_found(pool: PgPool) {
    let repo = ProposalRepo::new(pool);
    let tenant = TenantId::generate();

    let result = repo
        .approve(&tenant, ProposalId::generate(), UserId::generate())
        .await;
    assert!(matches!(result, Err(DomainError::NotFound(_))));
}

#[sqlx::test(migrations = "../../migrations")]
async fn other_tenant_cannot_approve_or_see(pool: PgPool) {
    let repo = ProposalRepo::new(pool);
    let tenant_a = TenantId::generate();
    let tenant_b = TenantId::generate();
    let draft = repo
        .create_draft(&tenant_a, ListingId::generate(), money("10"))
        .await
        .unwrap();

    let result = repo.approve(&tenant_b, draft.id, UserId::generate()).await;
    assert!(matches!(result, Err(DomainError::NotFound(_))));

    assert!(
        repo.list_by_status(&tenant_b, ProposalStatus::Draft, 100)
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        repo.list_by_status(&tenant_a, ProposalStatus::Draft, 100)
            .await
            .unwrap()
            .len(),
        1
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn reject_sets_status_without_outbox(pool: PgPool) {
    let outbox = OutboxRepo::new(pool.clone());
    let repo = ProposalRepo::new(pool);
    let tenant = TenantId::generate();
    let draft = repo
        .create_draft(&tenant, ListingId::generate(), money("10"))
        .await
        .unwrap();

    let rejected = repo
        .reject(&tenant, draft.id, UserId::generate())
        .await
        .unwrap();

    assert_eq!(rejected.status, ProposalStatus::Rejected);
    // Red, yürütme niyeti üretmez:
    assert!(
        outbox
            .claim_pending(&tenant, 10, 5)
            .await
            .unwrap()
            .is_empty()
    );
    // Aynı öneri ikinci kez karara bağlanamaz:
    assert!(matches!(
        repo.reject(&tenant, draft.id, UserId::generate()).await,
        Err(DomainError::Conflict(_))
    ));
}

#[sqlx::test(migrations = "../../migrations")]
async fn find_is_tenant_scoped(pool: PgPool) {
    let repo = ProposalRepo::new(pool);
    let tenant_a = TenantId::generate();
    let tenant_b = TenantId::generate();
    let draft = repo
        .create_draft(&tenant_a, ListingId::generate(), money("10"))
        .await
        .unwrap();

    assert_eq!(
        repo.find(&tenant_a, draft.id)
            .await
            .unwrap()
            .expect("var")
            .id,
        draft.id
    );
    assert!(repo.find(&tenant_b, draft.id).await.unwrap().is_none());
}
