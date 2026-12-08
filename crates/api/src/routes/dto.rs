//! API'de paylaşılan JSON temsilleri.

use sellerpilot_domain::Money;
use serde::Serialize;

/// Para temsili: tutar **her zaman string**, asla JSON float değil.
#[derive(Debug, Serialize)]
pub struct MoneyDto {
    /// Ondalık tutar metni, örn. `"195.99"`.
    pub amount: String,
    /// ISO 4217 kodu.
    pub currency: &'static str,
}

impl From<Money> for MoneyDto {
    fn from(money: Money) -> Self {
        Self {
            // NUMERIC(18,4) saklama ölçeği geri döndürür (195.9900); anlamlı
            // ölçek değil. Kanonik metne normalize ediyoruz.
            amount: money.amount().normalize().to_string(),
            currency: money.currency().code(),
        }
    }
}
