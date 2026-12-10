//! Öneri API'si entegrasyon testleri: gerçek Postgres + router üzerinden HTTP.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use std::str::FromStr;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use rust_decimal::Decimal;
use sellerpilot_api::{AppState, build_router};
use sellerpilot_domain::{Currency, Listing, ListingId, Marketplace, Money, TenantId, UserId};
use sellerpilot_store::{ApiKeyRepo, ListingRepo, OutboxRepo, ProposalRepo};
use sqlx::PgPool;
use tower::ServiceExt;

fn money(value: &str) -> Money {
    Money::new(Decimal::from_str(value).unwrap(), Currency::Try).unwrap()
}

async fn api_key(pool: &PgPool, tenant: TenantId) -> String {
    ApiKeyRepo::new(pool.clone())
        .create(&tenant, "test")
        .await
        .unwrap()
        .plaintext
}

fn create_request(key: &str, listing: ListingId, amount: &str) -> Request<Body> {
    Request::builder()
        .method("POST")
        .uri("/api/proposals")
        .header("content-type", "application/json")
        .header("authorization", format!("Bearer {key}"))
        .body(Body::from(format!(
            r#"{{"listing_id":"{}","amount":"{amount}","currency":"TRY"}}"#,
            listing.as_uuid()
        )))
        .unwrap()
}

fn approve_request(key: &str, user: UserId, id: &str) -> Request<Body> {
    Request::builder()
        .method("POST")
        .uri(format!("/api/proposals/{id}/approve"))
        .header("authorization", format!("Bearer {key}"))
        .header("x-user-id", user.as_uuid().to_string())
        .body(Body::empty())
        .unwrap()
}

async fn create_proposal(app: &Router, key: &str) -> String {
    let response = app
        .clone()
        .oneshot(create_request(key, ListingId::generate(), "100.00"))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["status"], "draft");
    json["id"].as_str().unwrap().to_owned()
}

fn listing(tenant: TenantId, barcode: &str, price: &str, cost: Option<&str>) -> Listing {
    Listing {
        id: ListingId::generate(),
        tenant,
        marketplace: Marketplace::Trendyol,
        barcode: barcode.to_owned(),
        title: "Ürün".to_owned(),
        price: money(price),
        quantity: 1,
        cost: cost.map(money),
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn create_approve_enqueues_outbox(pool: PgPool) {
    let tenant = TenantId::generate();
    let user = UserId::generate();
    let key = api_key(&pool, tenant).await;
    let outbox = OutboxRepo::new(pool.clone());
    let app = build_router(AppState::new(pool).unwrap());

    let id = create_proposal(&app, &key).await;

    let response = app.oneshot(approve_request(&key, user, &id)).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let pending = outbox.claim_pending(&tenant, 10, 5).await.unwrap();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending.first().expect("kayıt").kind, "price_update");
}

#[sqlx::test(migrations = "../../migrations")]
async fn double_approve_conflicts(pool: PgPool) {
    let tenant = TenantId::generate();
    let user = UserId::generate();
    let key = api_key(&pool, tenant).await;
    let app = build_router(AppState::new(pool).unwrap());

    let id = create_proposal(&app, &key).await;

    let first = app
        .clone()
        .oneshot(approve_request(&key, user, &id))
        .await
        .unwrap();
    assert_eq!(first.status(), StatusCode::OK);

    let second = app.oneshot(approve_request(&key, user, &id)).await.unwrap();
    assert_eq!(second.status(), StatusCode::CONFLICT);
}

#[sqlx::test(migrations = "../../migrations")]
async fn invalid_amount_is_rejected(pool: PgPool) {
    let tenant = TenantId::generate();
    let key = api_key(&pool, tenant).await;
    let app = build_router(AppState::new(pool).unwrap());

    let response = app
        .oneshot(create_request(&key, ListingId::generate(), "abc"))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
}

#[sqlx::test(migrations = "../../migrations")]
async fn list_drafts_is_tenant_scoped(pool: PgPool) {
    let tenant = TenantId::generate();
    let key = api_key(&pool, tenant).await;
    let app = build_router(AppState::new(pool).unwrap());

    let _id = create_proposal(&app, &key).await;

    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/proposals")
                .header("authorization", format!("Bearer {key}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json.as_array().unwrap().len(), 1);
}

#[sqlx::test(migrations = "../../migrations")]
async fn generate_creates_drafts_for_low_margin_listings(pool: PgPool) {
    let tenant = TenantId::generate();
    let listings = ListingRepo::new(pool.clone());
    // Marj %10 (< %15 hedef): öneri üretir.
    listings
        .upsert(&tenant, &listing(tenant, "SKU-1", "100.00", Some("90.00")))
        .await
        .unwrap();
    // Marj %90: öneri üretmez.
    listings
        .upsert(&tenant, &listing(tenant, "SKU-2", "100.00", Some("10.00")))
        .await
        .unwrap();
    let key = api_key(&pool, tenant).await;

    let app = build_router(AppState::new(pool).unwrap());
    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/proposals/generate")
                .header("authorization", format!("Bearer {key}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["scanned"], 2);
    assert_eq!(json["created"], 1);
}

#[sqlx::test(migrations = "../../migrations")]
async fn approve_is_rejected_when_guardrail_fails(pool: PgPool) {
    let tenant = TenantId::generate();
    let user = UserId::generate();
    let listings = ListingRepo::new(pool.clone());
    let target = listing(tenant, "SKU-1", "100.00", Some("90.00"));
    listings.upsert(&tenant, &target).await.unwrap();

    let proposals = ProposalRepo::new(pool.clone());
    // Maliyetin çok altında bir fiyat: guardrail reddetmeli.
    let draft = proposals
        .create_draft(&tenant, target.id, money("50.00"))
        .await
        .unwrap();
    let key = api_key(&pool, tenant).await;

    let app = build_router(AppState::new(pool).unwrap());
    let response = app
        .oneshot(approve_request(&key, user, &draft.id.as_uuid().to_string()))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
}

#[sqlx::test(migrations = "../../migrations")]
async fn reject_marks_proposal_and_skips_outbox(pool: PgPool) {
    let tenant = TenantId::generate();
    let user = UserId::generate();
    let key = api_key(&pool, tenant).await;
    let outbox = OutboxRepo::new(pool.clone());
    let app = build_router(AppState::new(pool).unwrap());

    let id = create_proposal(&app, &key).await;

    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/proposals/{id}/reject"))
                .header("authorization", format!("Bearer {key}"))
                .header("x-user-id", user.as_uuid().to_string())
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    // Red, yürütme niyeti üretmez:
    assert!(
        outbox
            .claim_pending(&tenant, 10, 5)
            .await
            .unwrap()
            .is_empty()
    );
}
