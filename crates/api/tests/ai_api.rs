//! AI üretim ucu entegrasyon testleri: gerçek Postgres + sahte LLM.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use std::str::FromStr;
use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use rust_decimal::Decimal;
use sellerpilot_ai::{LlmClient, LlmRequest, LlmResponse, TokenPrice, TokenUsage};
use sellerpilot_api::state::LlmRuntime;
use sellerpilot_api::{AppState, build_router};
use sellerpilot_domain::{Currency, DomainError, Listing, ListingId, Marketplace, Money, TenantId};
use sellerpilot_store::{AiUsageRepo, ApiKeyRepo, ListingRepo};
use sqlx::PgPool;
use time::OffsetDateTime;
use tower::ServiceExt;

/// Sabit yanıt veren LLM.
struct MockLlm;

impl LlmClient for MockLlm {
    async fn complete(&self, _request: &LlmRequest) -> Result<LlmResponse, DomainError> {
        Ok(LlmResponse {
            text: r#"{"price":"105.00"}"#.to_owned(),
            usage: TokenUsage {
                input_tokens: 100,
                output_tokens: 20,
            },
        })
    }
}

fn money(value: &str) -> Money {
    Money::new(Decimal::from_str(value).unwrap(), Currency::Try).unwrap()
}

fn listing(tenant: TenantId) -> Listing {
    Listing {
        id: ListingId::generate(),
        tenant,
        marketplace: Marketplace::Trendyol,
        barcode: "SKU-1".to_owned(),
        title: "Ürün".to_owned(),
        price: money("100.00"),
        quantity: 1,
        cost: Some(money("90.00")),
    }
}

async fn api_key(pool: &PgPool, tenant: TenantId) -> String {
    ApiKeyRepo::new(pool.clone())
        .create(&tenant, "test")
        .await
        .unwrap()
        .plaintext
}

fn generate_request(key: &str, listing: ListingId) -> Request<Body> {
    Request::builder()
        .method("POST")
        .uri("/api/proposals/generate-ai")
        .header("content-type", "application/json")
        .header("authorization", format!("Bearer {key}"))
        .body(Body::from(format!(
            r#"{{"listing_id":"{}"}}"#,
            listing.as_uuid()
        )))
        .unwrap()
}

#[sqlx::test(migrations = "../../migrations")]
async fn generates_ai_proposal_and_records_cost(pool: PgPool) {
    let tenant = TenantId::generate();
    let listings = ListingRepo::new(pool.clone());
    let target = listing(tenant);
    listings.upsert(&tenant, &target).await.unwrap();
    let key = api_key(&pool, tenant).await;

    let mut state = AppState::new(pool.clone()).unwrap();
    state.llm = Some(LlmRuntime {
        client: Arc::new(MockLlm),
        model: "small".to_owned(),
        price: TokenPrice {
            input_micros_per_token: Decimal::ONE,
            output_micros_per_token: Decimal::from(4),
        },
    });
    let app = build_router(state);

    let response = app
        .clone()
        .oneshot(generate_request(&key, target.id))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::CREATED);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["price"]["amount"], "105");
    assert_eq!(json["status"], "draft");

    // Maliyet deftere yazıldı: 100×1 + 20×4 = 180 mikro-USD
    let spent = AiUsageRepo::new(pool)
        .spent_micros(&tenant, OffsetDateTime::UNIX_EPOCH)
        .await
        .unwrap();
    assert_eq!(spent, 180);

    // Kullanım özeti ucu aynı veriyi gösterir:
    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/ai/usage")
                .header("authorization", format!("Bearer {key}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["spent_micros"], 180);
    assert!(json["remaining_micros"].is_null());
}

#[sqlx::test(migrations = "../../migrations")]
async fn without_llm_returns_service_unavailable(pool: PgPool) {
    let tenant = TenantId::generate();
    let key = api_key(&pool, tenant).await;
    let app = build_router(AppState::new(pool).unwrap());

    let response = app
        .oneshot(generate_request(&key, ListingId::generate()))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
}
