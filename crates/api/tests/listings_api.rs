//! İlan API'si entegrasyon testleri.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use std::str::FromStr;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use rust_decimal::Decimal;
use sellerpilot_api::{AppState, build_router};
use sellerpilot_domain::{Currency, Listing, ListingId, Marketplace, Money, TenantId};
use sellerpilot_store::{ApiKeyRepo, ListingRepo};
use sqlx::PgPool;
use tower::ServiceExt;

fn money(value: &str) -> Money {
    Money::new(Decimal::from_str(value).unwrap(), Currency::Try).unwrap()
}

fn listing(tenant: TenantId, barcode: &str, cost: Option<&str>) -> Listing {
    Listing {
        id: ListingId::generate(),
        tenant,
        marketplace: Marketplace::Trendyol,
        barcode: barcode.to_owned(),
        title: "Pamuklu Tişört".to_owned(),
        price: money("99.90"),
        quantity: 5,
        cost: cost.map(money),
    }
}

async fn api_key(pool: &PgPool, tenant: TenantId) -> String {
    ApiKeyRepo::new(pool.clone())
        .create(&tenant, "test")
        .await
        .unwrap()
        .plaintext
}

fn list_request(key: &str) -> Request<Body> {
    Request::builder()
        .uri("/api/listings")
        .header("authorization", format!("Bearer {key}"))
        .body(Body::empty())
        .unwrap()
}

fn patch_cost_request(key: &str, id: ListingId, body: &str) -> Request<Body> {
    Request::builder()
        .method("PATCH")
        .uri(format!("/api/listings/{}", id.as_uuid()))
        .header("content-type", "application/json")
        .header("authorization", format!("Bearer {key}"))
        .body(Body::from(body.to_owned()))
        .unwrap()
}

#[sqlx::test(migrations = "../../migrations")]
async fn list_listings_is_tenant_scoped(pool: PgPool) {
    let tenant_a = TenantId::generate();
    let tenant_b = TenantId::generate();
    let listings = ListingRepo::new(pool.clone());
    listings
        .upsert(&tenant_a, &listing(tenant_a, "SKU-1", Some("60.00")))
        .await
        .unwrap();
    listings
        .upsert(&tenant_a, &listing(tenant_a, "SKU-2", None))
        .await
        .unwrap();
    let key_a = api_key(&pool, tenant_a).await;
    let key_b = api_key(&pool, tenant_b).await;

    let app = build_router(AppState::new(pool).unwrap());

    let response = app.clone().oneshot(list_request(&key_a)).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    let items = json.as_array().unwrap();
    assert_eq!(items.len(), 2);
    // Maliyet string olarak, para birimiyle döner; maliyetsiz ilanda null:
    let with_cost = items
        .iter()
        .find(|item| item["barcode"] == "SKU-1")
        .expect("SKU-1 var");
    assert_eq!(with_cost["cost"]["amount"], "60");
    assert_eq!(with_cost["cost"]["currency"], "TRY");
    let without_cost = items
        .iter()
        .find(|item| item["barcode"] == "SKU-2")
        .expect("SKU-2 var");
    assert!(without_cost["cost"].is_null());

    // Başka tenant boş liste görür:
    let response = app.oneshot(list_request(&key_b)).await.unwrap();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json.as_array().unwrap().len(), 0);
}

#[sqlx::test(migrations = "../../migrations")]
async fn update_cost_sets_and_clears(pool: PgPool) {
    let tenant = TenantId::generate();
    let listings = ListingRepo::new(pool.clone());
    let target = listing(tenant, "SKU-1", None);
    listings.upsert(&tenant, &target).await.unwrap();
    let key = api_key(&pool, tenant).await;

    let app = build_router(AppState::new(pool).unwrap());

    let response = app
        .clone()
        .oneshot(patch_cost_request(
            &key,
            target.id,
            r#"{"amount":"60.00","currency":"TRY"}"#,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["cost"]["amount"], "60");

    // `null` maliyeti temizler:
    let response = app
        .oneshot(patch_cost_request(&key, target.id, r#"{"amount":null}"#))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert!(json["cost"].is_null());
}
