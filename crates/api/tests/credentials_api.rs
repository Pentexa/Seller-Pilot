//! Pazaryeri kimlik bilgisi API'si entegrasyon testleri.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use sellerpilot_api::{AppState, build_router};
use sellerpilot_domain::TenantId;
use sellerpilot_store::ApiKeyRepo;
use sqlx::PgPool;
use tower::ServiceExt;

async fn api_key(pool: &PgPool, tenant: TenantId) -> String {
    ApiKeyRepo::new(pool.clone())
        .create(&tenant, "test")
        .await
        .unwrap()
        .plaintext
}

fn authed(method: &str, uri: &str, key: &str) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(uri)
        .header("authorization", format!("Bearer {key}"))
        .body(Body::empty())
        .unwrap()
}

#[sqlx::test(migrations = "../../migrations")]
async fn credentials_lifecycle_without_leaking_secrets(pool: PgPool) {
    let tenant = TenantId::generate();
    let key = api_key(&pool, tenant).await;
    let app = build_router(AppState::new(pool).unwrap());

    // Yaz:
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri("/api/marketplace-credentials/trendyol")
                .header("content-type", "application/json")
                .header("authorization", format!("Bearer {key}"))
                .body(Body::from(
                    r#"{"seller_id":123,"api_key":"gizli-anahtar","api_secret":"gizli-sir"}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let text = String::from_utf8(body.to_vec()).unwrap();
    assert!(!text.contains("gizli-anahtar"), "sır yanıtta dönmemeli");
    assert!(!text.contains("gizli-sir"), "sır yanıtta dönmemeli");

    // Listele: yalnızca meta veri.
    let response = app
        .clone()
        .oneshot(authed("GET", "/api/marketplace-credentials", &key))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let text = String::from_utf8(body.to_vec()).unwrap();
    assert!(!text.contains("gizli-anahtar"));
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(json.as_array().unwrap().len(), 1);
    assert_eq!(json[0]["marketplace"], "trendyol");
    assert_eq!(json[0]["seller_id"], 123);

    // Sil:
    let response = app
        .clone()
        .oneshot(authed(
            "DELETE",
            "/api/marketplace-credentials/trendyol",
            &key,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);

    // Artık yok:
    let response = app
        .oneshot(authed("GET", "/api/marketplace-credentials", &key))
        .await
        .unwrap();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json.as_array().unwrap().len(), 0);
}

#[sqlx::test(migrations = "../../migrations")]
async fn unknown_marketplace_is_rejected(pool: PgPool) {
    let tenant = TenantId::generate();
    let key = api_key(&pool, tenant).await;
    let app = build_router(AppState::new(pool).unwrap());

    let response = app
        .clone()
        .oneshot(authed("GET", "/api/marketplace-credentials", &key))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let response = app
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri("/api/marketplace-credentials/uzaypazari")
                .header("content-type", "application/json")
                .header("authorization", format!("Bearer {key}"))
                .body(Body::from(
                    r#"{"seller_id":1,"api_key":"k","api_secret":"s"}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
}
