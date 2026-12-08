//! Eylem yürütücü: onaylı önerileri sınırlı kanal üzerinden pazaryerine yazar.
//!
//! Güvenlik ağları (`AGENTS.md`):
//! - kapasitesi sabit kanal → backpressure, OOM yok (madde 7),
//! - jitter'lı üstel geri çekilme + sınırlı deneme → DLQ,
//! - devre kesici → arızalı pazaryerine sürekli vurmak yok,
//! - yürütücü yalnızca `ApprovedProposal` kabul eder → onaysız yazma derlenemez (madde 6).

mod breaker;
mod client;
mod worker;

pub use breaker::{BreakerState, CircuitBreaker};
pub use client::MarketplaceClient;
pub use worker::{DeadLetter, ExecutionOutcome, ExecutorConfig, ExecutorHandle, spawn_executor};
