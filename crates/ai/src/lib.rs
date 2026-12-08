//! LLM soyutlaması, istem üretimi ve maliyet muhasebesi.
//!
//! Sağlayıcı bağımsızdır: gerçek sağlayıcı `LlmClient` implementasyonu olarak
//! sonra bağlanır. Maliyetler tam sayı **mikro-USD** ile hesaplanır (float yok).

pub mod budget;
pub mod client;
pub mod cost;
pub mod prompt;

pub use budget::{BudgetDecision, check_budget};
pub use client::{LlmClient, LlmRequest, LlmResponse, TokenUsage};
pub use cost::{MICROS_PER_USD, TokenPrice, cost_micros};
pub use prompt::{ListingPrompt, build_listing_optimization_prompt, parse_title_suggestion};
