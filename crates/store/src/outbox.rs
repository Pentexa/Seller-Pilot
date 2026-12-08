//! Outbox: pazaryerine gidecek yazmaların kalıcı kuyruğu.
//!
//! Yerel durum güncellemesi ile dış dünyaya yazma tek transaction değildir;
//! niyet önce outbox'a yazılır, gönderim ayrı adımda yapılır (transactional outbox).

use sellerpilot_domain::{DomainError, TenantId};
use sqlx::PgPool;
use uuid::Uuid;

use crate::map_sqlx_error;

/// Sahiplenilmiş bir outbox kaydı.
#[derive(Clone, Debug, PartialEq)]
pub struct OutboxItem {
    /// Kayıt kimliği.
    pub id: Uuid,
    /// İzolasyon sınırı.
    pub tenant: TenantId,
    /// Eylem türü, örn. `price_update`.
    pub kind: String,
    /// Eylemin verisi.
    pub payload: serde_json::Value,
    /// Kaç kez sahiplenildiği (at-least-once göstergesi).
    pub attempts: i32,
}

/// Outbox deposu.
#[derive(Clone, Debug)]
pub struct OutboxRepo {
    pool: PgPool,
}

impl OutboxRepo {
    /// Bağlantı havuzuyla oluşturur.
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Yeni kayıt ekler ve kimliğini döner.
    pub async fn enqueue(
        &self,
        tenant: &TenantId,
        kind: &str,
        aggregate_id: Uuid,
        payload: &serde_json::Value,
    ) -> Result<Uuid, DomainError> {
        sqlx::query_scalar!(
            r#"
            INSERT INTO outbox (id, tenant_id, aggregate_id, kind, payload)
            VALUES ($1, $2, $3, $4, $5)
            RETURNING id
            "#,
            Uuid::new_v4(),
            tenant.as_uuid(),
            aggregate_id,
            kind,
            payload,
        )
        .fetch_one(&self.pool)
        .await
        .map_err(map_sqlx_error)
    }

    /// Gönderilmemiş kayıtlardan en fazla `limit` tanesini sahiplenir (at-least-once).
    ///
    /// `attempts` artırılır; gönderim başarılıysa [`Self::mark_dispatched`],
    /// değilse [`Self::mark_failed`] çağrılmalıdır. Süreç çökerse kayıt yeniden
    /// sahiplenilebilir – bu yüzden tüketici idempotent olmalıdır.
    /// `attempts` değeri `max_attempts`a ulaşan kayıtlar bir daha sahiplenilmez;
    /// kalıcı hatalar sonsuz denenmez.
    pub async fn claim_pending(
        &self,
        tenant: &TenantId,
        limit: i64,
        max_attempts: i32,
    ) -> Result<Vec<OutboxItem>, DomainError> {
        let rows = sqlx::query!(
            r#"
            UPDATE outbox
            SET attempts = attempts + 1
            WHERE id IN (
                SELECT id
                FROM outbox
                WHERE tenant_id = $1 AND dispatched_at IS NULL AND attempts < $3
                ORDER BY created_at
                LIMIT $2
                FOR UPDATE SKIP LOCKED
            )
            RETURNING id, tenant_id, kind, payload, attempts
            "#,
            tenant.as_uuid(),
            limit,
            max_attempts,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_error)?;

        Ok(rows
            .into_iter()
            .map(|row| OutboxItem {
                id: row.id,
                tenant: TenantId::from_uuid(row.tenant_id),
                kind: row.kind,
                payload: row.payload,
                attempts: row.attempts,
            })
            .collect())
    }

    /// Gönderimi başarıyla tamamlanan kaydı kapatır.
    pub async fn mark_dispatched(&self, tenant: &TenantId, id: Uuid) -> Result<(), DomainError> {
        sqlx::query!(
            "UPDATE outbox SET dispatched_at = now() WHERE id = $1 AND tenant_id = $2",
            id,
            tenant.as_uuid(),
        )
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(())
    }

    /// Gönderimi başarısız kaydın son hatasını yazar (kayıt beklemede kalır).
    pub async fn mark_failed(
        &self,
        tenant: &TenantId,
        id: Uuid,
        error: &str,
    ) -> Result<(), DomainError> {
        sqlx::query!(
            "UPDATE outbox SET last_error = $3 WHERE id = $1 AND tenant_id = $2",
            id,
            tenant.as_uuid(),
            error,
        )
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(())
    }
}
