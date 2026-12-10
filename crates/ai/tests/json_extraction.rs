//! LLM çıktısından JSON çıkarma toleransı.

#![allow(clippy::unwrap_used)]

use rust_decimal::Decimal;
use sellerpilot_ai::{parse_price_suggestion, parse_title_suggestion};
use sellerpilot_domain::{Currency, Money};

#[test]
fn fenced_json_is_extracted() {
    let fenced = "```json\n{\"title\": \"Yeni Başlık\"}\n```";
    assert_eq!(parse_title_suggestion(fenced, 60).unwrap(), "Yeni Başlık");

    let fenced_price = "İşte öneri:\n```json\n{\"price\": \"129.90\"}\n```";
    assert_eq!(
        parse_price_suggestion(fenced_price, Currency::Try).unwrap(),
        Money::new(Decimal::new(12_990, 2), Currency::Try).unwrap()
    );
}

#[test]
fn plain_json_still_works() {
    assert_eq!(
        parse_title_suggestion(r#"{"title": "Düz"}"#, 60).unwrap(),
        "Düz"
    );
}

#[test]
fn garbage_without_object_is_rejected() {
    assert!(parse_title_suggestion("hiç json yok", 60).is_err());
    assert!(parse_price_suggestion("fiyat: bilinmiyor", Currency::Try).is_err());
}
