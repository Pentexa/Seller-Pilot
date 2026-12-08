//! Ürün senkronu entegrasyon testi: gerçek Postgres + `wiremock` pazaryeri.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::time::Duration;

use sellerpilot_connectors::trendyol::{TrendyolConfig, TrendyolHttpClient};
use sellerpilot_domain::{DomainError, Marketplace, TenantId};
use sellerpilot_store::ListingRepo;
use sellerpilot_worker::TrendyolProductSync;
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
