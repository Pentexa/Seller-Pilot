//! Dispatcher entegrasyon testleri: gerçek Postgres + sahte pazaryeri istemcisi.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use std::collections::VecDeque;
use std::num::NonZeroU32;
use std::str::FromStr;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rust_decimal::Decimal;
use sellerpilot_domain::{
    ApprovedProposal, Currency, DomainError, ListingId, Money, TenantId, UserId,
};
use sellerpilot_executor::{ExecutorConfig, MarketplaceClient, spawn_executor};
use sellerpilot_store::{OutboxRepo, ProposalRepo};
use sellerpilot_worker::dispatch_once;
use sqlx::PgPool;
use uuid::Uuid;

struct MockClient {
    results: Arc<Mutex<VecDeque<Result<(), DomainError>>>>,
    calls: Arc<AtomicU32>,
}

impl MockClient {
    fn new(results: Vec<Result<(), DomainError>>) -> Self {
        Self {
            results: Arc::new(Mutex::new(results.into())),
            calls: Arc::new(AtomicU32::new(0)),
        }
    }

    fn calls(&self) -> Arc<AtomicU32> {
        Arc::clone(&self.calls)
    }
}

impl MarketplaceClient for MockClient {
    async fn execute(&self, _proposal: &ApprovedProposal) -> Result<(), DomainError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.results
            .lock()
            .expect("test kilidi")
            .pop_front()
            .unwrap_or(Ok(()))
    }
}

fn config() -> ExecutorConfig {
    ExecutorConfig::new(
        16,
        NonZeroU32::new(5).unwrap(),
        NonZeroU32::new(1000).unwrap(),
        NonZeroU32::new(100).unwrap(),
        Duration::from_secs(2),
        Duration::from_millis(10),
        Duration::from_secs(1),
    )
    .unwrap()
}

fn money(value: &str) -> Money {
    Money::new(Decimal::from_str(value).unwrap(), Currency::Try).unwrap()
}

async fn approved_outbox_item(pool: &PgPool, tenant: &TenantId) -> Uuid {
    let proposals = ProposalRepo::new(pool.clone());
    let draft = proposals
        .create_draft(tenant, ListingId::generate(), money("100.00"))
        .await
        .unwrap();
    proposals
        .approve(tenant, draft.id, UserId::generate())
        .await
        .unwrap();
    draft.id.as_uuid()
}

#[sqlx::test(migrations = "../../migrations")]
async fn dispatches_pending_items(pool: PgPool) {
    let tenant = TenantId::generate();
    let outbox = OutboxRepo::new(pool.clone());
    let _proposal_id = approved_outbox_item(&pool, &tenant).await;

    let client = MockClient::new(vec![Ok(())]);
    let calls = client.calls();
    let (handle, _dead, join) = spawn_executor(client, config());

    let report = dispatch_once(&outbox, &tenant, &handle, 10, 5)
        .await
        .unwrap();
    assert_eq!(report.dispatched, 1);
    assert_eq!(report.failed, 0);

    drop(handle);
    join.await.unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    // Kapatıldı: yeniden sahiplenilecek kayıt yok.
    assert!(
        outbox
            .claim_pending(&tenant, 10, 5)
            .await
            .unwrap()
            .is_empty()
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn failure_keeps_item_pending(pool: PgPool) {
    let tenant = TenantId::generate();
    let outbox = OutboxRepo::new(pool.clone());
    let _proposal_id = approved_outbox_item(&pool, &tenant).await;

    let client = MockClient::new(vec![Err(DomainError::MarketplacePermanent("400".into()))]);
    let (handle, _dead, join) = spawn_executor(client, config());

    let report = dispatch_once(&outbox, &tenant, &handle, 10, 5)
        .await
        .unwrap();
    assert_eq!(report.failed, 1);

    drop(handle);
    join.await.unwrap();
    // Kayıt kaybolmadı; sonraki turda yeniden denenebilir.
    assert_eq!(outbox.claim_pending(&tenant, 10, 5).await.unwrap().len(), 1);
}

#[sqlx::test(migrations = "../../migrations")]
async fn malformed_payload_is_marked_failed(pool: PgPool) {
    let tenant = TenantId::generate();
    let outbox = OutboxRepo::new(pool.clone());
    outbox
        .enqueue(
            &tenant,
            "price_update",
            Uuid::new_v4(),
            &serde_json::json!({ "hiç": "geçerli değil" }),
        )
        .await
        .unwrap();

    let client = MockClient::new(vec![]);
    let calls = client.calls();
    let (handle, _dead, join) = spawn_executor(client, config());

    let report = dispatch_once(&outbox, &tenant, &handle, 10, 5)
        .await
        .unwrap();
    assert_eq!(report.failed, 1);

    drop(handle);
    join.await.unwrap();
    // Bozuk payload pazaryerine hiç gitmedi.
    assert_eq!(calls.load(Ordering::SeqCst), 0);
}
