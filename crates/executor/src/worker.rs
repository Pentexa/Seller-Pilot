//! Sınırlı kanal + yeniden deneme + DLQ + hız sınırı + devre kesici ile yürütücü.
//!
//! Akış: `submit` → sınırlı kuyruk → tek worker → pazaryeri istemcisi.
//! Kuyruk dolduğunda `submit` bekler (backpressure); başarısız eylemler
//! sınırlı denemeden sonra DLQ'ya düşer.

use std::num::NonZeroU32;
use std::time::Duration;

use backoff::ExponentialBackoffBuilder;
use backoff::backoff::Backoff;
use governor::{DefaultDirectRateLimiter, Quota, RateLimiter};
use sellerpilot_domain::{ApprovedProposal, DomainError};
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;
use tokio::time::Instant;

use crate::breaker::CircuitBreaker;
use crate::client::MarketplaceClient;

/// Yürütücü yapılandırması. Yalnızca [`ExecutorConfig::new`] ile doğrulanmış kurulur.
#[derive(Clone, Debug)]
pub struct ExecutorConfig {
    capacity: usize,
    max_attempts: NonZeroU32,
    rate_per_second: NonZeroU32,
    breaker_threshold: NonZeroU32,
    breaker_cooldown: Duration,
    initial_backoff: Duration,
    max_backoff: Duration,
}

impl ExecutorConfig {
    /// Tüm alanları doğrular.
    pub fn new(
        capacity: usize,
        max_attempts: NonZeroU32,
        rate_per_second: NonZeroU32,
        breaker_threshold: NonZeroU32,
        breaker_cooldown: Duration,
        initial_backoff: Duration,
        max_backoff: Duration,
    ) -> Result<Self, DomainError> {
        if capacity == 0 {
            return Err(DomainError::InvariantViolated("capacity pozitif olmalı"));
        }
        if initial_backoff.is_zero() {
            return Err(DomainError::InvariantViolated(
                "initial_backoff pozitif olmalı",
            ));
        }
        if max_backoff < initial_backoff {
            return Err(DomainError::InvariantViolated(
                "max_backoff >= initial_backoff olmalı",
            ));
        }
        if breaker_cooldown.is_zero() {
            return Err(DomainError::InvariantViolated(
                "breaker_cooldown pozitif olmalı",
            ));
        }
        Ok(Self {
            capacity,
            max_attempts,
            rate_per_second,
            breaker_threshold,
            breaker_cooldown,
            initial_backoff,
            max_backoff,
        })
    }
}

/// Yürütme sonucu; makbuz isteyen çağırana döner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExecutionOutcome {
    /// Pazaryeri eylemi kabul etti.
    Succeeded,
    /// Kalıcı hata veya denemeler tükendi; DLQ'ya da yazıldı.
    Failed {
        /// Yapılan deneme sayısı.
        attempts: u32,
        /// Son hata mesajı.
        last_error: String,
    },
}

/// Kuyruktaki iş: öneri + isteğe bağlı sonuç makbuzu.
struct Job {
    proposal: ApprovedProposal,
    receipt: Option<oneshot::Sender<ExecutionOutcome>>,
}

/// Yürütücüye iş göndermek için tutamaç.
#[derive(Clone, Debug)]
pub struct ExecutorHandle {
    sender: mpsc::Sender<Job>,
}

impl ExecutorHandle {
    /// Kuyruk doluysa bekler (backpressure). Yürütücü kapandıysa hata döner.
    pub async fn submit(&self, proposal: ApprovedProposal) -> Result<(), DomainError> {
        self.send(Job {
            proposal,
            receipt: None,
        })
        .await
    }

    /// Gönderir ve yürütme sonucunu almak için makbuz döner.
    pub async fn submit_with_receipt(
        &self,
        proposal: ApprovedProposal,
    ) -> Result<oneshot::Receiver<ExecutionOutcome>, DomainError> {
        let (receipt, outcome) = oneshot::channel();
        self.send(Job {
            proposal,
            receipt: Some(receipt),
        })
        .await?;
        Ok(outcome)
    }

    async fn send(&self, job: Job) -> Result<(), DomainError> {
        self.sender
            .send(job)
            .await
            .map_err(|_| DomainError::InvariantViolated("yürütücü kapalı"))
    }
}

/// Yeniden denenemeyen veya denemeleri tükenen eylem.
#[derive(Debug)]
pub struct DeadLetter {
    /// Yürütülemeyen öneri.
    pub proposal: ApprovedProposal,
    /// Yapılan deneme sayısı.
    pub attempts: u32,
    /// Son hata mesajı.
    pub last_error: String,
}

/// Yürütücüyü başlatır: (gönderici tutamacı, DLQ alıcısı, worker görevi).
///
/// Bir Tokio runtime'ı içinde çağrılmalıdır.
pub fn spawn_executor<C>(
    client: C,
    config: ExecutorConfig,
) -> (ExecutorHandle, mpsc::Receiver<DeadLetter>, JoinHandle<()>)
where
    C: MarketplaceClient + 'static,
{
    let (sender, mut receiver) = mpsc::channel::<Job>(config.capacity);
    let (dead_sender, dead_receiver) = mpsc::channel(config.capacity);

    let join = tokio::spawn(async move {
        let limiter = RateLimiter::direct(Quota::per_second(config.rate_per_second));
        let mut breaker = CircuitBreaker::new(config.breaker_threshold, config.breaker_cooldown);

        while let Some(job) = receiver.recv().await {
            let outcome = process(
                &client,
                &limiter,
                &mut breaker,
                &dead_sender,
                job.proposal,
                &config,
            )
            .await;
            if let Some(receipt) = job.receipt {
                let _ = receipt.send(outcome);
            }
        }
    });

    (ExecutorHandle { sender }, dead_receiver, join)
}

async fn process<C>(
    client: &C,
    limiter: &DefaultDirectRateLimiter,
    breaker: &mut CircuitBreaker,
    dead_letters: &mpsc::Sender<DeadLetter>,
    proposal: ApprovedProposal,
    config: &ExecutorConfig,
) -> ExecutionOutcome
where
    C: MarketplaceClient,
{
    let mut backoff = ExponentialBackoffBuilder::new()
        .with_initial_interval(config.initial_backoff)
        .with_max_interval(config.max_backoff)
        .with_multiplier(2.0)
        .with_randomization_factor(0.5)
        .build();

    let mut attempts: u32 = 0;

    loop {
        // Devre açıksa soğuma süresi boyunca bekle.
        while !breaker.allow(Instant::now()) {
            tokio::time::sleep(config.breaker_cooldown).await;
        }

        attempts = attempts.saturating_add(1);
        limiter.until_ready().await;

        match client.execute(&proposal).await {
            Ok(()) => {
                breaker.record_success();
                return ExecutionOutcome::Succeeded;
            }
            Err(error) => {
                let last_error = error.to_string();
                let transient = matches!(&error, DomainError::MarketplaceTransient(_));
                if transient {
                    breaker.record_failure(Instant::now());
                }

                let can_retry = transient && attempts < config.max_attempts.get();
                let delay = if can_retry {
                    backoff.next_backoff()
                } else {
                    None
                };

                match delay {
                    Some(delay) => tokio::time::sleep(delay).await,
                    None => {
                        // DLQ da sınırlıdır: tüketici yavaşsa burada da backpressure vardır.
                        let _ = dead_letters
                            .send(DeadLetter {
                                proposal,
                                attempts,
                                last_error: last_error.clone(),
                            })
                            .await;
                        return ExecutionOutcome::Failed {
                            attempts,
                            last_error,
                        };
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use std::collections::VecDeque;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::{Arc, Mutex};

    use sellerpilot_domain::{
        ApprovedProposal, Currency, DomainError, DraftProposal, ListingId, Money, ProposedAction,
        TenantId, UserId,
    };

    use super::*;

    struct MockClient {
        results: Arc<Mutex<VecDeque<Result<(), DomainError>>>>,
        calls: Arc<AtomicU32>,
        delay: Duration,
    }

    impl MockClient {
        fn new(results: Vec<Result<(), DomainError>>) -> Self {
            Self {
                results: Arc::new(Mutex::new(results.into())),
                calls: Arc::new(AtomicU32::new(0)),
                delay: Duration::ZERO,
            }
        }

        fn with_delay(mut self, delay: Duration) -> Self {
            self.delay = delay;
            self
        }

        fn calls(&self) -> Arc<AtomicU32> {
            Arc::clone(&self.calls)
        }

        fn call_count(handle: &Arc<AtomicU32>) -> u32 {
            handle.load(Ordering::SeqCst)
        }
    }

    impl MarketplaceClient for MockClient {
        async fn execute(&self, _proposal: &ApprovedProposal) -> Result<(), DomainError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            if !self.delay.is_zero() {
                tokio::time::sleep(self.delay).await;
            }
            self.results
                .lock()
                .expect("test kilidi")
                .pop_front()
                .unwrap_or(Ok(()))
        }
    }

    fn config(capacity: usize, max_attempts: u32) -> ExecutorConfig {
        ExecutorConfig::new(
            capacity,
            NonZeroU32::new(max_attempts).unwrap(),
            NonZeroU32::new(1000).unwrap(),
            NonZeroU32::new(5).unwrap(),
            Duration::from_secs(30),
            Duration::from_millis(10),
            Duration::from_secs(1),
        )
        .unwrap()
    }

    fn proposal() -> ApprovedProposal {
        DraftProposal::new(
            TenantId::generate(),
            ProposedAction::UpdatePrice {
                listing: ListingId::generate(),
                new_price: Money::zero(Currency::Try),
            },
        )
        .approve(UserId::generate())
    }

    #[test]
    fn config_validation() {
        let attempt = NonZeroU32::new(1).unwrap();
        assert!(
            ExecutorConfig::new(
                0,
                attempt,
                attempt,
                attempt,
                Duration::from_secs(1),
                Duration::from_millis(1),
                Duration::from_secs(1)
            )
            .is_err()
        );
        assert!(
            ExecutorConfig::new(
                1,
                attempt,
                attempt,
                attempt,
                Duration::from_secs(1),
                Duration::ZERO,
                Duration::from_secs(1)
            )
            .is_err()
        );
    }

    #[tokio::test(start_paused = true)]
    async fn successful_action_is_executed_once() {
        let client = MockClient::new(vec![Ok(())]);
        let calls = client.calls();
        let (handle, mut dead, join) = spawn_executor(client, config(4, 5));

        handle.submit(proposal()).await.unwrap();
        drop(handle);
        join.await.unwrap();

        assert_eq!(MockClient::call_count(&calls), 1);
        assert!(dead.recv().await.is_none());
    }

    #[tokio::test(start_paused = true)]
    async fn transient_failure_is_retried_then_succeeds() {
        let client = MockClient::new(vec![
            Err(DomainError::MarketplaceTransient("503".into())),
            Err(DomainError::MarketplaceTransient("429".into())),
            Ok(()),
        ]);
        let calls = client.calls();
        let (handle, mut dead, join) = spawn_executor(client, config(4, 5));

        handle.submit(proposal()).await.unwrap();
        drop(handle);
        join.await.unwrap();

        assert_eq!(MockClient::call_count(&calls), 3);
        assert!(dead.recv().await.is_none());
    }

    #[tokio::test(start_paused = true)]
    async fn permanent_failure_goes_to_dead_letter_without_retry() {
        let client = MockClient::new(vec![Err(DomainError::MarketplacePermanent("400".into()))]);
        let calls = client.calls();
        let (handle, mut dead, join) = spawn_executor(client, config(4, 5));

        handle.submit(proposal()).await.unwrap();
        drop(handle);
        join.await.unwrap();

        assert_eq!(MockClient::call_count(&calls), 1);
        let letter = dead.recv().await.expect("DLQ'da bir kayıt var");
        assert_eq!(letter.attempts, 1);
        assert!(letter.last_error.contains("400"));
    }

    #[tokio::test(start_paused = true)]
    async fn exhausted_retries_go_to_dead_letter() {
        let client = MockClient::new(vec![
            Err(DomainError::MarketplaceTransient("500".into())),
            Err(DomainError::MarketplaceTransient("500".into())),
            Err(DomainError::MarketplaceTransient("500".into())),
        ]);
        let calls = client.calls();
        let (handle, mut dead, join) = spawn_executor(client, config(4, 3));

        handle.submit(proposal()).await.unwrap();
        drop(handle);
        join.await.unwrap();

        assert_eq!(MockClient::call_count(&calls), 3);
        let letter = dead.recv().await.expect("DLQ'da bir kayıt var");
        assert_eq!(letter.attempts, 3);
    }

    #[tokio::test(start_paused = true)]
    async fn submit_applies_backpressure_when_channel_is_full() {
        let client = MockClient::new(vec![Ok(())]).with_delay(Duration::from_secs(3600));
        let (handle, _dead, _join) = spawn_executor(client, config(1, 5));

        // Worker ilk işi alır ve uzun uykuya girer; kanal kapasitesi 1.
        handle.submit(proposal()).await.unwrap();
        handle.submit(proposal()).await.unwrap();

        let third =
            tokio::time::timeout(Duration::from_millis(10), handle.submit(proposal())).await;
        assert!(third.is_err(), "kanal dolu: gönderim beklemeliydi");
    }

    #[tokio::test(start_paused = true)]
    async fn receipt_reports_outcome() {
        let client = MockClient::new(vec![
            Err(DomainError::MarketplacePermanent("400".into())),
            Ok(()),
        ]);
        let (handle, mut dead, join) = spawn_executor(client, config(4, 5));

        let receipt = handle.submit_with_receipt(proposal()).await.unwrap();
        let outcome = receipt.await.unwrap();
        assert!(matches!(
            outcome,
            ExecutionOutcome::Failed { attempts: 1, .. }
        ));

        let receipt = handle.submit_with_receipt(proposal()).await.unwrap();
        assert_eq!(receipt.await.unwrap(), ExecutionOutcome::Succeeded);

        drop(handle);
        join.await.unwrap();
        assert!(dead.recv().await.is_some());
    }
}
