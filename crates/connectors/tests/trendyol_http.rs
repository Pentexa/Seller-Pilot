//! Trendyol HTTP istemcisi sözleşme testleri (`wiremock`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use std::str::FromStr;
use std::time::Duration;

use rust_decimal::Decimal;
use sellerpilot_connectors::trendyol::{TrendyolConfig, TrendyolHttpClient};
use sellerpilot_domain::{Currency, DomainError, Money};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const SELLER_ID: u64 = 123;
const PATH: &str = "/integration/inventory/sellers/123/products/price-and-inventory";

fn config(base_url: String) -> TrendyolConfig {
    TrendyolConfig::new(
        base_url,
        "api-key",
        "api-secret",
        SELLER_ID,
        Duration::from_secs(5),
    )
    .unwrap()
}

fn money(value: &str) -> Money {
    Money::new(Decimal::from_str(value).unwrap(), Currency::Try).unwrap()
}

async fn client_with(response: ResponseTemplate) -> (MockServer, TrendyolHttpClient) {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(PATH))
        .respond_with(response)
        .mount(&server)
        .await;
    let client = TrendyolHttpClient::new(config(server.uri())).unwrap();
    (server, client)
}

#[tokio::test]
async fn sends_authenticated_price_update() {
    let (server, client) = client_with(ResponseTemplate::new(200)).await;

    client
        .update_price_and_stock("SKU-1", 5, money("100.50"), money("110.00"))
        .await
        .unwrap();

    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
    let request = &requests[0];

    let authorization = request
        .headers
        .get("authorization")
        .expect("auth başlığı")
        .to_str()
        .unwrap();
    assert!(authorization.starts_with("Basic "));

    let body: serde_json::Value = serde_json::from_slice(&request.body).unwrap();
    assert_eq!(body["items"][0]["barcode"], "SKU-1");
    assert_eq!(body["items"][0]["quantity"], 5);
    // Tutar JSON sayısı olarak, string temsilini bozmadan:
    assert_eq!(body["items"][0]["salePrice"].to_string(), "100.50");
    assert_eq!(body["items"][0]["listPrice"].to_string(), "110.00");
}

#[tokio::test]
async fn rate_limit_is_transient() {
    let (_server, client) = client_with(ResponseTemplate::new(429)).await;

    let result = client
        .update_price_and_stock("SKU-1", 1, money("10"), money("10"))
        .await;
    assert!(matches!(result, Err(DomainError::MarketplaceTransient(_))));
}

#[tokio::test]
async fn server_error_is_transient() {
    let (_server, client) = client_with(ResponseTemplate::new(503)).await;

    let result = client
        .update_price_and_stock("SKU-1", 1, money("10"), money("10"))
        .await;
    assert!(matches!(result, Err(DomainError::MarketplaceTransient(_))));
}

#[tokio::test]
async fn bad_request_is_permanent() {
    let (_server, client) = client_with(ResponseTemplate::new(400)).await;

    let result = client
        .update_price_and_stock("SKU-1", 1, money("10"), money("10"))
        .await;
    assert!(matches!(result, Err(DomainError::MarketplacePermanent(_))));
}

#[tokio::test]
async fn mismatched_currencies_are_rejected_before_http() {
    let (server, client) = client_with(ResponseTemplate::new(200)).await;
    let usd = Money::new(Decimal::ONE, Currency::Usd).unwrap();

    let result = client
        .update_price_and_stock("SKU-1", 1, money("10"), usd)
        .await;
    assert!(matches!(result, Err(DomainError::CurrencyMismatch { .. })));
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn fetches_products_as_raw_payload() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/integration/product/sellers/123/products"))
        .respond_with(ResponseTemplate::new(200).set_body_string(r#"{"content":[]}"#))
        .mount(&server)
        .await;
    let client = TrendyolHttpClient::new(config(server.uri())).unwrap();

    let raw = client.fetch_products(0, 50).await.unwrap();

    assert_eq!(raw.body, br#"{"content":[]}"#.to_vec());
    assert!(raw.endpoint.contains("page=0&size=50"));
}

#[tokio::test]
async fn fetch_products_maps_server_error_to_transient() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&server)
        .await;
    let client = TrendyolHttpClient::new(config(server.uri())).unwrap();

    let result = client.fetch_products(0, 50).await;

    assert!(matches!(result, Err(DomainError::MarketplaceTransient(_))));
}

#[tokio::test]
async fn fetches_orders_as_raw_payload() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/integration/order/sellers/123/orders"))
        .respond_with(ResponseTemplate::new(200).set_body_string(r#"{"content":[]}"#))
        .mount(&server)
        .await;
    let client = TrendyolHttpClient::new(config(server.uri())).unwrap();

    let raw = client.fetch_orders(0, 50).await.unwrap();

    assert_eq!(raw.body, br#"{"content":[]}"#.to_vec());
    assert!(raw.endpoint.contains("page=0&size=50"));
}
