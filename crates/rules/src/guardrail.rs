//! Deterministik guardrail: AI önerisi pazaryerine gitmeden önce bu filtreden geçer.
//!
//! AI önerir, guardrail karar verir. [`Guardrail::evaluate`] saf bir fonksiyondur:
//! saat, ağ veya veritabanı erişimi yoktur; aynı girdi her zaman aynı sonucu verir.

use rust_decimal::Decimal;

use sellerpilot_domain::{DomainError, Money};

/// Guardrail politikası. Yalnızca [`Guardrail::new`] ile doğrulanmış hâlde kurulur.
#[derive(Clone, Debug)]
pub struct Guardrail {
    min_margin: Decimal,
    max_price: Option<Money>,
    max_delta: Decimal,
}

impl Guardrail {
    /// Politikayı doğrular.
    ///
    /// - `min_margin`: [0, 1) aralığında brüt kâr marjı (satış fiyatı üzerinden).
    /// - `max_price`: üst fiyat sınırı (MAP). `None` ise sınırsız.
    /// - `max_delta`: bir değerlendirmede fiyatın en fazla değişebileceği oran, > 0.
    pub fn new(
        min_margin: Decimal,
        max_price: Option<Money>,
        max_delta: Decimal,
    ) -> Result<Self, DomainError> {
        if min_margin.is_sign_negative() || min_margin >= Decimal::ONE {
            return Err(DomainError::InvariantViolated(
                "min_margin [0, 1) aralığında olmalı",
            ));
        }
        if max_delta <= Decimal::ZERO {
            return Err(DomainError::InvariantViolated("max_delta pozitif olmalı"));
        }
        Ok(Self {
            min_margin,
            max_price,
            max_delta,
        })
    }

    /// Minimum brüt marj.
    #[must_use]
    pub fn min_margin(&self) -> Decimal {
        self.min_margin
    }

    /// Üst fiyat sınırı.
    #[must_use]
    pub fn max_price(&self) -> Option<Money> {
        self.max_price
    }

    /// Pencere başına maksimum fiyat değişim oranı.
    #[must_use]
    pub fn max_delta(&self) -> Decimal {
        self.max_delta
    }

    /// Önerilen fiyat değişikliğini değerlendirir. Asla paniklemez.
    ///
    /// Mevcut fiyat sıfırsa (yeni ilan) delta kontrolü atlanır.
    #[must_use]
    pub fn evaluate(&self, change: &PriceChange) -> GuardrailDecision {
        if change.proposed.amount() <= Decimal::ZERO {
            return GuardrailDecision::Rejected(RejectionReason::NonPositivePrice);
        }
        if change.proposed.amount() < change.cost.amount() {
            return GuardrailDecision::Rejected(RejectionReason::BelowCost);
        }
        match Money::margin(change.proposed, change.cost) {
            Ok(margin) if margin >= self.min_margin => {}
            Ok(_) => return GuardrailDecision::Rejected(RejectionReason::BelowMinMargin),
            Err(_) => return GuardrailDecision::Rejected(RejectionReason::BelowCost),
        }
        if let Some(max_price) = self.max_price {
            // Farklı para birimindeki tavan uygulanamaz; güvenli taraf reddetmektir.
            if max_price.currency() != change.proposed.currency()
                || change.proposed.amount() > max_price.amount()
            {
                return GuardrailDecision::Rejected(RejectionReason::AboveMaxPrice);
            }
        }
        if change.current.amount() > Decimal::ZERO {
            let ratio = change
                .proposed
                .amount()
                .checked_sub(change.current.amount())
                .map(|diff| diff.abs())
                .and_then(|diff| diff.checked_div(change.current.amount()));
            match ratio {
                Some(ratio) if ratio <= self.max_delta => {}
                _ => return GuardrailDecision::Rejected(RejectionReason::DeltaTooLarge),
            }
        }
        GuardrailDecision::Approved
    }
}

/// Değerlendirilecek fiyat değişikliği. Üç tutar da aynı para birimindedir.
#[derive(Clone, Copy, Debug)]
pub struct PriceChange {
    current: Money,
    proposed: Money,
    cost: Money,
}

impl PriceChange {
    /// Üç tutarın da aynı para biriminde olmasını zorunlu kılar.
    pub fn new(current: Money, proposed: Money, cost: Money) -> Result<Self, DomainError> {
        if current.currency() != proposed.currency() {
            return Err(DomainError::CurrencyMismatch {
                expected: current.currency(),
                actual: proposed.currency(),
            });
        }
        if proposed.currency() != cost.currency() {
            return Err(DomainError::CurrencyMismatch {
                expected: proposed.currency(),
                actual: cost.currency(),
            });
        }
        Ok(Self {
            current,
            proposed,
            cost,
        })
    }

    /// Pazaryerindeki mevcut fiyat.
    #[must_use]
    pub fn current(&self) -> Money {
        self.current
    }

    /// Önerilen yeni fiyat.
    #[must_use]
    pub fn proposed(&self) -> Money {
        self.proposed
    }

    /// Ürünün birim maliyeti.
    #[must_use]
    pub fn cost(&self) -> Money {
        self.cost
    }
}

/// Guardrail kararı.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuardrailDecision {
    /// Fiyat yazılabilir.
    Approved,
    /// Fiyat yazılamaz.
    Rejected(RejectionReason),
}

/// Red gerekçesi.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RejectionReason {
    /// Fiyat sıfır veya negatif.
    NonPositivePrice,
    /// Fiyat maliyetin altında.
    BelowCost,
    /// Kâr marjı politikanın altında.
    BelowMinMargin,
    /// Fiyat üst sınırı aşıyor (veya tavan farklı para biriminde).
    AboveMaxPrice,
    /// Fiyat değişimi pencere sınırını aşıyor.
    DeltaTooLarge,
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::panic)]

    use proptest::prelude::*;

    use super::*;
    use sellerpilot_domain::Currency;

    fn cents() -> impl Strategy<Value = Decimal> {
        (0i64..10_000_000).prop_map(|value| Decimal::new(value, 2))
    }

    fn money() -> impl Strategy<Value = Money> {
        cents().prop_map(|amount| Money::from_parts_unchecked(amount, Currency::Try))
    }

    fn policy() -> Guardrail {
        Guardrail::new(Decimal::new(10, 2), None, Decimal::new(20, 2)).unwrap()
    }

    fn try_money(value: i64) -> Money {
        Money::from_parts_unchecked(Decimal::new(value, 2), Currency::Try)
    }

    fn change(current: i64, proposed: i64, cost: i64) -> PriceChange {
        PriceChange::new(try_money(current), try_money(proposed), try_money(cost)).unwrap()
    }

    #[test]
    fn policy_validation() {
        assert!(Guardrail::new(Decimal::ONE, None, Decimal::ONE).is_err());
        assert!(Guardrail::new(Decimal::ZERO, None, Decimal::ZERO).is_err());
        assert!(Guardrail::new(Decimal::ZERO, None, Decimal::ONE).is_ok());
    }

    #[test]
    fn hand_computed_example() {
        let guardrail = policy();
        // Maliyet 80.00, marj tabanı %10: 90.00 kabul, 85.00 red (marj %5.88).
        assert_eq!(
            guardrail.evaluate(&change(10_000, 9_000, 8_000)),
            GuardrailDecision::Approved
        );
        assert_eq!(
            guardrail.evaluate(&change(10_000, 8_500, 8_000)),
            GuardrailDecision::Rejected(RejectionReason::BelowMinMargin)
        );
    }

    #[test]
    fn rejects_below_cost() {
        assert_eq!(
            policy().evaluate(&change(10_000, 7_000, 8_000)),
            GuardrailDecision::Rejected(RejectionReason::BelowCost)
        );
    }

    #[test]
    fn rejects_large_delta() {
        // %30 değişim, %20 sınırını aşar.
        assert_eq!(
            policy().evaluate(&change(10_000, 13_000, 5_000)),
            GuardrailDecision::Rejected(RejectionReason::DeltaTooLarge)
        );
    }

    #[test]
    fn rejects_above_max_price() {
        let guardrail = Guardrail::new(
            Decimal::new(10, 2),
            Some(try_money(12_000)),
            Decimal::new(50, 2),
        )
        .unwrap();
        assert_eq!(
            guardrail.evaluate(&change(10_000, 12_500, 5_000)),
            GuardrailDecision::Rejected(RejectionReason::AboveMaxPrice)
        );
    }

    #[test]
    fn rejects_zero_price() {
        assert_eq!(
            policy().evaluate(&change(10_000, 0, 0)),
            GuardrailDecision::Rejected(RejectionReason::NonPositivePrice)
        );
    }

    #[test]
    fn price_change_rejects_mixed_currencies() {
        let usd = Money::from_parts_unchecked(Decimal::ONE, Currency::Usd);
        assert!(matches!(
            PriceChange::new(try_money(100), usd, try_money(50)),
            Err(DomainError::CurrencyMismatch { .. })
        ));
    }

    proptest! {
        #[test]
        fn never_approves_below_cost(current in money(), proposed in money(), cost in money()) {
            let change = PriceChange::new(current, proposed, cost).unwrap();
            if policy().evaluate(&change) == GuardrailDecision::Approved {
                prop_assert!(proposed.amount() >= cost.amount());
            }
        }

        #[test]
        fn approved_implies_min_margin(current in money(), proposed in money(), cost in money()) {
            let guardrail = policy();
            let change = PriceChange::new(current, proposed, cost).unwrap();
            if guardrail.evaluate(&change) == GuardrailDecision::Approved {
                let margin = Money::margin(proposed, cost).unwrap();
                prop_assert!(margin >= guardrail.min_margin());
            }
        }

        #[test]
        fn approved_implies_delta_cap(current in money(), proposed in money(), cost in money()) {
            let guardrail = policy();
            let change = PriceChange::new(current, proposed, cost).unwrap();
            if guardrail.evaluate(&change) == GuardrailDecision::Approved
                && current.amount() > Decimal::ZERO
            {
                let diff = (proposed.amount() - current.amount()).abs();
                let ratio = diff / current.amount();
                prop_assert!(ratio <= guardrail.max_delta());
            }
        }

        #[test]
        fn approved_implies_max_price(current in money(), proposed in money(), cost in money()) {
            let max = try_money(50_000);
            let guardrail =
                Guardrail::new(Decimal::new(5, 2), Some(max), Decimal::ONE).unwrap();
            let change = PriceChange::new(current, proposed, cost).unwrap();
            if guardrail.evaluate(&change) == GuardrailDecision::Approved {
                prop_assert!(proposed.amount() <= max.amount());
            }
        }
    }
}
