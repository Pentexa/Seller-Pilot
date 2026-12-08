//! Ölü mektupların kalıcılığı.
//!
//! Yürütücünün DLQ'su bellekte akar; bu depo kayıtları kalıcı hâle getirir.

use sellerpilot_domain::{DomainError, ProposalId, TenantId};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::map_sqlx_error;

/// Kalıcı ölü mektup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeadLetterRecord {
    /// Kayıt kimliği.
    pub id: Uuid,
    /// İzolasyon sınırı.
    pub tenant: TenantId,
    /// Yürütülemeyen öneri.
    pub proposal: ProposalId,
    /// Yapılan deneme sayısı.
    pub attempts: i32,
    /// Son hata mesajı.
    pub last_error: String,
    /// Kayıt zamanı.
    pub created_at: OffsetDateTime,
}

/// Ölü mektup deposu.
#[derive(Clone, Debug)]
pub struct DeadLetterRepo {
    pool: PgPool,
}

impl DeadLetterRepo {
    /// Bağlantı havuzuyla oluşturur.
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Ölü mektubu kaydeder ve kimliğini döner.
    pub async fn record(
        &self,
        tenant: &TenantId,
        proposal: ProposalId,
        attempts: u32,
        last_error: &str,
    ) -> Result<Uuid, DomainError> {
        let attempts = i32::try_from(attempts)
            .map_err(|_| DomainError::InvariantViolated("attempts i32'ye sığmıyor"))?;
        if attempts <= 0 {
            return Err(DomainError::InvariantViolated("attempts pozitif olmalı"));
        }
        let id = Uuid::new_v4();
        sqlx::query!(
            r#"
            INSERT INTO dead_letters (id, tenant_id, proposal_id, attempts, last_error)
            VALUES ($1, $2, $3, $4, $5)
            "#,
            id,
            tenant.as_uuid(),
            proposal.as_uuid(),
            attempts,
            last_error,
        )
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(id)
    }

    /// Tenant'ın ölü mektuplarını en yeniden eskiye listeler.
    pub async fn list(
        &self,
        tenant: &TenantId,
        limit: i64,
    ) -> Result<Vec<DeadLetterRecord>, DomainError> {
        let rows = sqlx::query!(
            r#"
            SELECT id, tenant_id, proposal_id, attempts, last_error, created_at
            FROM dead_letters
            WHERE tenant_id = $1
            ORDER BY created_at DESC
            LIMIT $2
            "#,
            tenant.as_uuid(),
            limit,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_error)?;

        Ok(rows
            .into_iter()
            .map(|row| DeadLetterRecord {
                id: row.id,
                tenant: TenantId::from_uuid(row.tenant_id),
                proposal: ProposalId::from_uuid(row.proposal_id),
                attempts: row.attempts,
                last_error: row.last_error,
                created_at: row.created_at,
            })
            .collect())
    }
}
