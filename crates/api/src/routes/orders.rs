//! Sipariş uçları.

use axum::Json;
use axum::extract::{Query, State};
use sellerpilot_domain::Order;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

use super::dto::MoneyDto;
use super::extractors::TenantHeader;
use crate::{ApiError, AppState};

/// Listeleme parametreleri.
#[derive(Debug, Deserialize)]
pub struct ListParams {
    limit: Option<i64>,
}

/// `GET /api/orders` - tenant'ın siparişlerini listeler.
pub async fn list_orders(
    State(state): State<AppState>,
    TenantHeader(tenant): TenantHeader,
    Query(params): Query<ListParams>,
) -> Result<Json<Vec<OrderDto>>, ApiError> {
    let limit = params.limit.unwrap_or(50).clamp(1, 200);
    let orders = state.orders.list(&tenant, limit).await?;
    Ok(Json(orders.into_iter().map(OrderDto::from).collect()))
}

/// Siparişin API temsili.
#[derive(Debug, Serialize)]
pub struct OrderDto {
    pub id: Uuid,
    pub external_id: String,
    pub marketplace: &'static str,
    pub status: String,
    pub gross_total: MoneyDto,
    pub total_discount: MoneyDto,
    #[serde(with = "time::serde::rfc3339")]
    pub ordered_at: OffsetDateTime,
    pub line_count: usize,
}

impl From<Order> for OrderDto {
    fn from(order: Order) -> Self {
        Self {
            id: order.id.as_uuid(),
            external_id: order.external_id,
            marketplace: order.marketplace.code(),
            status: order.status.code().to_owned(),
            gross_total: order.gross_total.into(),
            total_discount: order.total_discount.into(),
            ordered_at: order.ordered_at,
            line_count: order.lines.len(),
        }
    }
}
