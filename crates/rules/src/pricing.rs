//! Fiyatlandırma kuralları: deterministik öneri üretimi.
//!
//! Üretici önerir, guardrail onay anında karar verir: buradaki öneri
//! pazaryerine doğrudan gitmez.

use rust_decimal::Decimal;
use rust_decimal::RoundingStrategy;

use sellerpilot_domain::{DomainError, Listing, Money, ProposedAction};

/// Hedef marjı sağlayan minimum satış fiyatı (yukarı yuvarlanır).
///
/// Brüt marj satış fiyatı üzerinden tanımlıdır: `(fiyat - maliyet) / fiyat`.
pub fn floor_price(cost: Money, min_margin: Decimal) -> Result<Money, DomainError> {
    if min_margin.is_sign_negative() || min_margin >= Decimal::ONE {
        return Err(DomainError::InvariantViolated(
            "min_margin [0, 1) aralığında olmalı",
        ));
    }
    let divisor = Decimal::ONE - min_margin; // (0, 1]
    let raw = cost.checked_div(divisor)?;
    // Yukarı yuvarla: hedef marj asla altına düşmesin.
    let rounded = raw
        .amount()
        .round_dp_with_strategy(2, RoundingStrategy::ToPositiveInfinity);
    Money::new(rounded, raw.currency())
}

/// İlanlardan onay bekleyecek eylem önerileri üreten kural.
pub trait ProposalGenerator {
    /// İlan için öneri üretir; uygun değilse `None`.
    fn generate(&self, listing: &Listing) -> Result<Option<ProposedAction>, DomainError>;
}

/// Maliyeti bilinen ve hedef marjın altına düşen ilanlar için fiyat artışı önerir.
#[derive(Clone, Copy, Debug)]
pub struct MarginProtector {
    target_margin: Decimal,
}

impl MarginProtector {
    /// Hedef marjı [0, 1) aralığında doğrular.
    pub fn new(target_margin: Decimal) -> Result<Self, DomainError> {
        if target_margin.is_sign_negative() || target_margin >= Decimal::ONE {
            return Err(DomainError::InvariantViolated(
                "target_margin [0, 1) aralığında olmalı",
            ));
        }
        Ok(Self { target_margin })
    }

    /// Hedef marj.
    #[must_use]
    pub fn target_margin(&self) -> Decimal {
        self.target_margin
    }
}

impl ProposalGenerator for MarginProtector {
    fn generate(&self, listing: &Listing) -> Result<Option<ProposedAction>, DomainError> {
        let Some(cost) = listing.cost else {
            return Ok(None);
        };
        if cost.currency() != listing.price.currency() {
            return Err(DomainError::CurrencyMismatch {
                expected: listing.price.currency(),
                actual: cost.currency(),
            });
        }

        let margin_ok = match Money::margin(listing.price, cost) {
            Ok(margin) => margin >= self.target_margin,
            // Satış fiyatı sıfır veya maliyetin altında: hedefin altında demektir.
            Err(DomainError::DivisionByZero | DomainError::NegativeAmount(_)) => false,
            Err(other) => return Err(other),
        };
        if margin_ok {
            return Ok(None);
        }

        let floor = floor_price(cost, self.target_margin)?;
        if floor.amount() <= listing.price.amount() {
            return Ok(None);
        }

        Ok(Some(ProposedAction::UpdatePrice {
            listing: listing.id,
            new_price: floor,
        }))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use proptest::prelude::*;

    use super::*;
    use sellerpilot_domain::{Currency, ListingId, Marketplace, TenantId};

    fn money_cents(value: i64) -> Money {
        Money::from_parts_unchecked(Decimal::new(value, 2), Currency::Try)
    }

    fn listing(price: Money, cost: Option<Money>) -> Listing {
        Listing {
            id: ListingId::generate(),
            tenant: TenantId::generate(),
            marketplace: Marketplace::Trendyol,
            barcode: "SKU-1".to_owned(),
            title: "Ürün".to_owned(),
            price,
            quantity: 1,
            cost,
        }
    }

    #[test]
    fn floor_price_rounds_up() {
        // 100 / 0.85 = 117.647... → 117.65
        assert_eq!(
            floor_price(money_cents(10_000), Decimal::new(15, 2)).unwrap(),
            money_cents(11_765)
        );
    }

    #[test]
    fn proposes_floor_price_when_margin_is_low() {
        let protector = MarginProtector::new(Decimal::new(20, 2)).unwrap();
        let action = protector
            .generate(&listing(money_cents(10_000), Some(money_cents(9_000))))
            .unwrap();

        // 90 / 0.8 = 112.50
        assert!(matches!(
            action,
            Some(ProposedAction::UpdatePrice { new_price, .. }) if new_price == money_cents(11_250)
        ));
    }

    #[test]
    fn stays_silent_when_margin_is_healthy() {
        let protector = MarginProtector::new(Decimal::new(20, 2)).unwrap();
        let action = protector
            .generate(&listing(money_cents(10_000), Some(money_cents(5_000))))
            .unwrap();
        assert!(action.is_none());
    }

    #[test]
    fn stays_silent_without_cost() {
        let protector = MarginProtector::new(Decimal::new(20, 2)).unwrap();
        assert!(
            protector
                .generate(&listing(money_cents(10_000), None))
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn proposes_when_price_is_below_cost() {
        let protector = MarginProtector::new(Decimal::new(20, 2)).unwrap();
        let action = protector
            .generate(&listing(money_cents(500), Some(money_cents(1_000))))
            .unwrap();
        assert!(matches!(action, Some(ProposedAction::UpdatePrice { .. })));
    }

    proptest! {
        #[test]
        fn proposed_price_always_meets_target(
            price_cents in 0i64..10_000_000,
            cost_cents in 1i64..10_000_000,
            target in 1u32..99,
        ) {
            let target_margin = Decimal::new(i64::from(target), 2);
            let protector = MarginProtector::new(target_margin).unwrap();
            let cost = money_cents(cost_cents);
            let listing = listing(money_cents(price_cents), Some(cost));

            if let Some(ProposedAction::UpdatePrice { new_price, .. }) =
                protector.generate(&listing).unwrap()
            {
                prop_assert!(new_price.amount() >= cost.amount());
                let margin = Money::margin(new_price, cost).unwrap();
                prop_assert!(margin >= target_margin);
            }
        }
    }
}
