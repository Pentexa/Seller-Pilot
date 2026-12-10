//! Önerilerin kalıcılığı ve onay akışı.
//!
//! Onay, aynı transaction içinde outbox'a yürütme niyeti yazar
//! (transactional outbox): ya ikisi de olur ya hiçbiri.

use rust_decimal::Decimal;
use sellerpilot_domain::{
    Currency, DomainError, ListingId, Money, ProposalId, ProposalStatus, TenantId, UserId,
};
use sqlx::PgPool;
use uuid::Uuid;

use crate::map_sqlx_error;

/// Kalıcı bir fiyat önerisi.
#[derive(Clone, Debug, PartialEq)]
pub struct PriceProposal {
    /// Öneri kimliği.
    pub id: ProposalId,
    /// İzolasyon sınırı.
    pub tenant: TenantId,
    /// Hangi ilan.
    pub listing: ListingId,
    /// Önerilen fiyat.
    pub price: Money,
    /// Yaşam döngüsü durumu.
    pub status: ProposalStatus,
}

/// Öneri deposu.
#[derive(Clone, Debug)]
pub struct ProposalRepo {
    pool: PgPool,
}

impl ProposalRepo {
    /// Bağlantı havuzuyla oluşturur.
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Taslak fiyat önerisi oluşturur.
    pub async fn create_draft(
        &self,
        tenant: &TenantId,
        listing: ListingId,
        price: Money,
    ) -> Result<PriceProposal, DomainError> {
        let row = sqlx::query_as!(
            ProposalRow,
            r#"
            INSERT INTO proposals (id, tenant_id, listing_id, proposed_price, currency, status)
            VALUES ($1, $2, $3, $4, $5, 'draft')
            RETURNING id, tenant_id, listing_id, proposed_price, currency, status
            "#,
            ProposalId::generate().as_uuid(),
            tenant.as_uuid(),
            listing.as_uuid(),
            price.amount(),
            price.currency().code(),
        )
        .fetch_one(&self.pool)
        .await
        .map_err(map_sqlx_error)?;

        row_to_proposal(row)
    }

    /// Kimlikten getirir.
    pub async fn find(
        &self,
        tenant: &TenantId,
        id: ProposalId,
    ) -> Result<Option<PriceProposal>, DomainError> {
        let row = sqlx::query_as!(
            ProposalRow,
            r#"
            SELECT id, tenant_id, listing_id, proposed_price, currency, status
            FROM proposals
            WHERE tenant_id = $1 AND id = $2
            "#,
            tenant.as_uuid(),
            id.as_uuid(),
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(map_sqlx_error)?;

        row.map(row_to_proposal).transpose()
    }

    /// Öneriyi onaylar ve aynı transaction'da outbox'a fiyat güncelleme niyeti yazar.
    ///
    /// - Öneri yoksa (veya başka tenant'a aitse): [`DomainError::NotFound`]
    /// - Öneri zaten karara bağlanmışsa: [`DomainError::Conflict`]
    pub async fn approve(
        &self,
        tenant: &TenantId,
        id: ProposalId,
        approved_by: UserId,
    ) -> Result<PriceProposal, DomainError> {
        let mut tx = self.pool.begin().await.map_err(map_sqlx_error)?;

        let row = sqlx::query_as!(
            ProposalRow,
            r#"
            UPDATE proposals
            SET status = 'approved', decided_at = now(), decided_by = $3
            WHERE id = $1 AND tenant_id = $2 AND status = 'draft'
            RETURNING id, tenant_id, listing_id, proposed_price, currency, status
            "#,
            id.as_uuid(),
            tenant.as_uuid(),
            approved_by.as_uuid(),
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;

        let Some(row) = row else {
            return Err(decided_error(&mut tx, tenant, id).await);
        };

        let payload = serde_json::json!({
            "proposal_id": row.id,
            "listing_id": row.listing_id,
            "amount": row.proposed_price.normalize().to_string(),
            "currency": row.currency,
            "approved_by": approved_by.as_uuid(),
        });

        sqlx::query!(
            r#"
            INSERT INTO outbox (id, tenant_id, aggregate_id, kind, payload)
            VALUES ($1, $2, $3, 'price_update', $4)
            "#,
            Uuid::new_v4(),
            tenant.as_uuid(),
            row.id,
            payload,
        )
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;

        tx.commit().await.map_err(map_sqlx_error)?;
        row_to_proposal(row)
    }

    /// Öneriyi reddeder; outbox'a hiçbir şey yazmaz.
    ///
    /// - Öneri yoksa: [`DomainError::NotFound`]
    /// - Zaten karara bağlanmışsa: [`DomainError::Conflict`]
    pub async fn reject(
        &self,
        tenant: &TenantId,
        id: ProposalId,
        rejected_by: UserId,
    ) -> Result<PriceProposal, DomainError> {
        let mut tx = self.pool.begin().await.map_err(map_sqlx_error)?;

        let row = sqlx::query_as!(
            ProposalRow,
            r#"
            UPDATE proposals
            SET status = 'rejected', decided_at = now(), decided_by = $3
            WHERE id = $1 AND tenant_id = $2 AND status = 'draft'
            RETURNING id, tenant_id, listing_id, proposed_price, currency, status
            "#,
            id.as_uuid(),
            tenant.as_uuid(),
            rejected_by.as_uuid(),
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;

        let Some(row) = row else {
            return Err(decided_error(&mut tx, tenant, id).await);
        };

        tx.commit().await.map_err(map_sqlx_error)?;
        row_to_proposal(row)
    }

    /// Duruma göre tenant'ın önerilerini listeler (en yeni önce).
    pub async fn list_by_status(
        &self,
        tenant: &TenantId,
        status: ProposalStatus,
        limit: i64,
    ) -> Result<Vec<PriceProposal>, DomainError> {
        let rows = sqlx::query_as!(
            ProposalRow,
            r#"
            SELECT id, tenant_id, listing_id, proposed_price, currency, status
            FROM proposals
            WHERE tenant_id = $1 AND status = $2
            ORDER BY created_at DESC
            LIMIT $3
            "#,
            tenant.as_uuid(),
            status.code(),
            limit,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_error)?;

        rows.into_iter().map(row_to_proposal).collect()
    }
}

struct ProposalRow {
    id: Uuid,
    tenant_id: Uuid,
    listing_id: Uuid,
    proposed_price: Decimal,
    currency: String,
    status: String,
}

fn row_to_proposal(row: ProposalRow) -> Result<PriceProposal, DomainError> {
    let currency = Currency::from_code(&row.currency)
        .ok_or(DomainError::InvariantViolated("bilinmeyen para birimi"))?;
    let status = ProposalStatus::from_code(&row.status)
        .ok_or(DomainError::InvariantViolated("bilinmeyen öneri durumu"))?;
    Ok(PriceProposal {
        id: ProposalId::from_uuid(row.id),
        tenant: TenantId::from_uuid(row.tenant_id),
        listing: ListingId::from_uuid(row.listing_id),
        price: Money::new(row.proposed_price, currency)?,
        status,
    })
}

/// Öneri neden karara bağlanamadı: yok mu, zaten karar verilmiş mi?
async fn decided_error(
    connection: &mut sqlx::PgConnection,
    tenant: &TenantId,
    id: ProposalId,
) -> DomainError {
    match sqlx::query_scalar!(
        r#"SELECT EXISTS(SELECT 1 FROM proposals WHERE id = $1 AND tenant_id = $2) AS "exists!""#,
        id.as_uuid(),
        tenant.as_uuid(),
    )
    .fetch_one(connection)
    .await
    {
        Ok(true) => DomainError::Conflict("öneri zaten karara bağlanmış"),
        Ok(false) => DomainError::NotFound("öneri"),
        Err(error) => map_sqlx_error(error),
    }
}
