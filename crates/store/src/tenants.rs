//! Tenant kayıt defteri: mağazaların kimlik ve ad kaydı.

use sellerpilot_domain::{DomainError, TenantId};
use sqlx::PgPool;

use crate::map_sqlx_error;

/// Bir mağaza (tenant).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tenant {
    /// Kimlik.
    pub id: TenantId,
    /// Görünen ad (benzersiz).
    pub name: String,
}

/// Tenant deposu.
#[derive(Clone, Debug)]
pub struct TenantRepo {
    pool: PgPool,
}

impl TenantRepo {
    /// Bağlantı havuzuyla oluşturur.
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Ada göre bulur; yoksa oluşturur (onboarding).
    ///
    /// Tek atomik sorgu ile yarış koşulu yoktur: çakışmada no-op UPDATE
    /// sayesinde `RETURNING` mevcut kaydı döner.
    pub async fn get_or_create(&self, name: &str) -> Result<Tenant, DomainError> {
        if name.trim().is_empty() {
            return Err(DomainError::InvariantViolated("tenant adı boş olamaz"));
        }
        let row = sqlx::query!(
            r#"
            INSERT INTO tenants (id, name)
            VALUES ($1, $2)
            ON CONFLICT (name) DO UPDATE SET name = EXCLUDED.name
            RETURNING id, name
            "#,
            TenantId::generate().as_uuid(),
            name,
        )
        .fetch_one(&self.pool)
        .await
        .map_err(map_sqlx_error)?;

        Ok(Tenant {
            id: TenantId::from_uuid(row.id),
            name: row.name,
        })
    }

    /// Ada göre arar.
    pub async fn find_by_name(&self, name: &str) -> Result<Option<Tenant>, DomainError> {
        let row = sqlx::query!("SELECT id, name FROM tenants WHERE name = $1", name,)
            .fetch_optional(&self.pool)
            .await
            .map_err(map_sqlx_error)?;

        Ok(row.map(|row| Tenant {
            id: TenantId::from_uuid(row.id),
            name: row.name,
        }))
    }

    /// Etkin tenant'ları listeler.
    pub async fn list_active(&self, limit: i64) -> Result<Vec<Tenant>, DomainError> {
        let rows = sqlx::query!(
            r#"
            SELECT id, name
            FROM tenants
            WHERE deactivated_at IS NULL
            ORDER BY created_at
            LIMIT $1
            "#,
            limit,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_error)?;

        Ok(rows
            .into_iter()
            .map(|row| Tenant {
                id: TenantId::from_uuid(row.id),
                name: row.name,
            })
            .collect())
    }

    /// Tenant'ı devre dışı bırakır (satır silinmez).
    pub async fn deactivate(&self, tenant: &TenantId) -> Result<(), DomainError> {
        sqlx::query!(
            "UPDATE tenants SET deactivated_at = now() WHERE id = $1",
            tenant.as_uuid(),
        )
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(())
    }
}
