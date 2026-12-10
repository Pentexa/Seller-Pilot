//! Trendyol istemcisi testleri: gerçek Postgres + `wiremock` pazaryeri.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use std::str::FromStr;
use std::time::Duration;

use rust_decimal::Decimal;
use sellerpilot_domain::{
    Currency, DraftProposal, Listing, ListingId, Marketplace, Money, ProposedAction, TenantId,
    UserId,
};
use sellerpilot_executor::MarketplaceClient;
use sellerpilot_store::credentials::MarketplaceCredentials;
use sellerpilot_store::{CredentialsRepo, ListingRepo};
use sellerpilot_worker::TrendyolMarketplaceClient;
use sqlx::PgPool;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const SELLER_ID: i64 = 123;
const PATH: &str = "/integration/inventory/sellers/123/products/price-and-inventory";

fn money(value: &str) -> Money {
    Money::new(Decimal::from_str(value).unwrap(), Currency::Try).unwrap()
}

fn client(pool: &PgPool, base_url: String) -> TrendyolMarketplaceClient {
    TrendyolMarketplaceClient::new(
        ListingRepo::new(pool.clone()),
        CredentialsRepo::new(pool.clone()),
        base_url,
        Duration::from_secs(5),
    )
}

async fn seed_listing(pool: &PgPool, tenant: TenantId, barcode: &str) -> ListingId {
    let listing = Listing {
        id: ListingId::generate(),
        tenant,
        marketplace: Marketplace::Trendyol,
        barcode: barcode.to_owned(),
        title: "Pamuklu Tişört".to_owned(),
        price: money("90.00"),
        quantity: 7,
        cost: None,
    };
    ListingRepo::new(pool.clone())
        .upsert(&tenant, &listing)
        .await
        .unwrap();
    listing.id
}

async fn seed_credentials(pool: &PgPool, tenant: TenantId) {
    let credentials = MarketplaceCredentials::new(
        tenant,
        Marketplace::Trendyol,
        SELLER_ID,
        "api-key",
        "api-secret",
    )
    .unwrap();
    CredentialsRepo::new(pool.clone())
        .upsert(&credentials)
        .await
        .unwrap();
}

fn proposal(
    tenant: TenantId,
    listing: ListingId,
    price: &str,
) -> sellerpilot_domain::ApprovedProposal {
    DraftProposal::new(
        tenant,
        ProposedAction::UpdatePrice {
            listing,
            new_price: money(price),
        },
    )
    .approve(UserId::generate())
}

#[sqlx::test(migrations = "../../migrations")]
async fn writes_price_for_listed_barcode(pool: PgPool) {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(PATH))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;

    let tenant = TenantId::generate();
    let listing_id = seed_listing(&pool, tenant, "SKU-1").await;
    seed_credentials(&pool, tenant).await;

    client(&pool, server.uri())
        .execute(&proposal(tenant, listing_id, "100.00"))
        .await
        .unwrap();

    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
    let body: serde_json::Value = serde_json::from_slice(&requests[0].body).unwrap();
    assert_eq!(body["items"][0]["barcode"], "SKU-1");
    assert_eq!(body["items"][0]["quantity"], 7);
    assert_eq!(body["items"][0]["salePrice"].to_string(), "100.00");
}

#[sqlx::test(migrations = "../../migrations")]
async fn missing_credentials_fails_without_http(pool: PgPool) {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;

    let tenant = TenantId::generate();
    let listing_id = seed_listing(&pool, tenant, "SKU-1").await;

    let result = client(&pool, server.uri())
        .execute(&proposal(tenant, listing_id, "100.00"))
        .await;

    assert!(matches!(
        result,
        Err(sellerpilot_domain::DomainError::NotFound(_))
    ));
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[sqlx::test(migrations = "../../migrations")]
async fn unknown_listing_fails_without_http(pool: PgPool) {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;

    let tenant = TenantId::generate();
    seed_credentials(&pool, tenant).await;

    let result = client(&pool, server.uri())
        .execute(&proposal(tenant, ListingId::generate(), "100.00"))
        .await;

    assert!(matches!(
        result,
        Err(sellerpilot_domain::DomainError::NotFound(_))
    ));
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[sqlx::test(migrations = "../../migrations")]
async fn other_tenants_listing_is_invisible(pool: PgPool) {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;

    let owner = TenantId::generate();
    let intruder = TenantId::generate();
    let listing_id = seed_listing(&pool, owner, "SKU-1").await;
    seed_credentials(&pool, intruder).await;

    // Başka tenant'ın ilanı bu tenant için görünmez:
    let result = client(&pool, server.uri())
        .execute(&proposal(intruder, listing_id, "100.00"))
        .await;

    assert!(matches!(
        result,
        Err(sellerpilot_domain::DomainError::NotFound(_))
    ));
    assert!(server.received_requests().await.unwrap().is_empty());
}
