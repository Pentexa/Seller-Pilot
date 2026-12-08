//! Ölü mektup API'si entegrasyon testleri.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use sellerpilot_api::{AppState, build_router};
use sellerpilot_domain::{ProposalId, TenantId};
use sellerpilot_store::{ApiKeyRepo, DeadLetterRepo};
use sqlx::PgPool;
use tower::ServiceExt;

async fn api_key(pool: &PgPool, tenant: TenantId) -> String {
    ApiKeyRepo::new(pool.clone())
        .create(&tenant, "test")
        .await
        .unwrap()
        .plaintext
}

#[sqlx::test(migrations = "../../migrations")]
async fn lists_dead_letters_for_tenant(pool: PgPool) {
    let tenant = TenantId::generate();
    let repo = DeadLetterRepo::new(pool.clone());
    let proposal = ProposalId::generate();
    repo.record(&tenant, proposal, 5, "503 Service Unavailable")
        .await
        .unwrap();
    let key = api_key(&pool, tenant).await;

    let app = build_router(AppState::new(pool).unwrap());
    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/dead-letters")
                .header("authorization", format!("Bearer {key}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    let items = json.as_array().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["proposal_id"], proposal.as_uuid().to_string());
    assert_eq!(items[0]["attempts"], 5);
}

#[sqlx::test(migrations = "../../migrations")]
async fn requires_api_key(pool: PgPool) {
    let app = build_router(AppState::new(pool).unwrap());

    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/dead-letters")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}
