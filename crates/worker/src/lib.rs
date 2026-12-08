//! Uygulama katmanı: outbox'taki onaylı eylemleri yürütücüye köprüler.

pub mod dispatcher;
pub mod sync;
pub mod trendyol;

pub use dispatcher::{DispatchReport, dispatch_once};
pub use sync::{TrendyolOrderSync, TrendyolProductSync};
pub use trendyol::TrendyolMarketplaceClient;
