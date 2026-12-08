//! AI maliyet defteri ve tenant kotası.
//!
//! Para gibi maliyet de kayan nokta ile tutulmaz: tam sayı **mikro-USD**
//! (`1 USD = 1_000_000`). Böylece toplamlar kayıpsızdır.

use sellerpilot_domain::{DomainError, TenantId};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::map_sqlx_error;

/// Bir AI işinin maliyet kaydı.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AiUsageRecord {
    /// İzolasyon sınırı.
    pub tenant: TenantId,
    /// İş türü, örn. `listing_optimize`.
    pub job_kind: String,
    /// Kullanılan model, örn. `small-flash`.
    pub model: String,
    /// Girdi token sayısı.
    pub tokens_in: i64,
    /// Çıktı token sayısı.
    pub tokens_out: i64,
    /// Maliyet, tam sayı mikro-USD.
    pub cost_micros: i64,
}

impl AiUsageRecord {
    /// Negatif değerleri reddeder.
    pub fn new(
        tenant: TenantId,
        job_kind: impl Into<String>,
        model: impl Into<String>,
        tokens_in: i64,
        tokens_out: i64,
        cost_micros: i64,
    ) -> Result<Self, DomainError> {
        if tokens_in < 0 || tokens_out < 0 {
            return Err(DomainError::InvariantViolated(
                "token sayısı negatif olamaz",
            ));
        }
        if cost_micros < 0 {
            return Err(DomainError::InvariantViolated("maliyet negatif olamaz"));
        }
        Ok(Self {
            tenant,
            job_kind: job_kind.into(),
            model: model.into(),
            tokens_in,
            tokens_out,
            cost_micros,
        })
    }
}

/// Maliyet defteri ve kota deposu.
#[derive(Clone, Debug)]
pub struct AiUsageRepo {
    pool: PgPool,
}

impl AiUsageRepo {
    /// Bağlantı havuzuyla oluşturur.
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Kaydı yazar ve kimliğini döner.
    pub async fn record(&self, usage: &AiUsageRecord) -> Result<Uuid, DomainError> {
        sqlx::query_scalar!(
            r#"
            INSERT INTO ai_usage
                (id, tenant_id, job_kind, model, tokens_in, tokens_out, cost_micros)
            VALUES ($1, $2, $3, $4, $5, $6, $7)
            RETURNING id
            "#,
            Uuid::new_v4(),
            usage.tenant.as_uuid(),
            usage.job_kind,
            usage.model,
            usage.tokens_in,
            usage.tokens_out,
            usage.cost_micros,
        )
        .fetch_one(&self.pool)
        .await
        .map_err(map_sqlx_error)
    }

    /// `since` sonrası harcanan toplam (mikro-USD).
    pub async fn spent_micros(
        &self,
        tenant: &TenantId,
        since: OffsetDateTime,
    ) -> Result<i64, DomainError> {
        let spent = sqlx::query_scalar!(
            r#"
            SELECT COALESCE(SUM(cost_micros), 0)::BIGINT AS "spent!"
            FROM ai_usage
            WHERE tenant_id = $1 AND created_at >= $2
            "#,
            tenant.as_uuid(),
            since,
        )
        .fetch_one(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(spent)
    }

    /// Aylık limiti yazar (varsa günceller).
    pub async fn set_quota(
        &self,
        tenant: &TenantId,
        monthly_limit_micros: i64,
    ) -> Result<(), DomainError> {
        if monthly_limit_micros < 0 {
            return Err(DomainError::InvariantViolated("kota negatif olamaz"));
        }
        sqlx::query!(
            r#"
            INSERT INTO ai_quotas (tenant_id, monthly_limit_micros)
            VALUES ($1, $2)
            ON CONFLICT (tenant_id) DO UPDATE SET
                monthly_limit_micros = EXCLUDED.monthly_limit_micros
            "#,
            tenant.as_uuid(),
            monthly_limit_micros,
        )
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(())
    }

    /// Aylık limit; tanımlı değilse `None` (sınırsız).
    pub async fn quota(&self, tenant: &TenantId) -> Result<Option<i64>, DomainError> {
        sqlx::query_scalar!(
            "SELECT monthly_limit_micros FROM ai_quotas WHERE tenant_id = $1",
            tenant.as_uuid(),
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(map_sqlx_error)
    }

    /// Kalan bütçe: limit varsa `limit - harcanan`, yoksa `None`.
    pub async fn remaining_micros(
        &self,
        tenant: &TenantId,
        since: OffsetDateTime,
    ) -> Result<Option<i64>, DomainError> {
        let Some(limit) = self.quota(tenant).await? else {
            return Ok(None);
        };
        let spent = self.spent_micros(tenant, since).await?;
        Ok(Some(limit.saturating_sub(spent)))
    }
}
