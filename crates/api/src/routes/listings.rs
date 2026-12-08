//! İlan uçları.

use std::str::FromStr;

use axum::Json;
use axum::extract::{Path, Query, State};
use rust_decimal::Decimal;
use sellerpilot_domain::{Currency, DomainError, Listing, ListingId, Money};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::dto::MoneyDto;
use super::extractors::TenantHeader;
use crate::{ApiError, AppState};

/// Listeleme parametreleri.
#[derive(Debug, Deserialize)]
pub struct ListListingsParams {
    limit: Option<i64>,
}

/// `GET /api/listings` - tenant'ın ilanlarını listeler.
pub async fn list_listings(
    State(state): State<AppState>,
    TenantHeader(tenant): TenantHeader,
    Query(params): Query<ListListingsParams>,
) -> Result<Json<Vec<ListingDto>>, ApiError> {
    let limit = params.limit.unwrap_or(50).clamp(1, 200);
    let listings = state.listings.list(&tenant, limit).await?;
    Ok(Json(listings.into_iter().map(ListingDto::from).collect()))
}

/// `PATCH /api/listings/{id}` gövdesi.
#[derive(Debug, Deserialize)]
pub struct UpdateCostRequest {
    /// `null` maliyeti temizler.
    amount: Option<String>,
    /// Verilmezse TRY.
    currency: Option<String>,
}

/// `PATCH /api/listings/{id}` - ilanın birim maliyetini günceller.
pub async fn update_listing_cost(
    State(state): State<AppState>,
    TenantHeader(tenant): TenantHeader,
    Path(id): Path<Uuid>,
    Json(request): Json<UpdateCostRequest>,
) -> Result<Json<ListingDto>, ApiError> {
    let cost = match request.amount {
        None => None,
        Some(raw) => {
            let amount =
                Decimal::from_str(&raw).map_err(|_| DomainError::InvalidAmount(raw.clone()))?;
            let currency = match request.currency.as_deref() {
                None => Currency::Try,
                Some(code) => Currency::from_code(code)
                    .ok_or(DomainError::InvariantViolated("bilinmeyen para birimi"))?,
            };
            Some(Money::new(amount, currency)?)
        }
    };

    let listing = state
        .listings
        .set_cost(&tenant, ListingId::from_uuid(id), cost)
        .await?;
    Ok(Json(ListingDto::from(listing)))
}

/// İlanın API temsili.
#[derive(Debug, Serialize)]
pub struct ListingDto {
    pub id: Uuid,
    pub barcode: String,
    pub title: String,
    pub price: MoneyDto,
    pub quantity: u32,
    /// Satıcı maliyet girmemişse `null`.
    pub cost: Option<MoneyDto>,
}

impl From<Listing> for ListingDto {
    fn from(listing: Listing) -> Self {
        Self {
            id: listing.id.as_uuid(),
            barcode: listing.barcode,
            title: listing.title,
            price: listing.price.into(),
            quantity: listing.quantity,
            cost: listing.cost.map(MoneyDto::from),
        }
    }
}
