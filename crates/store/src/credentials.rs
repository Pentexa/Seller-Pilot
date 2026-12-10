//! Pazaryeri kimlik bilgileri (tenant başına).
//!
//! Sırlar asla loglanmaz ve API yanıtlarında dönmez; `Debug` çıktısı maskelidir.
//! MVP'de veritabanında düz metin tutulur; üretimde KMS/Vault ile şifrelenmelidir.

use std::fmt;

use sellerpilot_domain::{DomainError, Marketplace, TenantId};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::map_sqlx_error;

/// Bir tenant'ın bir pazaryeri için kimlik bilgileri.
#[derive(Clone, PartialEq, Eq)]
pub struct MarketplaceCredentials {
    /// İzolasyon sınırı.
    pub tenant: TenantId,
    /// Pazaryeri.
    pub marketplace: Marketplace,
    /// Pazaryerindeki satıcı kimliği.
    pub seller_id: i64,
    /// API anahtarı (sır).
    pub api_key: String,
    /// API sırrı (sır).
    pub api_secret: String,
}

impl MarketplaceCredentials {
    /// Boş sırları ve geçersiz satıcı kimliğini reddeder.
    pub fn new(
        tenant: TenantId,
        marketplace: Marketplace,
        seller_id: i64,
        api_key: impl Into<String>,
        api_secret: impl Into<String>,
    ) -> Result<Self, DomainError> {
        let api_key = api_key.into();
        let api_secret = api_secret.into();
        if seller_id <= 0 {
            return Err(DomainError::InvariantViolated("seller_id pozitif olmalı"));
        }
        if api_key.is_empty() || api_secret.is_empty() {
            return Err(DomainError::InvariantViolated(
                "API anahtarı ve sırrı boş olamaz",
            ));
        }
        Ok(Self {
            tenant,
            marketplace,
            seller_id,
            api_key,
            api_secret,
        })
    }
}

impl fmt::Debug for MarketplaceCredentials {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MarketplaceCredentials")
            .field("tenant", &self.tenant)
            .field("marketplace", &self.marketplace)
            .field("seller_id", &self.seller_id)
            .field("api_key", &"***")
            .field("api_secret", &"***")
            .finish()
    }
}

/// Kimlik bilgisi meta verisi: sırlar içermez, listeleme için kullanılır.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CredentialsInfo {
    /// Pazaryeri.
    pub marketplace: Marketplace,
    /// Pazaryerindeki satıcı kimliği.
    pub seller_id: i64,
    /// Son güncelleme zamanı.
    pub updated_at: OffsetDateTime,
}

/// Kimlik bilgisi deposu.
#[derive(Clone, Debug)]
pub struct CredentialsRepo {
    pool: PgPool,
}

impl CredentialsRepo {
    /// Bağlantı havuzuyla oluşturur.
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Yazar veya günceller.
    pub async fn upsert(&self, credentials: &MarketplaceCredentials) -> Result<(), DomainError> {
        sqlx::query!(
            r#"
            INSERT INTO marketplace_credentials
                (id, tenant_id, marketplace, seller_id, api_key, api_secret)
            VALUES ($1, $2, $3, $4, $5, $6)
            ON CONFLICT (tenant_id, marketplace) DO UPDATE SET
                seller_id = EXCLUDED.seller_id,
                api_key = EXCLUDED.api_key,
                api_secret = EXCLUDED.api_secret,
                updated_at = now()
            "#,
            Uuid::new_v4(),
            credentials.tenant.as_uuid(),
            credentials.marketplace.code(),
            credentials.seller_id,
            credentials.api_key,
            credentials.api_secret,
        )
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(())
    }

    /// Tenant'ın pazaryeri bilgilerini getirir.
    pub async fn get(
        &self,
        tenant: &TenantId,
        marketplace: Marketplace,
    ) -> Result<Option<MarketplaceCredentials>, DomainError> {
        let row = sqlx::query!(
            r#"
            SELECT seller_id, api_key, api_secret
            FROM marketplace_credentials
            WHERE tenant_id = $1 AND marketplace = $2
            "#,
            tenant.as_uuid(),
            marketplace.code(),
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(map_sqlx_error)?;

        row.map(|row| {
            MarketplaceCredentials::new(
                *tenant,
                marketplace,
                row.seller_id,
                row.api_key,
                row.api_secret,
            )
        })
        .transpose()
    }

    /// Tenant'ın kimlik bilgisi meta verilerini listeler (sırlar dönmez).
    pub async fn list_info(&self, tenant: &TenantId) -> Result<Vec<CredentialsInfo>, DomainError> {
        let rows = sqlx::query!(
            r#"
            SELECT marketplace, seller_id, updated_at
            FROM marketplace_credentials
            WHERE tenant_id = $1
            ORDER BY marketplace
            "#,
            tenant.as_uuid(),
        )
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_error)?;

        rows.into_iter()
            .map(|row| {
                let marketplace = Marketplace::from_code(&row.marketplace)
                    .ok_or(DomainError::InvariantViolated("bilinmeyen pazaryeri kodu"))?;
                Ok(CredentialsInfo {
                    marketplace,
                    seller_id: row.seller_id,
                    updated_at: row.updated_at,
                })
            })
            .collect()
    }

    /// Silerse `true`, kayıt yoksa `false` döner.
    pub async fn delete(
        &self,
        tenant: &TenantId,
        marketplace: Marketplace,
    ) -> Result<bool, DomainError> {
        let result = sqlx::query!(
            "DELETE FROM marketplace_credentials WHERE tenant_id = $1 AND marketplace = $2",
            tenant.as_uuid(),
            marketplace.code(),
        )
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(result.rows_affected() > 0)
    }
}
