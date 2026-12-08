//! Basit devre kesici: ardışık hatalar sonrası pazaryerine vurmayı durdurur.

use std::num::NonZeroU32;
use std::time::Duration;

use tokio::time::Instant;

/// Devre kesici durumu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BreakerState {
    /// Normal: istekler geçer.
    Closed,
    /// Açık: soğuma süresi dolana kadar istekler beklemede kalır.
    Open,
}

/// Ardışık hata eşiğinde açılan, soğuma sonrası tekrar denemeye izin veren devre kesici.
#[derive(Debug)]
pub struct CircuitBreaker {
    threshold: NonZeroU32,
    cooldown: Duration,
    consecutive_failures: u32,
    opened_at: Option<Instant>,
}

impl CircuitBreaker {
    /// Eşik ve soğuma süresiyle kurulur.
    #[must_use]
    pub fn new(threshold: NonZeroU32, cooldown: Duration) -> Self {
        Self {
            threshold,
            cooldown,
            consecutive_failures: 0,
            opened_at: None,
        }
    }

    /// İstek gönderilebilir mi?
    ///
    /// Soğuma dolduysa yarım-açık tek deneme için izin verilir; başarısız olursa
    /// sayaç korunduğu için devre hemen yeniden açılır.
    pub fn allow(&mut self, now: Instant) -> bool {
        match self.opened_at {
            None => true,
            Some(opened_at) if now.duration_since(opened_at) >= self.cooldown => {
                self.opened_at = None;
                true
            }
            Some(_) => false,
        }
    }

    /// Başarı: devre kapanır ve sayaç sıfırlanır.
    pub fn record_success(&mut self) {
        self.consecutive_failures = 0;
        self.opened_at = None;
    }

    /// Hata: eşiğe ulaşıldıysa devre açılır.
    pub fn record_failure(&mut self, now: Instant) {
        self.consecutive_failures = self.consecutive_failures.saturating_add(1);
        if self.consecutive_failures >= self.threshold.get() {
            self.opened_at = Some(now);
        }
    }

    /// Mevcut durum (gözlemlenebilirlik için).
    #[must_use]
    pub fn state(&self) -> BreakerState {
        if self.opened_at.is_some() {
            BreakerState::Open
        } else {
            BreakerState::Closed
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn breaker() -> CircuitBreaker {
        CircuitBreaker::new(NonZeroU32::new(2).unwrap(), Duration::from_secs(10))
    }

    #[tokio::test]
    async fn opens_after_threshold_and_blocks() {
        let mut breaker = breaker();
        let t0 = Instant::now();

        assert!(breaker.allow(t0));
        breaker.record_failure(t0);
        assert!(breaker.allow(t0));
        breaker.record_failure(t0);

        assert_eq!(breaker.state(), BreakerState::Open);
        assert!(!breaker.allow(t0 + Duration::from_secs(9)));
    }

    #[tokio::test]
    async fn half_open_failure_reopens_immediately() {
        let mut breaker = breaker();
        let t0 = Instant::now();
        breaker.record_failure(t0);
        breaker.record_failure(t0);

        // Soğuma doldu: tek deneme izni.
        assert!(breaker.allow(t0 + Duration::from_secs(10)));
        breaker.record_failure(t0 + Duration::from_secs(10));

        assert_eq!(breaker.state(), BreakerState::Open);
    }

    #[tokio::test]
    async fn half_open_success_closes() {
        let mut breaker = breaker();
        let t0 = Instant::now();
        breaker.record_failure(t0);
        breaker.record_failure(t0);

        assert!(breaker.allow(t0 + Duration::from_secs(10)));
        breaker.record_success();

        assert_eq!(breaker.state(), BreakerState::Closed);
    }
}
