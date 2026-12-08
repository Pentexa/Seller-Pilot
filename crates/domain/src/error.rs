//! Tek hata çıkış noktası: `DomainError`.
//!
//! Dış servis hataları (HTTP, SQL) sınırda bu tipe eşlenir; ham hata API'ye sızmaz.

use thiserror::Error;

use crate::Currency;

/// Domain katmanının tek hata tipi.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum DomainError {
    #[error("eksik alan: {0}")]
    MissingField(&'static str),

    #[error("koleksiyon boş")]
    EmptyCollection,

    #[error("değişmez ihlali: {0}")]
    InvariantViolated(&'static str),

    #[error("geçersiz tutar: {0}")]
    InvalidAmount(String),

    #[error("negatif tutar kabul edilemez: {0}")]
    NegativeAmount(String),

    #[error("para birimi uyuşmazlığı: beklenen {expected:?}, gelen {actual:?}")]
    CurrencyMismatch {
        expected: Currency,
        actual: Currency,
    },

    #[error("sayısal taşma")]
    ArithmeticOverflow,

    #[error("sıfıra bölme")]
    DivisionByZero,

    #[error("geçersiz zaman damgası: {0}")]
    InvalidTimestamp(i64),

    #[error("kilit zehirlendi")]
    LockPoisoned,

    #[error("geçici pazaryeri hatası: {0}")]
    MarketplaceTransient(String),

    #[error("kalıcı pazaryeri hatası: {0}")]
    MarketplacePermanent(String),

    #[error("geçici AI sağlayıcı hatası: {0}")]
    AiTransient(String),

    #[error("kalıcı AI sağlayıcı hatası: {0}")]
    AiPermanent(String),

    #[error("veritabanı hatası")]
    Database,

    #[error("yapılandırma hatası: {0}")]
    Config(&'static str),

    #[error("yetkisiz erişim")]
    Unauthorized,

    #[error("{0} bulunamadı")]
    NotFound(&'static str),

    #[error("çakışma: {0}")]
    Conflict(&'static str),
}
