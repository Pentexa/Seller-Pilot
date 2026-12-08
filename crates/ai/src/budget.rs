//! Bütçe kapısı: AI işi başlatılmadan önce kalan kota kontrolü.

use sellerpilot_domain::DomainError;

/// Bütçe kontrolünün sonucu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BudgetDecision {
    /// Harcama yapılabilir.
    Allowed,
    /// Bütçe yetersiz.
    Rejected {
        /// Kalan bütçe (mikro-USD).
        remaining_micros: i64,
        /// Tahmini maliyet (mikro-USD).
        estimated_micros: i64,
    },
}

/// Tahmini maliyet kalan bütçeye sığıyor mu?
///
/// `remaining_micros == None` kotanın tanımlı olmadığı (sınırsız) anlamına gelir.
pub fn check_budget(
    remaining_micros: Option<i64>,
    estimated_micros: i64,
) -> Result<BudgetDecision, DomainError> {
    if estimated_micros < 0 {
        return Err(DomainError::InvariantViolated(
            "tahmini maliyet negatif olamaz",
        ));
    }
    match remaining_micros {
        None => Ok(BudgetDecision::Allowed),
        Some(remaining) if estimated_micros <= remaining => Ok(BudgetDecision::Allowed),
        Some(remaining) => Ok(BudgetDecision::Rejected {
            remaining_micros: remaining,
            estimated_micros,
        }),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn no_quota_means_unlimited() {
        assert_eq!(check_budget(None, 1_000).unwrap(), BudgetDecision::Allowed);
    }

    #[test]
    fn fits_within_remaining() {
        assert_eq!(
            check_budget(Some(500), 500).unwrap(),
            BudgetDecision::Allowed
        );
    }

    #[test]
    fn rejects_when_estimate_exceeds_remaining() {
        assert_eq!(
            check_budget(Some(100), 250).unwrap(),
            BudgetDecision::Rejected {
                remaining_micros: 100,
                estimated_micros: 250,
            }
        );
    }

    #[test]
    fn negative_estimate_is_rejected() {
        assert!(check_budget(Some(100), -1).is_err());
    }
}
