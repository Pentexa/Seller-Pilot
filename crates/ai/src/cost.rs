//! Token maliyeti: tam sayı mikro-USD sonuç, ara hesap tam ondalık (`Decimal`).
//!
//! Token fiyatları 1 mikro-USD'nin altında olabilir (ör. $0.10/M token =
//! 0.1 mikro/token), bu yüzden fiyat `Decimal` tutulur; tek yuvarlama sonda yapılır.

use rust_decimal::prelude::ToPrimitive;
use rust_decimal::{Decimal, RoundingStrategy};
use sellerpilot_domain::DomainError;

use crate::TokenUsage;

/// 1 USD = 1_000_000 mikro-USD.
pub const MICROS_PER_USD: i64 = 1_000_000;

/// Token başına fiyat, mikro-USD cinsinden (küsuratlı olabilir).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TokenPrice {
    /// Girdi tokenı fiyatı.
    pub input_micros_per_token: Decimal,
    /// Çıktı tokenı fiyatı.
    pub output_micros_per_token: Decimal,
}

/// Kullanımın maliyetini mikro-USD olarak hesaplar.
///
/// Negatif token/fiyat reddedilir; taşma sessizce sarmak yerine hataya döner.
/// Sonuç en yakın tam mikro-USD'ye yuvarlanır (yarım yukarı).
pub fn cost_micros(usage: TokenUsage, price: TokenPrice) -> Result<i64, DomainError> {
    if usage.input_tokens < 0 || usage.output_tokens < 0 {
        return Err(DomainError::InvariantViolated(
            "token sayısı negatif olamaz",
        ));
    }
    if price.input_micros_per_token.is_sign_negative()
        || price.output_micros_per_token.is_sign_negative()
    {
        return Err(DomainError::InvariantViolated(
            "token fiyatı negatif olamaz",
        ));
    }

    let input = Decimal::from(usage.input_tokens)
        .checked_mul(price.input_micros_per_token)
        .ok_or(DomainError::ArithmeticOverflow)?;
    let output = Decimal::from(usage.output_tokens)
        .checked_mul(price.output_micros_per_token)
        .ok_or(DomainError::ArithmeticOverflow)?;
    let total = input
        .checked_add(output)
        .ok_or(DomainError::ArithmeticOverflow)?;

    total
        .round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero)
        .to_i64()
        .ok_or(DomainError::ArithmeticOverflow)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn price() -> TokenPrice {
        TokenPrice {
            input_micros_per_token: Decimal::ONE,
            output_micros_per_token: Decimal::from(4),
        }
    }

    #[test]
    fn cost_is_exact_integer_arithmetic() {
        let usage = TokenUsage {
            input_tokens: 1_000,
            output_tokens: 250,
        };
        assert_eq!(cost_micros(usage, price()).unwrap(), 2_000);
    }

    #[test]
    fn sub_micro_prices_are_exact() {
        // $0.10/M girdi, $0.35/M çıktı:
        let mercury = TokenPrice {
            input_micros_per_token: Decimal::new(1, 1),   // 0.1
            output_micros_per_token: Decimal::new(35, 2), // 0.35
        };
        let usage = TokenUsage {
            input_tokens: 10_000,
            output_tokens: 2_000,
        };
        // 10_000 × 0.1 + 2_000 × 0.35 = 1_000 + 700 = 1_700
        assert_eq!(cost_micros(usage, mercury).unwrap(), 1_700);
    }

    #[test]
    fn fractional_micros_round_to_nearest() {
        // 1 token × 0.5 mikro = 0.5 → 1 mikro (yarım yukarı)
        let half = TokenPrice {
            input_micros_per_token: Decimal::new(5, 1),
            output_micros_per_token: Decimal::ZERO,
        };
        let usage = TokenUsage {
            input_tokens: 1,
            output_tokens: 0,
        };
        assert_eq!(cost_micros(usage, half).unwrap(), 1);
    }

    #[test]
    fn negative_values_are_rejected() {
        let usage = TokenUsage {
            input_tokens: -1,
            output_tokens: 0,
        };
        assert!(cost_micros(usage, price()).is_err());
    }

    #[test]
    fn overflow_is_an_error_not_a_wrap() {
        let usage = TokenUsage {
            input_tokens: i64::MAX,
            output_tokens: 0,
        };
        let price = TokenPrice {
            input_micros_per_token: Decimal::MAX,
            output_micros_per_token: Decimal::ZERO,
        };
        assert!(matches!(
            cost_micros(usage, price),
            Err(DomainError::ArithmeticOverflow)
        ));
    }
}
