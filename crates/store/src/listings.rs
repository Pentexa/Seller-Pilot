//! İlanların kalıcılığı.
//!
//! Tüm sorgular `&TenantId` alır ve `tenant_id` filtresi içerir (AGENTS.md madde 5).

use rust_decimal::Decimal;
use sellerpilot_domain::{Currency, DomainError, Listing, ListingId, Marketplace, Money, TenantId};
use sqlx::PgPool;
use uuid::Uuid;

use crate::map_sqlx_error;

/// İlan deposu.
#[derive(Clone, Debug)]
pub struct ListingRepo {
    pool: PgPool,
}

impl ListingRepo {
    /// Bağlantı havuzuyla oluşturur.
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// İlanı yazar; aynı `(tenant, marketplace, barcode)` varsa günceller.
    /// Kayıt zaten varsa iç kimlik DB'ninki olarak korunur.
    pub async fn upsert(&self, tenant: &TenantId, listing: &Listing) -> Result<(), DomainError> {
        self.upsert_many(tenant, std::slice::from_ref(listing))
            .await
            .map(|_| ())
    }

    /// Birden çok ilanı tek transaction'da yazar; yazılan kayıt sayısını döner.
    pub async fn upsert_many(
        &self,
        tenant: &TenantId,
        listings: &[Listing],
    ) -> Result<u64, DomainError> {
        let mut tx = self.pool.begin().await.map_err(map_sqlx_error)?;
        let mut written: u64 = 0;

        for listing in listings {
            if let Some(cost) = listing.cost
                && cost.currency() != listing.price.currency()
            {
                return Err(DomainError::CurrencyMismatch {
                    expected: listing.price.currency(),
                    actual: cost.currency(),
                });
            }
            let quantity = i32::try_from(listing.quantity)
                .map_err(|_| DomainError::InvariantViolated("quantity i32'ye sığmıyor"))?;
            sqlx::query!(
                r#"
                INSERT INTO listings
                    (id, tenant_id, marketplace, barcode, title, price, currency, quantity, cost)
                VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
                ON CONFLICT (tenant_id, marketplace, barcode) DO UPDATE SET
                    title = EXCLUDED.title,
                    price = EXCLUDED.price,
                    currency = EXCLUDED.currency,
                    quantity = EXCLUDED.quantity,
                    updated_at = now()
                "#,
                listing.id.as_uuid(),
                tenant.as_uuid(),
                listing.marketplace.code(),
                listing.barcode,
                listing.title,
                listing.price.amount(),
                listing.price.currency().code(),
                quantity,
                listing.cost.map(|cost| cost.amount()),
            )
            .execute(&mut *tx)
            .await
            .map_err(map_sqlx_error)?;
            written = written.saturating_add(1);
        }

        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(written)
    }

    /// İç kimlikten getirir.
    pub async fn find(
        &self,
        tenant: &TenantId,
        id: ListingId,
    ) -> Result<Option<Listing>, DomainError> {
        let row = sqlx::query_as!(
            ListingRow,
            r#"
            SELECT id, tenant_id, marketplace, barcode, title, price, currency, quantity, cost
            FROM listings
            WHERE tenant_id = $1 AND id = $2
            "#,
            tenant.as_uuid(),
            id.as_uuid(),
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(map_sqlx_error)?;

        row.map(row_to_listing).transpose()
    }

    /// Barkoddan getirir.
    pub async fn find_by_barcode(
        &self,
        tenant: &TenantId,
        marketplace: Marketplace,
        barcode: &str,
    ) -> Result<Option<Listing>, DomainError> {
        let row = sqlx::query_as!(
            ListingRow,
            r#"
            SELECT id, tenant_id, marketplace, barcode, title, price, currency, quantity, cost
            FROM listings
            WHERE tenant_id = $1 AND marketplace = $2 AND barcode = $3
            "#,
            tenant.as_uuid(),
            marketplace.code(),
            barcode,
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(map_sqlx_error)?;

        row.map(row_to_listing).transpose()
    }

    /// Tenant'ın ilanlarını listeler (en yeni güncelleme önce).
    pub async fn list(&self, tenant: &TenantId, limit: i64) -> Result<Vec<Listing>, DomainError> {
        let rows = sqlx::query_as!(
            ListingRow,
            r#"
            SELECT id, tenant_id, marketplace, barcode, title, price, currency, quantity, cost
            FROM listings
            WHERE tenant_id = $1
            ORDER BY updated_at DESC
            LIMIT $2
            "#,
            tenant.as_uuid(),
            limit,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_error)?;

        rows.into_iter().map(row_to_listing).collect()
    }

    /// İlanın maliyetini günceller.
    ///
    /// Maliyetin para birimi ilanınkiyle aynı olmalıdır; ilan yoksa `NotFound`.
    pub async fn set_cost(
        &self,
        tenant: &TenantId,
        id: ListingId,
        cost: Option<Money>,
    ) -> Result<Listing, DomainError> {
        let mut tx = self.pool.begin().await.map_err(map_sqlx_error)?;

        let currency = sqlx::query_scalar!(
            "SELECT currency FROM listings WHERE tenant_id = $1 AND id = $2",
            tenant.as_uuid(),
            id.as_uuid(),
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(map_sqlx_error)?
        .ok_or(DomainError::NotFound("ilan"))?;

        if let Some(cost) = cost
            && cost.currency().code() != currency
        {
            let expected = Currency::from_code(&currency)
                .ok_or(DomainError::InvariantViolated("bilinmeyen para birimi"))?;
            return Err(DomainError::CurrencyMismatch {
                expected,
                actual: cost.currency(),
            });
        }

        let row = sqlx::query_as!(
            ListingRow,
            r#"
            UPDATE listings
            SET cost = $3, updated_at = now()
            WHERE tenant_id = $1 AND id = $2
            RETURNING id, tenant_id, marketplace, barcode, title, price, currency, quantity, cost
            "#,
            tenant.as_uuid(),
            id.as_uuid(),
            cost.map(|money| money.amount()),
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;

        tx.commit().await.map_err(map_sqlx_error)?;
        row_to_listing(row)
    }
}

struct ListingRow {
    id: Uuid,
    tenant_id: Uuid,
    marketplace: String,
    barcode: String,
    title: String,
    price: Decimal,
    currency: String,
    quantity: i32,
    cost: Option<Decimal>,
}

fn row_to_listing(row: ListingRow) -> Result<Listing, DomainError> {
    let marketplace = Marketplace::from_code(&row.marketplace)
        .ok_or(DomainError::InvariantViolated("bilinmeyen pazaryeri kodu"))?;
    let currency = Currency::from_code(&row.currency)
        .ok_or(DomainError::InvariantViolated("bilinmeyen para birimi"))?;
    let quantity = u32::try_from(row.quantity)
        .map_err(|_| DomainError::InvariantViolated("quantity negatif olamaz"))?;
    Ok(Listing {
        id: ListingId::from_uuid(row.id),
        tenant: TenantId::from_uuid(row.tenant_id),
        marketplace,
        barcode: row.barcode,
        title: row.title,
        price: Money::new(row.price, currency)?,
        quantity,
        cost: row
            .cost
            .map(|amount| Money::new(amount, currency))
            .transpose()?,
    })
}
