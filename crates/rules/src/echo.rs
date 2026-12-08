//! Yankı bastırma: kendi yazdığımız değerlerin pazaryerinden geri gelişini
//! gerçek dış değişikliklerden ayırır.
//!
//! Akış (bkz. `docs/ARCHITECTURE.md` §6):
//! 1. Fiyat pazaryerine yazılmadan önce [`EchoSuppressor::register`] ile kaydedilir.
//! 2. Polling/webhook aynı değeri getirirse [`Observation::Echo`] döner: olay yutulur.
//! 3. Farklı bir değer gelirse [`Observation::ExternalChange`] döner: gerçek olaydır.
//! 4. TTL dolarsa kayıt düşer ([`Observation::NoPending`]) ve uzlaştırıcı devreye girer.
//!
//! Saat dışarıdan verilir; bu modül deterministiktir ve test edilebilir.

use dashmap::DashMap;
use rust_decimal::Decimal;
use sellerpilot_domain::{DomainError, ListingId};
use time::{Duration, OffsetDateTime};

/// Bekleyen bir geri yazma kaydı.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PendingWrite {
    written: Decimal,
    written_at: OffsetDateTime,
    expires_at: OffsetDateTime,
}

impl PendingWrite {
    /// Pazaryerine yazılan değer.
    #[must_use]
    pub fn written(&self) -> Decimal {
        self.written
    }

    /// Yazmanın kaydedildiği an.
    #[must_use]
    pub fn written_at(&self) -> OffsetDateTime {
        self.written_at
    }

    /// Bu andan itibaren kayıt geçersizdir.
    #[must_use]
    pub fn expires_at(&self) -> OffsetDateTime {
        self.expires_at
    }
}

/// Gelen gözlemin sınıflandırması.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Observation {
    /// Bekleyen yazmanın yankısı: olay yutulmalı.
    Echo,
    /// Bekleyen yazma varken farklı değer görüldü: gerçek dış değişiklik.
    ExternalChange,
    /// Bekleyen yazma yok veya süresi dolmuş: olay normal işlenmeli.
    NoPending,
}

/// Eşzamanlı erişime uygun yankı bastırıcı.
#[derive(Debug)]
pub struct EchoSuppressor {
    pending: DashMap<ListingId, PendingWrite>,
    tolerance: Decimal,
    ttl: Duration,
}

impl EchoSuppressor {
    /// `tolerance` (>= 0) yuvarlama farkını, `ttl` (> 0) kaydın ömrünü belirler.
    pub fn new(tolerance: Decimal, ttl: Duration) -> Result<Self, DomainError> {
        if tolerance.is_sign_negative() {
            return Err(DomainError::InvariantViolated("tolerance negatif olamaz"));
        }
        if ttl <= Duration::ZERO {
            return Err(DomainError::InvariantViolated("ttl pozitif olmalı"));
        }
        Ok(Self {
            pending: DashMap::new(),
            tolerance,
            ttl,
        })
    }

    /// Bir yazmayı kaydeder; aynı ilan için önceki kayıt güncellenir.
    pub fn register(&self, listing: ListingId, written: Decimal, now: OffsetDateTime) {
        self.pending.insert(
            listing,
            PendingWrite {
                written,
                written_at: now,
                expires_at: now + self.ttl,
            },
        );
    }

    /// Gelen gözlemi sınıflandırır.
    #[must_use]
    pub fn observe(
        &self,
        listing: ListingId,
        observed: Decimal,
        now: OffsetDateTime,
    ) -> Observation {
        let Some(pending) = self.pending.get(&listing).map(|entry| *entry) else {
            return Observation::NoPending;
        };
        if now >= pending.expires_at {
            self.pending.remove(&listing);
            return Observation::NoPending;
        }
        let within_tolerance = observed
            .checked_sub(pending.written)
            .map(|diff| diff.abs() <= self.tolerance)
            .unwrap_or(false);
        if within_tolerance {
            self.pending.remove(&listing);
            Observation::Echo
        } else {
            Observation::ExternalChange
        }
    }

    /// Süresi dolmuş kayıtları temizler; uzlaştırıcı periyodik çağırır.
    pub fn clear_expired(&self, now: OffsetDateTime) {
        self.pending.retain(|_, pending| now < pending.expires_at);
    }

    /// Bekleyen kayıt sayısı (gözlemlenebilirlik için).
    #[must_use]
    pub fn pending_count(&self) -> usize {
        self.pending.len()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use proptest::prelude::*;
    use time::Duration;

    use super::*;

    fn suppressor() -> EchoSuppressor {
        EchoSuppressor::new(Decimal::new(1, 2), Duration::seconds(60)).unwrap()
    }

    fn at(seconds: i64) -> OffsetDateTime {
        OffsetDateTime::UNIX_EPOCH + Duration::seconds(seconds)
    }

    fn dec(value: i64) -> Decimal {
        Decimal::new(value, 2)
    }

    #[test]
    fn matching_observation_is_swallowed_once() {
        let suppressor = suppressor();
        let listing = ListingId::generate();
        suppressor.register(listing, dec(10_000), at(0));

        assert_eq!(
            suppressor.observe(listing, dec(10_000), at(1)),
            Observation::Echo
        );
        // Kayıt tüketildi:
        assert_eq!(
            suppressor.observe(listing, dec(10_000), at(2)),
            Observation::NoPending
        );
    }

    #[test]
    fn different_value_is_external_change_and_keeps_pending() {
        let suppressor = suppressor();
        let listing = ListingId::generate();
        suppressor.register(listing, dec(10_000), at(0));

        assert_eq!(
            suppressor.observe(listing, dec(9_000), at(1)),
            Observation::ExternalChange
        );
        // Yankı hâlâ gelebilir:
        assert_eq!(
            suppressor.observe(listing, dec(10_000), at(2)),
            Observation::Echo
        );
    }

    #[test]
    fn rounding_within_tolerance_is_echo() {
        let suppressor = suppressor(); // 0.01 tolerans
        let listing = ListingId::generate();
        suppressor.register(listing, Decimal::new(99_999, 3), at(0)); // 99.999

        // Pazaryeri 100.00 döndürdü: yuvarlama farkı yankı sayılır.
        assert_eq!(
            suppressor.observe(listing, dec(10_000), at(1)),
            Observation::Echo
        );
    }

    #[test]
    fn expired_pending_is_dropped() {
        let suppressor = suppressor(); // 60 sn TTL
        let listing = ListingId::generate();
        suppressor.register(listing, dec(10_000), at(0));

        assert_eq!(
            suppressor.observe(listing, dec(10_000), at(60)),
            Observation::NoPending
        );
        assert_eq!(suppressor.pending_count(), 0);
    }

    #[test]
    fn listings_are_independent() {
        let suppressor = suppressor();
        let first = ListingId::generate();
        let second = ListingId::generate();
        suppressor.register(first, dec(100), at(0));

        assert_eq!(
            suppressor.observe(second, dec(100), at(1)),
            Observation::NoPending
        );
        assert_eq!(
            suppressor.observe(first, dec(100), at(1)),
            Observation::Echo
        );
    }

    #[test]
    fn clear_expired_removes_only_old_entries() {
        let suppressor = suppressor();
        suppressor.register(ListingId::generate(), dec(1), at(0));
        suppressor.register(ListingId::generate(), dec(2), at(30));

        suppressor.clear_expired(at(61));

        assert_eq!(suppressor.pending_count(), 1);
    }

    #[test]
    fn constructor_validates_inputs() {
        assert!(EchoSuppressor::new(Decimal::NEGATIVE_ONE, Duration::seconds(1)).is_err());
        assert!(EchoSuppressor::new(Decimal::ZERO, Duration::ZERO).is_err());
    }

    proptest! {
        #[test]
        fn echo_implies_within_tolerance(
            written in -1_000_000i64..1_000_000,
            observed in -1_000_000i64..1_000_000,
        ) {
            let suppressor = suppressor();
            let listing = ListingId::generate();
            let written = dec(written);
            suppressor.register(listing, written, at(0));

            if suppressor.observe(listing, dec(observed), at(1)) == Observation::Echo {
                let diff = (dec(observed) - written).abs();
                prop_assert!(diff <= Decimal::new(1, 2));
            }
        }
    }
}
