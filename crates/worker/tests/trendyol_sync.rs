//! Ürün senkronu entegrasyon testi: gerçek Postgres + `wiremock` pazaryeri.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::time::Duration;

use sellerpilot_connectors::trendyol::{TrendyolConfig, TrendyolHttpClient};
use sellerpilot_domain::{DomainError, Marketplace, TenantId};
use sellerpilot_store::{ListingRepo, OrderRepo};
use sellerpilot_worker::{TrendyolOrderSync, TrendyolProductSync};
use sqlx::PgPool;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const SELLER_ID: u64 = 123;
const PRODUCTS_PATH: &str = "/integration/product/sellers/123/products";

const PRODUCTS_BODY: &str = r#"{"page":0,"size":50,"content":[
  {"barcode":"SKU-1001","title":"Pamuklu Tişört","quantity":12,"salePrice":99.9,"currencyType":"TRY"}
]}"#;

fn http(base_url: String) -> TrendyolHttpClient {
    let config = TrendyolConfig::new(
        base_url,
        "api-key",
        "api-secret",
        SELLER_ID,
        Duration::from_secs(5),
    )
    .unwrap();
    TrendyolHttpClient::new(config).unwrap()
}

#[sqlx::test(migrations = "../../migrations")]
async fn syncs_products_into_listings(pool: PgPool) {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(PRODUCTS_PATH))
        .respond_with(ResponseTemplate::new(200).set_body_string(PRODUCTS_BODY))
        .mount(&server)
        .await;

    let tenant = TenantId::generate();
    let listings = ListingRepo::new(pool);
    let sync = TrendyolProductSync::new(tenant, http(server.uri()), listings.clone());

    let written = sync.sync_page(0, 50).await.unwrap();

    assert_eq!(written, 1);
    let listing = listings
        .find_by_barcode(&tenant, Marketplace::Trendyol, "SKU-1001")
        .await
        .unwrap()
        .expect("ilan yazıldı");
    assert_eq!(listing.quantity, 12);
}

#[sqlx::test(migrations = "../../migrations")]
async fn marketplace_error_does_not_touch_db(pool: PgPool) {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(PRODUCTS_PATH))
        .respond_with(ResponseTemplate::new(500))
        .mount(&server)
        .await;

    let tenant = TenantId::generate();
    let listings = ListingRepo::new(pool);
    let sync = TrendyolProductSync::new(tenant, http(server.uri()), listings.clone());

    let result = sync.sync_page(0, 50).await;

    assert!(matches!(result, Err(DomainError::MarketplaceTransient(_))));
    assert!(
        listings
            .find_by_barcode(&tenant, Marketplace::Trendyol, "SKU-1001")
            .await
            .unwrap()
            .is_none()
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn syncs_orders_into_db(pool: PgPool) {
    let server = MockServer::start().await;
    let body = r#"{"content":[
      {
        "orderNumber": "5109320855",
        "grossAmount": 195.99,
        "totalDiscount": 10.0,
        "status": "Delivered",
        "orderDate": 1685971271000,
        "lines": [
          {"lineId": 1, "barcode": "SKU-1", "quantity": 2, "amount": 97.995, "discount": 0}
        ]
      }
    ]}"#;
    Mock::given(method("GET"))
        .and(path("/integration/order/sellers/123/orders"))
        .respond_with(ResponseTemplate::new(200).set_body_string(body))
        .mount(&server)
        .await;

    let tenant = TenantId::generate();
    let orders = OrderRepo::new(pool);
    let sync = TrendyolOrderSync::new(tenant, http(server.uri()), orders.clone());

    let written = sync.sync_page(0, 50).await.unwrap();

    assert_eq!(written, 1);
    let stored = orders.list(&tenant, 10).await.unwrap();
    assert_eq!(stored.len(), 1);
    assert_eq!(stored.first().expect("sipariş").external_id, "5109320855");
}
