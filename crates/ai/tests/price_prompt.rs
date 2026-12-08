//! Fiyat önerisi istemi testleri.

#![allow(clippy::unwrap_used)]

use std::str::FromStr;

use rust_decimal::Decimal;
use sellerpilot_ai::{build_price_optimization_prompt, parse_price_suggestion};
use sellerpilot_domain::{Currency, Listing, ListingId, Marketplace, Money, TenantId};

fn money(value: &str) -> Money {
    Money::new(Decimal::from_str(value).unwrap(), Currency::Try).unwrap()
}

fn listing() -> Listing {
    Listing {
        id: ListingId::generate(),
        tenant: TenantId::generate(),
        marketplace: Marketplace::Trendyol,
        barcode: "SKU-1".to_owned(),
        title: "Tişört".to_owned(),
        price: money("100.00"),
        quantity: 3,
        cost: Some(money("60.00")),
    }
}

#[test]
fn request_includes_current_price_and_cost() {
    let request = build_price_optimization_prompt(&listing(), "small-flash", 128);

    assert!(request.user.contains("100.00"));
    assert!(request.user.contains("60.00"));
    assert!(request.user.contains("SKU-1"));
    assert!(request.system.contains("JSON"));
    assert_eq!(request.max_output_tokens, 128);
}

#[test]
fn parses_valid_price() {
    assert_eq!(
        parse_price_suggestion(r#"{"price":"129.90"}"#, Currency::Try).unwrap(),
        money("129.90")
    );
}

#[test]
fn rejects_invalid_price() {
    for text in [
        "{}",
        r#"{"price":"abc"}"#,
        r#"{"price":"-5"}"#,
        r#"{"price":"0"}"#,
    ] {
        assert!(
            parse_price_suggestion(text, Currency::Try).is_err(),
            "{text}"
        );
    }
}
