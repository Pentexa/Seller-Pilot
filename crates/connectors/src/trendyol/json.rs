//! Pazaryeri JSON'undan kayıpsız `Decimal` okuma.

use std::str::FromStr;

use rust_decimal::Decimal;
use serde::{Deserialize, Deserializer};

/// JSON sayısını kayıpsız `Decimal`'a çevirir.
///
/// `f64`'e asla düşülmez: `serde_json`'in `arbitrary_precision` özelliği sayesinde
/// sayının orijinal metni korunur ve `Decimal::from_str` onu birebir okur.
pub(super) fn decimal_from_json<'de, D>(deserializer: D) -> Result<Decimal, D::Error>
where
    D: Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    match value {
        serde_json::Value::Number(number) => {
            Decimal::from_str(&number.to_string()).map_err(serde::de::Error::custom)
        }
        serde_json::Value::String(text) => {
            Decimal::from_str(&text).map_err(serde::de::Error::custom)
        }
        other => Err(serde::de::Error::custom(format!(
            "para alanı sayı veya string olmalı, gelen: {other}"
        ))),
    }
}
