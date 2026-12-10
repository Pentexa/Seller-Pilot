//! Uygulama durumu: bağlantı havuzu, depolar ve varsayılan politikalar.

use std::fmt;
use std::sync::Arc;

use rust_decimal::Decimal;
use sellerpilot_ai::{DynLlmClient, TokenPrice};
use sellerpilot_domain::DomainError;
use sellerpilot_rules::{Guardrail, MarginProtector};
use sellerpilot_store::{
    AiUsageRepo, ApiKeyRepo, CredentialsRepo, DeadLetterRepo, ListingRepo, OrderRepo, ProposalRepo,
};
use sqlx::PgPool;

/// AI çalışma zamanı: LLM istemcisi, model ve token fiyatı.
#[derive(Clone)]
pub struct LlmRuntime {
    /// Sağlayıcıdan bağımsız istemci.
    pub client: Arc<dyn DynLlmClient>,
    /// Kullanılacak model kimliği.
    pub model: String,
    /// Token başına fiyat (mikro-USD).
    pub price: TokenPrice,
}

impl fmt::Debug for LlmRuntime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LlmRuntime")
            .field("model", &self.model)
            .field("price", &self.price)
            .finish_non_exhaustive()
    }
}

/// Router'a paylaşılan durum.
#[derive(Clone, Debug)]
pub struct AppState {
    /// Veritabanı havuzu (sağlık kontrolü için).
    pub pool: PgPool,
    /// Sipariş deposu.
    pub orders: OrderRepo,
    /// Öneri deposu.
    pub proposals: ProposalRepo,
    /// İlan deposu.
    pub listings: ListingRepo,
    /// API anahtarı deposu.
    pub api_keys: ApiKeyRepo,
    /// Ölü mektup deposu.
    pub dead_letters: DeadLetterRepo,
    /// Pazaryeri kimlik bilgisi deposu.
    pub credentials: CredentialsRepo,
    /// AI kullanım defteri.
    pub ai_usage: AiUsageRepo,
    /// Fiyat politikası (varsayılan; tenant bazlı yapılandırma sonra).
    pub guardrail: Guardrail,
    /// Marj koruma üreteci (varsayılan hedef marj).
    pub margin_protector: MarginProtector,
    /// LLM çalışma zamanı; yapılandırılmadıysa `None`.
    pub llm: Option<LlmRuntime>,
}

impl AppState {
    /// Havuzdan durum üretir; varsayılan politikalar geçerli sabitlerle kurulur.
    pub fn new(pool: PgPool) -> Result<Self, DomainError> {
        Ok(Self {
            orders: OrderRepo::new(pool.clone()),
            proposals: ProposalRepo::new(pool.clone()),
            listings: ListingRepo::new(pool.clone()),
            api_keys: ApiKeyRepo::new(pool.clone()),
            dead_letters: DeadLetterRepo::new(pool.clone()),
            credentials: CredentialsRepo::new(pool.clone()),
            ai_usage: AiUsageRepo::new(pool.clone()),
            // %5 minimum marj, üst fiyat sınırı yok, pencere başına %50 delta.
            guardrail: Guardrail::new(Decimal::new(5, 2), None, Decimal::new(50, 2))?,
            // Hedef marj %15.
            margin_protector: MarginProtector::new(Decimal::new(15, 2))?,
            llm: None,
            pool,
        })
    }
}
