//! Ham pazaryeri yanıtı: değişmez arşive yazılan, üzerinden replay yapılabilen veri.

use time::OffsetDateTime;

/// Pazaryerinden alınan ham yanıt.
#[derive(Clone, Debug)]
pub struct RawPayload {
    /// Çağrılan uç nokta, örn. `GET /integration/order/sellers/123/orders`.
    pub endpoint: String,
    /// Verinin alındığı an (UTC).
    pub fetched_at: OffsetDateTime,
    /// Ham gövde (JSON baytları).
    pub body: Vec<u8>,
}

impl RawPayload {
    /// Yeni ham yük.
    #[must_use]
    pub fn new(
        endpoint: impl Into<String>,
        fetched_at: OffsetDateTime,
        body: impl Into<Vec<u8>>,
    ) -> Self {
        Self {
            endpoint: endpoint.into(),
            fetched_at,
            body: body.into(),
        }
    }
}
