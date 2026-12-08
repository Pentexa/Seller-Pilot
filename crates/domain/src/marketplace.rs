//! Desteklenen pazaryerleri.

use std::fmt;

/// Bir pazaryeri.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Marketplace {
    Trendyol,
    Hepsiburada,
    Amazon,
    Etsy,
}

impl Marketplace {
    /// Kanonik kısa kod (DB ve loglarda kullanılır).
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Trendyol => "trendyol",
            Self::Hepsiburada => "hepsiburada",
            Self::Amazon => "amazon",
            Self::Etsy => "etsy",
        }
    }

    /// Kısa koddan pazaryeri; bilinmeyen kod `None` döner.
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "trendyol" => Some(Self::Trendyol),
            "hepsiburada" => Some(Self::Hepsiburada),
            "amazon" => Some(Self::Amazon),
            "etsy" => Some(Self::Etsy),
            _ => None,
        }
    }
}

impl fmt::Display for Marketplace {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}
