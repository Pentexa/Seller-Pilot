//! Trendyol HTTP istemcisi: kimlik doğrulama, istek gövdesi, hata eşleme.
//!
//! - Sert timeout zorunlu (`AGENTS.md` madde 7).
//! - HTTP 408/429/5xx → geçici; diğer 4xx → kalıcı hata.
//! - Para alanları `f64`'e düşmeden JSON sayısına çevrilir.

use std::fmt;
use std::str::FromStr;
use std::time::Duration;

use rust_decimal::Decimal;
use sellerpilot_domain::{DomainError, Money};
use time::OffsetDateTime;

use crate::RawPayload;

/// Trendyol bağlantı ayarları. Sırlar `Debug` çıktısında maskelenir.
#[derive(Clone)]
pub struct TrendyolConfig {
    base_url: String,
    api_key: String,
    api_secret: String,
    seller_id: u64,
    timeout: Duration,
}

impl TrendyolConfig {
    /// Ayarları doğrular.
    pub fn new(
        base_url: impl Into<String>,
        api_key: impl Into<String>,
        api_secret: impl Into<String>,
        seller_id: u64,
        timeout: Duration,
    ) -> Result<Self, DomainError> {
        let base_url = base_url.into();
        let api_key = api_key.into();
        let api_secret = api_secret.into();
        if base_url.trim().is_empty() {
            return Err(DomainError::InvariantViolated("base_url boş olamaz"));
        }
        if api_key.is_empty() || api_secret.is_empty() {
            return Err(DomainError::InvariantViolated(
                "API anahtarı ve sırrı boş olamaz",
            ));
        }
        if seller_id == 0 {
            return Err(DomainError::InvariantViolated("seller_id sıfır olamaz"));
        }
        if timeout.is_zero() {
            return Err(DomainError::InvariantViolated("timeout pozitif olmalı"));
        }
        Ok(Self {
            base_url,
            api_key,
            api_secret,
            seller_id,
            timeout,
        })
    }

    /// Pazaryeri taban adresi.
    #[must_use]
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// Satıcı kimliği.
    #[must_use]
    pub fn seller_id(&self) -> u64 {
        self.seller_id
    }
}

impl fmt::Debug for TrendyolConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TrendyolConfig")
            .field("base_url", &self.base_url)
            .field("api_key", &"***")
            .field("api_secret", &"***")
            .field("seller_id", &self.seller_id)
            .field("timeout", &self.timeout)
            .finish()
    }
}

/// Trendyol stok/fiyat API'sine yazan istemci.
#[derive(Clone, Debug)]
pub struct TrendyolHttpClient {
    http: reqwest::Client,
    config: TrendyolConfig,
}

impl TrendyolHttpClient {
    /// Sert timeout'lu bir HTTP istemcisi kurar.
    pub fn new(config: TrendyolConfig) -> Result<Self, DomainError> {
        let http = reqwest::Client::builder()
            .timeout(config.timeout)
            .user_agent(concat!("sellerpilot/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|_| DomainError::Config("HTTP istemcisi kurulamadı"))?;
        Ok(Self { http, config })
    }

    /// Tek ürün için fiyat ve stok güncellemesi gönderir.
    pub async fn update_price_and_stock(
        &self,
        barcode: &str,
        quantity: u32,
        sale_price: Money,
        list_price: Money,
    ) -> Result<(), DomainError> {
        if sale_price.currency() != list_price.currency() {
            return Err(DomainError::CurrencyMismatch {
                expected: sale_price.currency(),
                actual: list_price.currency(),
            });
        }

        let url = format!(
            "{}/integration/inventory/sellers/{}/products/price-and-inventory",
            self.config.base_url.trim_end_matches('/'),
            self.config.seller_id
        );
        let body = serde_json::json!({
            "items": [{
                "barcode": barcode,
                "quantity": quantity,
                "salePrice": decimal_to_json(sale_price.amount()),
                "listPrice": decimal_to_json(list_price.amount()),
            }]
        });

        self.send(
            self.http
                .post(&url)
                .basic_auth(&self.config.api_key, Some(&self.config.api_secret))
                .json(&body),
        )
        .await
        .map(|_body| ())
    }

    /// Ürün sayfasını pazaryerinden çeker.
    ///
    /// Ham yanıt döner: çağıran onu değişmez arşive yazmalı ve normalize etmelidir.
    pub async fn fetch_products(&self, page: u32, size: u32) -> Result<RawPayload, DomainError> {
        let endpoint = format!(
            "/integration/product/sellers/{}/products?page={page}&size={size}",
            self.config.seller_id
        );
        let url = format!("{}{endpoint}", self.config.base_url.trim_end_matches('/'));

        let body = self
            .send(
                self.http
                    .get(&url)
                    .basic_auth(&self.config.api_key, Some(&self.config.api_secret)),
            )
            .await?;

        Ok(RawPayload::new(endpoint, OffsetDateTime::now_utc(), body))
    }

    /// Sipariş sayfasını pazaryerinden çeker.
    ///
    /// Ham yanıt döner: çağıran onu değişmez arşive yazmalı ve normalize etmelidir.
    pub async fn fetch_orders(&self, page: u32, size: u32) -> Result<RawPayload, DomainError> {
        let endpoint = format!(
            "/integration/order/sellers/{}/orders?page={page}&size={size}",
            self.config.seller_id
        );
        let url = format!("{}{endpoint}", self.config.base_url.trim_end_matches('/'));

        let body = self
            .send(
                self.http
                    .get(&url)
                    .basic_auth(&self.config.api_key, Some(&self.config.api_secret)),
            )
            .await?;

        Ok(RawPayload::new(endpoint, OffsetDateTime::now_utc(), body))
    }

    /// İsteği gönderir; başarılıysa gövdeyi, değilse sınıflandırılmış hatayı döner.
    async fn send(&self, request: reqwest::RequestBuilder) -> Result<Vec<u8>, DomainError> {
        let response = request.send().await.map_err(|error| {
            // Ağ/timeout sorunları geçicidir.
            DomainError::MarketplaceTransient(format!("Trendyol bağlantı hatası: {error}"))
        })?;

        let status = response.status();
        let body = response.bytes().await.map_err(|error| {
            DomainError::MarketplaceTransient(format!("Trendyol gövdesi okunamadı: {error}"))
        })?;

        if status.is_success() {
            return Ok(body.to_vec());
        }
        Err(classify_status(
            status.as_u16(),
            &String::from_utf8_lossy(&body),
        ))
    }
}

/// HTTP durumunu geçici/kalıcı hataya eşler.
fn classify_status(status: u16, body: &str) -> DomainError {
    let message = format!("Trendyol {status}: {}", truncate(body, 200));
    match status {
        408 | 429 | 500..=599 => DomainError::MarketplaceTransient(message),
        _ => DomainError::MarketplacePermanent(message),
    }
}

/// `Decimal`'ı kayıpsız JSON sayısına çevirir (asla `f64` üzerinden gitmeden).
fn decimal_to_json(value: Decimal) -> serde_json::Value {
    match serde_json::Number::from_str(&value.to_string()) {
        Ok(number) => serde_json::Value::Number(number),
        // Decimal Display her zaman geçerli bir JSON sayısıdır; buraya düşmek
        // veri bozulması demektir – string gönder, kararı sunucu versin.
        Err(_) => serde_json::Value::String(value.to_string()),
    }
}

/// Yanıt gövdesini karakter sınırından keser (log/PII güvenliği).
fn truncate(text: &str, max_chars: usize) -> String {
    let mut truncated: String = text.chars().take(max_chars).collect();
    if text.chars().count() > max_chars {
        truncated.push('…');
    }
    truncated
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn debug_masks_secrets() {
        let config = TrendyolConfig::new(
            "http://localhost",
            "super-key",
            "super-secret",
            1,
            Duration::from_secs(1),
        )
        .unwrap();

        let debug = format!("{config:?}");
        assert!(!debug.contains("super-key"));
        assert!(!debug.contains("super-secret"));
    }

    #[test]
    fn config_validation() {
        assert!(TrendyolConfig::new("", "k", "s", 1, Duration::from_secs(1)).is_err());
        assert!(
            TrendyolConfig::new("http://localhost", "", "s", 1, Duration::from_secs(1)).is_err()
        );
        assert!(TrendyolConfig::new("http://localhost", "k", "s", 1, Duration::ZERO).is_err());
    }
}
