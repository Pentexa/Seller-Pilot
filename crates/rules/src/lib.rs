//! Deterministik iş kuralları: AI'dan bağımsız, saf ve test edilebilir.

pub mod echo;
pub mod guardrail;
pub mod pricing;

pub use echo::{EchoSuppressor, Observation, PendingWrite};
pub use guardrail::{Guardrail, GuardrailDecision, PriceChange, RejectionReason};
pub use pricing::{MarginProtector, ProposalGenerator, floor_price};
