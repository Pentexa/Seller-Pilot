//! Trendyol sipariş sayfası DTO'ları ve kanonik modele eşleme.
//!
//! Şema: `GET /integration/order/sellers/{sellerId}/orders` yanıtı.
//! Bilinmeyen alanlar yok sayılır (pazaryeri alan ekleyebilir); bilinmeyen
//! durumlar `OrderStatus::Other` olarak korunur.

use std::num::NonZeroU32;

use rust_decimal::Decimal;
use sellerpilot_domain::{
    Currency, DomainError, Marketplace, Money, Order, OrderId, OrderLine, OrderStatus, TenantId,
};
use serde::Deserialize;
use time::OffsetDateTime;

use super::json::decimal_from_json;

/// Trendyol sipariş listesi yanıtı.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OrdersPageDto {
    content: Vec<OrderDto>,
}

/// Tek bir sipariş paketi.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OrderDto {
    order_number: String,
    #[serde(deserialize_with = "decimal_from_json")]
    gross_amount: Decimal,
    #[serde(default, deserialize_with = "decimal_from_json")]
    total_discount: Decimal,
    status: String,
    /// Epoch milisaniye.
    order_date: i64,
    lines: Vec<OrderLineDto>,
}

/// Sipariş satırı.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OrderLineDto {
    #[serde(default)]
    line_id: Option<u64>,
    #[serde(default)]
    barcode: Option<String>,
    quantity: NonZeroU32,
    #[serde(deserialize_with = "decimal_from_json")]
    amount: Decimal,
    #[serde(default, deserialize_with = "decimal_from_json")]
    discount: Decimal,
}

/// Sipariş sayfasını kanonik siparişlere çevirir.
pub(super) fn normalize_orders_page(
    tenant: &TenantId,
    body: &[u8],
) -> Result<Vec<Order>, DomainError> {
    let page: OrdersPageDto = serde_json::from_slice(body).map_err(|error| {
        DomainError::MarketplacePermanent(format!(
            "Trendyol sipariş sayfası ayrıştırılamadı: {error}"
        ))
    })?;

    page.content
        .iter()
        .map(|dto| normalize_order(tenant, dto))
        .collect()
}

fn normalize_order(tenant: &TenantId, dto: &OrderDto) -> Result<Order, DomainError> {
    if dto.lines.is_empty() {
        return Err(DomainError::EmptyCollection);
    }

    let ordered_at =
        OffsetDateTime::from_unix_timestamp_nanos(i128::from(dto.order_date) * 1_000_000)
            .map_err(|_| DomainError::InvalidTimestamp(dto.order_date))?;

    let lines = dto
        .lines
        .iter()
        .map(normalize_line)
        .collect::<Result<Vec<_>, _>>()?;

    Ok(Order {
        id: OrderId::generate(),
        tenant: *tenant,
        marketplace: Marketplace::Trendyol,
        external_id: dto.order_number.clone(),
        status: map_status(&dto.status),
        gross_total: Money::new(dto.gross_amount, Currency::Try)?,
        total_discount: Money::new(dto.total_discount, Currency::Try)?,
        ordered_at,
        lines,
    })
}

fn normalize_line(dto: &OrderLineDto) -> Result<OrderLine, DomainError> {
    Ok(OrderLine {
        external_line_id: dto.line_id.map(|id| id.to_string()),
        barcode: dto.barcode.clone(),
        quantity: dto.quantity,
        line_total: Money::new(dto.amount, Currency::Try)?,
        discount: Money::new(dto.discount, Currency::Try)?,
    })
}

/// Trendyol durumunu kanonik duruma eşler; bilinmeyenler kaybolmaz.
fn map_status(raw: &str) -> OrderStatus {
    match raw {
        "Created" => OrderStatus::Created,
        "Picking" => OrderStatus::Picking,
        "Invoiced" => OrderStatus::Invoiced,
        "Shipping" | "Shipped" => OrderStatus::Shipped,
        "Delivered" => OrderStatus::Delivered,
        "UnDelivered" | "Undelivered" => OrderStatus::Undelivered,
        "Returned" => OrderStatus::Returned,
        "Cancelled" => OrderStatus::Cancelled,
        other => OrderStatus::Other(other.to_owned()),
    }
}
