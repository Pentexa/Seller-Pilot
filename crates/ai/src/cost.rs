//! Token maliyeti: tam sayı mikro-USD, kayan nokta yok.

use sellerpilot_domain::DomainError;

use crate::TokenUsage;

/// 1 USD = 1_000_000 mikro-USD.
pub const MICROS_PER_USD: i64 = 1_000_000;

/// Token başına fiyat, mikro-USD cinsinden.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TokenPrice {
    /// Girdi tokenı fiyatı.
    pub input_micros_per_token: i64,
    /// Çıktı tokenı fiyatı.
    pub output_micros_per_token: i64,
}

/// Kullanımın maliyetini mikro-USD olarak hesaplar.
///
/// Negatif token/fiyat reddedilir; taşma sessizce sarmak yerine hataya döner.
pub fn cost_micros(usage: TokenUsage, price: TokenPrice) -> Result<i64, DomainError> {
    if usage.input_tokens < 0 || usage.output_tokens < 0 {
        return Err(DomainError::InvariantViolated(
            "token sayısı negatif olamaz",
        ));
    }
    if price.input_micros_per_token < 0 || price.output_micros_per_token < 0 {
        return Err(DomainError::InvariantViolated(
            "token fiyatı negatif olamaz",
        ));
    }

    let input = usage
        .input_tokens
        .checked_mul(price.input_micros_per_token)
        .ok_or(DomainError::ArithmeticOverflow)?;
    let output = usage
        .output_tokens
        .checked_mul(price.output_micros_per_token)
        .ok_or(DomainError::ArithmeticOverflow)?;
    input
        .checked_add(output)
        .ok_or(DomainError::ArithmeticOverflow)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn price() -> TokenPrice {
        TokenPrice {
            input_micros_per_token: 1,
            output_micros_per_token: 4,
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
            input_micros_per_token: 2,
            output_micros_per_token: 0,
        };
        assert!(matches!(
            cost_micros(usage, price),
            Err(DomainError::ArithmeticOverflow)
        ));
    }
}
