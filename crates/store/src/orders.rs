//! Kanonik siparişlerin kalıcılığı.
//!
//! Tüm sorgular `&TenantId` alır ve `tenant_id` filtresi içerir.

use std::num::NonZeroU32;

use rust_decimal::Decimal;
use sellerpilot_domain::{
    Currency, DomainError, Marketplace, Money, Order, OrderId, OrderLine, OrderStatus, TenantId,
};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::map_sqlx_error;

/// Sipariş deposu.
#[derive(Clone, Debug)]
pub struct OrderRepo {
    pool: PgPool,
}

impl OrderRepo {
    /// Bağlantı havuzuyla oluşturur.
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Siparişi satırlarıyla birlikte yazar; aynı `(tenant, marketplace, external_id)`
    /// varsa günceller. Kayıt zaten varsa iç kimlik DB'ninki olarak korunur.
    pub async fn upsert(&self, tenant: &TenantId, order: &Order) -> Result<(), DomainError> {
        if order.gross_total.currency() != order.total_discount.currency() {
            return Err(DomainError::CurrencyMismatch {
                expected: order.gross_total.currency(),
                actual: order.total_discount.currency(),
            });
        }
        let currency = order.gross_total.currency();

        let mut tx = self.pool.begin().await.map_err(map_sqlx_error)?;

        let order_id = sqlx::query_scalar!(
            r#"
            INSERT INTO orders
                (id, tenant_id, marketplace, external_id, status,
                 gross_total, total_discount, currency, ordered_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
            ON CONFLICT (tenant_id, marketplace, external_id) DO UPDATE SET
                status = EXCLUDED.status,
                gross_total = EXCLUDED.gross_total,
                total_discount = EXCLUDED.total_discount,
                currency = EXCLUDED.currency,
                ordered_at = EXCLUDED.ordered_at,
                updated_at = now()
            RETURNING id
            "#,
            order.id.as_uuid(),
            tenant.as_uuid(),
            order.marketplace.code(),
            order.external_id,
            order.status.code(),
            order.gross_total.amount(),
            order.total_discount.amount(),
            currency.code(),
            order.ordered_at,
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;

        sqlx::query!(
            "DELETE FROM order_lines WHERE order_id = $1 AND tenant_id = $2",
            order_id,
            tenant.as_uuid()
        )
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;

        for line in &order.lines {
            if line.line_total.currency() != currency || line.discount.currency() != currency {
                return Err(DomainError::CurrencyMismatch {
                    expected: currency,
                    actual: line.line_total.currency(),
                });
            }
            let quantity = i32::try_from(line.quantity.get())
                .map_err(|_| DomainError::InvariantViolated("quantity i32'ye sığmıyor"))?;
            sqlx::query!(
                r#"
                INSERT INTO order_lines
                    (order_id, tenant_id, external_line_id, barcode, quantity,
                     line_total, discount, currency)
                VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
                "#,
                order_id,
                tenant.as_uuid(),
                line.external_line_id.as_deref(),
                line.barcode.as_deref(),
                quantity,
                line.line_total.amount(),
                line.discount.amount(),
                currency.code(),
            )
            .execute(&mut *tx)
            .await
            .map_err(map_sqlx_error)?;
        }

        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(())
    }

    /// Pazaryeri sipariş numarasıyla getirir.
    pub async fn find_by_external_id(
        &self,
        tenant: &TenantId,
        marketplace: Marketplace,
        external_id: &str,
    ) -> Result<Option<Order>, DomainError> {
        let row = sqlx::query_as!(
            OrderRow,
            r#"
            SELECT id, marketplace, external_id, status, gross_total,
                   total_discount, currency, ordered_at
            FROM orders
            WHERE tenant_id = $1 AND marketplace = $2 AND external_id = $3
            "#,
            tenant.as_uuid(),
            marketplace.code(),
            external_id,
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(map_sqlx_error)?;

        match row {
            None => Ok(None),
            Some(row) => {
                let lines = self.lines_for(tenant, row.id).await?;
                row_to_order(tenant, row, lines).map(Some)
            }
        }
    }

    /// Tenant'ın siparişlerini en yeniden eskiye listeler.
    pub async fn list(&self, tenant: &TenantId, limit: i64) -> Result<Vec<Order>, DomainError> {
        let rows = sqlx::query_as!(
            OrderRow,
            r#"
            SELECT id, marketplace, external_id, status, gross_total,
                   total_discount, currency, ordered_at
            FROM orders
            WHERE tenant_id = $1
            ORDER BY ordered_at DESC
            LIMIT $2
            "#,
            tenant.as_uuid(),
            limit,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_error)?;

        let mut orders = Vec::with_capacity(rows.len());
        for row in rows {
            let lines = self.lines_for(tenant, row.id).await?;
            orders.push(row_to_order(tenant, row, lines)?);
        }
        Ok(orders)
    }

    async fn lines_for(
        &self,
        tenant: &TenantId,
        order_id: Uuid,
    ) -> Result<Vec<LineRow>, DomainError> {
        sqlx::query_as!(
            LineRow,
            r#"
            SELECT external_line_id, barcode, quantity, line_total, discount, currency
            FROM order_lines
            WHERE order_id = $1 AND tenant_id = $2
            "#,
            order_id,
            tenant.as_uuid(),
        )
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_error)
    }
}

struct OrderRow {
    id: Uuid,
    marketplace: String,
    external_id: String,
    status: String,
    gross_total: Decimal,
    total_discount: Decimal,
    currency: String,
    ordered_at: OffsetDateTime,
}

struct LineRow {
    external_line_id: Option<String>,
    barcode: Option<String>,
    quantity: i32,
    line_total: Decimal,
    discount: Decimal,
    currency: String,
}

fn row_to_order(
    tenant: &TenantId,
    row: OrderRow,
    lines: Vec<LineRow>,
) -> Result<Order, DomainError> {
    let marketplace = Marketplace::from_code(&row.marketplace)
        .ok_or(DomainError::InvariantViolated("bilinmeyen pazaryeri kodu"))?;
    let currency = Currency::from_code(&row.currency)
        .ok_or(DomainError::InvariantViolated("bilinmeyen para birimi"))?;

    let lines = lines
        .into_iter()
        .map(|line| line_row_to_line(line, currency))
        .collect::<Result<Vec<_>, _>>()?;

    Ok(Order {
        id: OrderId::from_uuid(row.id),
        tenant: *tenant,
        marketplace,
        external_id: row.external_id,
        status: OrderStatus::from_code(&row.status),
        gross_total: Money::new(row.gross_total, currency)?,
        total_discount: Money::new(row.total_discount, currency)?,
        ordered_at: row.ordered_at,
        lines,
    })
}

fn line_row_to_line(row: LineRow, order_currency: Currency) -> Result<OrderLine, DomainError> {
    if row.currency != order_currency.code() {
        let actual = Currency::from_code(&row.currency)
            .ok_or(DomainError::InvariantViolated("bilinmeyen para birimi"))?;
        return Err(DomainError::CurrencyMismatch {
            expected: order_currency,
            actual,
        });
    }
    let quantity = u32::try_from(row.quantity)
        .ok()
        .and_then(NonZeroU32::new)
        .ok_or(DomainError::InvariantViolated("quantity pozitif olmalı"))?;
    Ok(OrderLine {
        external_line_id: row.external_line_id,
        barcode: row.barcode,
        quantity,
        line_total: Money::new(row.line_total, order_currency)?,
        discount: Money::new(row.discount, order_currency)?,
    })
}
