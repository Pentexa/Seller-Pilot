//! LLM soyutlaması, istem üretimi ve maliyet muhasebesi.
//!
//! Sağlayıcı bağımsızdır: gerçek sağlayıcı `LlmClient` implementasyonu olarak
//! sonra bağlanır. Maliyetler tam sayı **mikro-USD** ile hesaplanır (float yok).

pub mod budget;
pub mod client;
pub mod cost;
pub mod openai_compat;
pub mod prompt;

pub use budget::{BudgetDecision, check_budget};
pub use client::{DynLlmClient, LlmClient, LlmRequest, LlmResponse, TokenUsage};
pub use cost::{MICROS_PER_USD, TokenPrice, cost_micros};
pub use openai_compat::{OpenAiCompatClient, OpenAiCompatConfig};
pub use prompt::{
    ListingPrompt, PRICE_SYSTEM_PROMPT, build_listing_optimization_prompt,
    build_price_optimization_prompt, parse_price_suggestion, parse_title_suggestion,
};
