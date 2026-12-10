//! İstem üretimi ve LLM çıktısının güvenli ayrıştırılması.

use std::str::FromStr;

use rust_decimal::Decimal;
use sellerpilot_domain::{Currency, DomainError, Listing, Money};

use crate::LlmRequest;

/// İlan optimizasyonu istemi için girdi.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListingPrompt {
    /// Ürün barkodu.
    pub barcode: String,
    /// Mevcut başlık.
    pub title: String,
    /// Görünen fiyat, örn. `"129.90 TRY"`.
    pub price: String,
    /// Kategori ipucu (varsa).
    pub category_hint: Option<String>,
}

/// Sistem talimatı: yalnızca şemaya uygun JSON.
pub const LISTING_SYSTEM_PROMPT: &str = "Sen bir pazaryeri satıcısının ilanlarını iyileştiren bir asistansın. \
Yanıtını yalnızca şu şemada JSON olarak ver: {\"title\": \"...\"}. Başka metin yazma, \
fiyat uydurma, ürünü abartma (ör. 'en iyi', 'garantili').";

/// İlan başlığı optimizasyonu için LLM isteği üretir.
#[must_use]
pub fn build_listing_optimization_prompt(
    prompt: &ListingPrompt,
    model: &str,
    max_output_tokens: u32,
) -> LlmRequest {
    let user = format!(
        "Barkod: {}\nMevcut başlık: {}\nFiyat: {}\nKategori ipucu: {}\n\
         Görev: başlığı 60 karakteri aşmadan, arama terimleri içerecek şekilde iyileştir.",
        prompt.barcode,
        prompt.title,
        prompt.price,
        prompt.category_hint.as_deref().unwrap_or("-"),
    );
    LlmRequest {
        model: model.to_owned(),
        system: LISTING_SYSTEM_PROMPT.to_owned(),
        user,
        max_output_tokens,
    }
}

/// LLM yanıtından başlık önerisini çıkarır.
///
/// Şema dışı, boş veya çok uzun yanıt reddedilir; serbest metin asla kabul edilmez.
pub fn parse_title_suggestion(text: &str, max_chars: usize) -> Result<String, DomainError> {
    let value = parse_json_object(text)?;
    let title = value
        .get("title")
        .and_then(|value| value.as_str())
        .ok_or_else(|| DomainError::AiPermanent("LLM yanıtında title yok".to_owned()))?;
    let title = title.trim();
    if title.is_empty() || title.chars().count() > max_chars {
        return Err(DomainError::AiPermanent(
            "LLM başlığı boş veya çok uzun".to_owned(),
        ));
    }
    Ok(title.to_owned())
}

/// Fiyat önerisi istemi için sistem talimatı.
pub const PRICE_SYSTEM_PROMPT: &str = "Sen bir pazaryeri satıcısının fiyatlarını iyileştiren bir asistansın. \
Yanıtını yalnızca şu şemada JSON olarak ver: {\"price\": \"129.90\"}. Başka metin yazma. \
Fiyat, mevcut para biriminde ve pozitif olmalı; maliyetin altına inmemeli.";

/// İlan için fiyat önerisi istemi üretir.
#[must_use]
pub fn build_price_optimization_prompt(
    listing: &Listing,
    model: &str,
    max_output_tokens: u32,
) -> LlmRequest {
    let cost = listing
        .cost
        .map(|cost| format!("{} {}", cost.amount(), cost.currency()))
        .unwrap_or_else(|| "-".to_owned());
    let user = format!(
        "Barkod: {}\nBaşlık: {}\nMevcut fiyat: {} {}\nMaliyet: {}\nStok: {}\n\
         Görev: bu ilan için rekabetçi ve marj koruyan tek bir satış fiyatı öner.",
        listing.barcode,
        listing.title,
        listing.price.amount(),
        listing.price.currency(),
        cost,
        listing.quantity,
    );
    LlmRequest {
        model: model.to_owned(),
        system: PRICE_SYSTEM_PROMPT.to_owned(),
        user,
        max_output_tokens,
    }
}

/// LLM yanıtından fiyat önerisini çıkarır.
///
/// Şema dışı, ayrıştırılamayan veya pozitif olmayan fiyat reddedilir.
pub fn parse_price_suggestion(text: &str, currency: Currency) -> Result<Money, DomainError> {
    let value = parse_json_object(text)?;
    let raw = value
        .get("price")
        .and_then(|value| value.as_str())
        .ok_or_else(|| DomainError::AiPermanent("LLM yanıtında price yok".to_owned()))?;
    let amount = Decimal::from_str(raw)
        .map_err(|_| DomainError::AiPermanent("LLM fiyatı sayı değil".to_owned()))?;
    if amount <= Decimal::ZERO {
        return Err(DomainError::AiPermanent(
            "LLM fiyatı pozitif olmalı".to_owned(),
        ));
    }
    Money::new(amount, currency)
}

/// LLM metninden JSON nesnesini çıkarır.
///
/// Önce metnin tamamı düz JSON olarak denenir; değilse ilk `{` ile son `}`
/// arasındaki parça ayrıştırılır (markdown ```json blokları ve çevre metin
/// toleransı). Asla paniklemez.
fn parse_json_object(text: &str) -> Result<serde_json::Value, DomainError> {
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(text) {
        return Ok(value);
    }

    let start = text
        .find('{')
        .ok_or_else(|| DomainError::AiPermanent("LLM yanıtı JSON değil".to_owned()))?;
    let end = text
        .rfind('}')
        .ok_or_else(|| DomainError::AiPermanent("LLM yanıtı JSON değil".to_owned()))?;
    let candidate = text
        .get(start..=end)
        .ok_or_else(|| DomainError::AiPermanent("LLM yanıtı JSON değil".to_owned()))?;

    serde_json::from_str(candidate)
        .map_err(|_| DomainError::AiPermanent("LLM yanıtı JSON değil".to_owned()))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn prompt() -> ListingPrompt {
        ListingPrompt {
            barcode: "SKU-1".to_owned(),
            title: "Tişört".to_owned(),
            price: "129.90 TRY".to_owned(),
            category_hint: Some("Giyim".to_owned()),
        }
    }

    #[test]
    fn request_carries_listing_data_and_strict_instructions() {
        let request = build_listing_optimization_prompt(&prompt(), "small-flash", 128);
        assert!(request.user.contains("SKU-1"));
        assert!(request.user.contains("Tişört"));
        assert!(request.user.contains("Giyim"));
        assert!(request.system.contains("JSON"));
        assert_eq!(request.max_output_tokens, 128);
    }

    #[test]
    fn parses_valid_title() {
        assert_eq!(
            parse_title_suggestion(r#"{"title":"  Pamuklu Tişört  "}"#, 60).unwrap(),
            "Pamuklu Tişört"
        );
    }

    #[test]
    fn rejects_non_json() {
        assert!(matches!(
            parse_title_suggestion("başlık: güzel tişört", 60),
            Err(DomainError::AiPermanent(_))
        ));
    }

    #[test]
    fn rejects_missing_or_oversized_title() {
        assert!(parse_title_suggestion(r#"{"name":"x"}"#, 60).is_err());
        assert!(parse_title_suggestion(r#"{"title":""}"#, 60).is_err());
        assert!(
            parse_title_suggestion(&format!(r#"{{"title":"{}"}}"#, "a".repeat(61)), 60).is_err()
        );
    }
}
