//! Para tipi: `Decimal` tabanlı; `f64`/`f32` asla.
//!
//! AGENTS.md madde 2:
//! - Tüm parasal hesap `Decimal` ile yapılır.
//! - Her tutar bir para birimi taşır; farklı para birimleri toplanamaz.

use std::fmt;

use rust_decimal::Decimal;

use crate::DomainError;

/// Desteklenen para birimleri (pazaryeri hakedişleri çoklu para birimindedir).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Currency {
    Try,
    Usd,
    Eur,
}

impl Currency {
    /// ISO 4217 kodu.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Try => "TRY",
            Self::Usd => "USD",
            Self::Eur => "EUR",
        }
    }

    /// Koddan para birimi; bilinmeyen kod `None`.
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "TRY" => Some(Self::Try),
            "USD" => Some(Self::Usd),
            "EUR" => Some(Self::Eur),
            _ => None,
        }
    }
}

impl fmt::Display for Currency {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

/// Parasal değer: `Decimal` tutar + para birimi.
///
/// `f64`/`f32` kabul eden hiçbir constructor yoktur; kayan noktalı bir değer
/// ancak dışarıda `Decimal`'a çevrildikten sonra buraya girebilir.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Money {
    amount: Decimal,
    currency: Currency,
}

impl Money {
    /// Sıfır tutar.
    #[must_use]
    pub const fn zero(currency: Currency) -> Self {
        Self {
            amount: Decimal::ZERO,
            currency,
        }
    }

    /// Tutar ve para biriminden para oluşturur. Negatif tutarlar reddedilir.
    pub fn new(amount: Decimal, currency: Currency) -> Result<Self, DomainError> {
        if amount.is_sign_negative() && !amount.is_zero() {
            return Err(DomainError::NegativeAmount(amount.to_string()));
        }
        Ok(Self { amount, currency })
    }

    /// İşaret kontrolü olmadan oluşturur (düzeltme/iptal kayıtları için).
    #[must_use]
    pub const fn from_parts_unchecked(amount: Decimal, currency: Currency) -> Self {
        Self { amount, currency }
    }

    #[must_use]
    pub const fn amount(&self) -> Decimal {
        self.amount
    }

    #[must_use]
    pub const fn currency(&self) -> Currency {
        self.currency
    }

    #[must_use]
    pub fn is_zero(&self) -> bool {
        self.amount.is_zero()
    }

    fn ensure_same_currency(self, other: Self) -> Result<(), DomainError> {
        if self.currency != other.currency {
            return Err(DomainError::CurrencyMismatch {
                expected: self.currency,
                actual: other.currency,
            });
        }
        Ok(())
    }

    /// Taşma kontrolü ile toplama.
    pub fn checked_add(self, other: Self) -> Result<Self, DomainError> {
        self.ensure_same_currency(other)?;
        self.amount
            .checked_add(other.amount)
            .map(|amount| Self {
                amount,
                currency: self.currency,
            })
            .ok_or(DomainError::ArithmeticOverflow)
    }

    /// Taşma kontrolü ile çıkarma; sonuç negatifse hata.
    pub fn checked_sub(self, other: Self) -> Result<Self, DomainError> {
        self.ensure_same_currency(other)?;
        let amount = self
            .amount
            .checked_sub(other.amount)
            .ok_or(DomainError::ArithmeticOverflow)?;
        Self::new(amount, self.currency)
    }

    /// Oranla çarpma (komisyon, KDV vb.).
    pub fn checked_mul(self, factor: Decimal) -> Result<Self, DomainError> {
        self.amount
            .checked_mul(factor)
            .map(|amount| Self {
                amount,
                currency: self.currency,
            })
            .ok_or(DomainError::ArithmeticOverflow)
    }

    /// Bölenle bölme; bölen sıfırsa veya taşma olursa hata.
    pub fn checked_div(self, divisor: Decimal) -> Result<Self, DomainError> {
        if divisor.is_zero() {
            return Err(DomainError::DivisionByZero);
        }
        self.amount
            .checked_div(divisor)
            .map(|amount| Self {
                amount,
                currency: self.currency,
            })
            .ok_or(DomainError::ArithmeticOverflow)
    }

    /// Satış tutarına göre kâr marjı: `(satış - maliyet) / satış`.
    pub fn margin(sale: Self, cost: Self) -> Result<Decimal, DomainError> {
        sale.ensure_same_currency(cost)?;
        if sale.is_zero() {
            return Err(DomainError::DivisionByZero);
        }
        let profit = sale.checked_sub(cost)?;
        profit
            .amount
            .checked_div(sale.amount)
            .ok_or(DomainError::ArithmeticOverflow)
    }
}

impl fmt::Display for Money {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.amount, self.currency)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::str::FromStr;

    use super::*;

    fn try_money(value: &str) -> Money {
        Money::new(Decimal::from_str(value).unwrap(), Currency::Try).unwrap()
    }

    #[test]
    fn rejects_negative_amounts() {
        let amount = Decimal::from_str("-1.5").unwrap();
        assert!(matches!(
            Money::new(amount, Currency::Try),
            Err(DomainError::NegativeAmount(_))
        ));
    }

    #[test]
    fn cannot_add_different_currencies() {
        let lira = Money::new(Decimal::ONE, Currency::Try).unwrap();
        let dollar = Money::new(Decimal::ONE, Currency::Usd).unwrap();
        assert!(matches!(
            lira.checked_add(dollar),
            Err(DomainError::CurrencyMismatch { .. })
        ));
    }

    #[test]
    fn decimal_arithmetic_is_exact() {
        // f64 olsaydı 0.1 + 0.2 != 0.3 olurdu.
        let sum = try_money("0.1").checked_add(try_money("0.2")).unwrap();
        assert_eq!(sum, try_money("0.3"));
    }

    #[test]
    fn margin_is_computed_exactly() {
        let margin = Money::margin(try_money("100"), try_money("80")).unwrap();
        assert_eq!(margin, Decimal::from_str("0.2").unwrap());
    }

    #[test]
    fn margin_with_zero_sale_fails() {
        let sale = Money::zero(Currency::Try);
        assert!(matches!(
            Money::margin(sale, try_money("10")),
            Err(DomainError::DivisionByZero)
        ));
    }

    #[test]
    fn subtraction_below_zero_fails() {
        assert!(matches!(
            try_money("10").checked_sub(try_money("11")),
            Err(DomainError::NegativeAmount(_))
        ));
    }

    #[test]
    fn division_is_exact_and_guarded() {
        assert_eq!(
            try_money("10").checked_div(Decimal::from(4)).unwrap(),
            try_money("2.5")
        );
        assert!(matches!(
            try_money("10").checked_div(Decimal::ZERO),
            Err(DomainError::DivisionByZero)
        ));
    }
}
