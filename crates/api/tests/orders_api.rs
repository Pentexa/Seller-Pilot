//! API entegrasyon testleri: gerçek Postgres + router üzerinden HTTP.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use std::num::NonZeroU32;
use std::str::FromStr;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use rust_decimal::Decimal;
use sellerpilot_api::{AppState, build_router};
use sellerpilot_domain::{
    Currency, Marketplace, Money, Order, OrderId, OrderLine, OrderStatus, TenantId,
};
use sellerpilot_store::OrderRepo;
use sqlx::PgPool;
use time::OffsetDateTime;
use tower::ServiceExt;

fn money(value: &str) -> Money {
    Money::new(Decimal::from_str(value).unwrap(), Currency::Try).unwrap()
}

fn order(tenant: TenantId, external_id: &str) -> Order {
    Order {
        id: OrderId::generate(),
        tenant,
        marketplace: Marketplace::Trendyol,
        external_id: external_id.to_owned(),
        status: OrderStatus::Delivered,
        gross_total: money("195.99"),
        total_discount: money("10.00"),
        ordered_at: OffsetDateTime::UNIX_EPOCH,
        lines: vec![OrderLine {
            external_line_id: None,
            barcode: Some("SKU-1001".to_owned()),
            quantity: NonZeroU32::new(1).unwrap(),
            line_total: money("195.99"),
            discount: money("0"),
        }],
    }
}

fn get_orders(tenant: TenantId) -> Request<Body> {
    Request::builder()
        .uri("/api/orders")
        .header("x-tenant-id", tenant.as_uuid().to_string())
        .body(Body::empty())
        .unwrap()
}

#[sqlx::test(migrations = "../../migrations")]
async fn health_endpoints(pool: PgPool) {
    let app = build_router(AppState::new(pool).unwrap());

    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/healthz")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let response = app
        .oneshot(
            Request::builder()
                .uri("/readyz")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
}

#[sqlx::test(migrations = "../../migrations")]
async fn list_orders_is_tenant_scoped(pool: PgPool) {
    let tenant_a = TenantId::generate();
    let tenant_b = TenantId::generate();
    let repo = OrderRepo::new(pool.clone());
    repo.upsert(&tenant_a, &order(tenant_a, "5109320855"))
        .await
        .unwrap();

    let app = build_router(AppState::new(pool).unwrap());

    // A tenant'ı kendi siparişini görür:
    let response = app.clone().oneshot(get_orders(tenant_a)).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json.as_array().unwrap().len(), 1);
    assert_eq!(json[0]["external_id"], "5109320855");
    // Para string olarak döner, float olarak değil:
    assert_eq!(json[0]["gross_total"]["amount"], "195.99");

    // B tenant'ı boş liste görür:
    let response = app.oneshot(get_orders(tenant_b)).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json.as_array().unwrap().len(), 0);
}

#[sqlx::test(migrations = "../../migrations")]
async fn list_orders_requires_valid_tenant_header(pool: PgPool) {
    let app = build_router(AppState::new(pool).unwrap());

    // Başlık yok → 401
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/orders")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

    // Bozuk UUID → 400
    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/orders")
                .header("x-tenant-id", "not-a-uuid")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}
