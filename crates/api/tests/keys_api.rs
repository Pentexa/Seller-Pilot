//! API anahtarı yönetimi entegrasyon testleri.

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
async fn key_lifecycle(pool: PgPool) {
    let tenant = TenantId::generate();
    let key = api_key(&pool, tenant).await;
    let app = build_router(AppState::new(pool).unwrap());

    // Yeni anahtar üret:
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/keys")
                .header("content-type", "application/json")
                .header("authorization", format!("Bearer {key}"))
                .body(Body::from(r#"{"label":"ikinci"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    let new_key = json["api_key"].as_str().unwrap().to_owned();
    let new_id = json["id"].as_str().unwrap().to_owned();

    // Liste iki etkin anahtar gösterir:
    let response = app
        .clone()
        .oneshot(authed("GET", "/api/keys", &key))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json.as_array().unwrap().len(), 2);

    // İptal:
    let response = app
        .clone()
        .oneshot(authed("POST", &format!("/api/keys/{new_id}/revoke"), &key))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);

    // İptal edilen anahtar artık kimlik doğrulamaz:
    let response = app
        .clone()
        .oneshot(authed("GET", "/api/keys", &new_key))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

    // Eski anahtar hâlâ çalışır:
    let response = app.oneshot(authed("GET", "/api/keys", &key)).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
}

#[sqlx::test(migrations = "../../migrations")]
async fn revoking_unknown_key_is_not_found(pool: PgPool) {
    let tenant = TenantId::generate();
    let key = api_key(&pool, tenant).await;
    let app = build_router(AppState::new(pool).unwrap());

    let response = app
        .oneshot(authed(
            "POST",
            &format!("/api/keys/{}/revoke", uuid::Uuid::new_v4()),
            &key,
        ))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}
