//! API anahtarları: tenant kimlik doğrulaması.
//!
//! Anahtar 256 bit rastgele değerdir ve yalnızca bir kez düz metin döner;
//! veritabanında SHA-256 özeti tutulur. Yüksek entropili rastgele değerler için
//! SHA-256 yeterlidir (parola gibi düşük entropili girdiler için değil – onlar
//! yavaş parola özetleri gerektirir).

use sellerpilot_domain::{DomainError, TenantId};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use uuid::Uuid;

use crate::map_sqlx_error;

/// Yeni oluşturulan anahtar: düz metin yalnızca bu yanıtta görünür.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CreatedApiKey {
    /// Kayıt kimliği.
    pub id: Uuid,
    /// Anahtarın ait olduğu tenant.
    pub tenant: TenantId,
    /// İnsan tarafından okunabilir etiket.
    pub label: String,
    /// Düz metin anahtar. Sonradan gösterilemez; kaybolursa yeni anahtar üretilir.
    pub plaintext: String,
}

/// API anahtarı deposu.
#[derive(Clone, Debug)]
pub struct ApiKeyRepo {
    pool: PgPool,
}

impl ApiKeyRepo {
    /// Bağlantı havuzuyla oluşturur.
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Yeni anahtar üretir ve yalnızca özetini saklar.
    pub async fn create(
        &self,
        tenant: &TenantId,
        label: &str,
    ) -> Result<CreatedApiKey, DomainError> {
        if label.trim().is_empty() {
            return Err(DomainError::InvariantViolated("etiket boş olamaz"));
        }
        // 2 × UUIDv4 = 244 rastgele bit, hex metin olarak.
        let plaintext = format!("sp_{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
        let hash = hash_key(&plaintext);
        let id = Uuid::new_v4();

        sqlx::query!(
            r#"
            INSERT INTO api_keys (id, tenant_id, key_hash, label)
            VALUES ($1, $2, $3, $4)
            "#,
            id,
            tenant.as_uuid(),
            hash,
            label,
        )
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;

        Ok(CreatedApiKey {
            id,
            tenant: *tenant,
            label: label.to_owned(),
            plaintext,
        })
    }

    /// Anahtarın tenant'ını döner; bilinmiyor veya iptal edilmişse `None`.
    pub async fn tenant_for_key(&self, plaintext: &str) -> Result<Option<TenantId>, DomainError> {
        let hash = hash_key(plaintext);
        let tenant = sqlx::query_scalar!(
            "SELECT tenant_id FROM api_keys WHERE key_hash = $1 AND revoked_at IS NULL",
            hash,
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(tenant.map(TenantId::from_uuid))
    }

    /// Anahtarı iptal eder (satır silinmez, denetim izi kalır).
    pub async fn revoke(&self, tenant: &TenantId, id: Uuid) -> Result<(), DomainError> {
        sqlx::query!(
            "UPDATE api_keys SET revoked_at = now() WHERE id = $1 AND tenant_id = $2",
            id,
            tenant.as_uuid(),
        )
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(())
    }
}

/// Anahtarın SHA-256 özeti (hex).
#[must_use]
pub fn hash_key(plaintext: &str) -> String {
    let digest = Sha256::digest(plaintext.as_bytes());
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}
