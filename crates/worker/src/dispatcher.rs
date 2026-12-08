//! Outbox → yürütücü köprüsü.
//!
//! Kalıcı outbox'taki onaylanmış eylemleri sahiplenir, yürütücüye gönderir ve
//! sonucu geri yazar. Süreç çökerse kayıt kapatılmamış kalır ve yeniden
//! sahiplenilir (at-least-once) – bu yüzden pazaryeri işlemi idempotent olmalıdır.

use std::str::FromStr;

use rust_decimal::Decimal;
use sellerpilot_domain::{
    ApprovedProposal, Currency, DomainError, ListingId, Money, ProposalId, ProposedAction,
    TenantId, UserId,
};
use sellerpilot_executor::{ExecutionOutcome, ExecutorHandle};
use sellerpilot_store::{OutboxItem, OutboxRepo};
use uuid::Uuid;

/// Tek turun özeti.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DispatchReport {
    /// Başarıyla yürütülüp kapatılan kayıtlar.
    pub dispatched: usize,
    /// Başarısız olup beklemede bırakılan kayıtlar.
    pub failed: usize,
    /// Yürütücü kapandığı için işlenemeyen kayıtlar.
    pub skipped: usize,
}

/// Bir tur: bekleyenleri sahiplen, yürüt, sonucu işaretle.
pub async fn dispatch_once(
    outbox: &OutboxRepo,
    tenant: &TenantId,
    executor: &ExecutorHandle,
    batch_size: i64,
    max_attempts: i32,
) -> Result<DispatchReport, DomainError> {
    let items = outbox
        .claim_pending(tenant, batch_size, max_attempts)
        .await?;
    let mut report = DispatchReport::default();

    for item in items {
        let proposal = match proposal_from_outbox(&item, tenant) {
            Ok(proposal) => proposal,
            Err(error) => {
                outbox
                    .mark_failed(tenant, item.id, &error.to_string())
                    .await?;
                report.failed = report.failed.saturating_add(1);
                continue;
            }
        };

        let receipt = executor.submit_with_receipt(proposal).await?;
        match receipt.await {
            Ok(ExecutionOutcome::Succeeded) => {
                outbox.mark_dispatched(tenant, item.id).await?;
                report.dispatched = report.dispatched.saturating_add(1);
            }
            Ok(ExecutionOutcome::Failed { last_error, .. }) => {
                outbox.mark_failed(tenant, item.id, &last_error).await?;
                report.failed = report.failed.saturating_add(1);
            }
            Err(_) => {
                // Yürütücü kapandı: kayıt kapatılmadı, sonra yeniden denenir.
                report.skipped = report.skipped.saturating_add(1);
            }
        }
    }

    Ok(report)
}

/// Outbox payload'ını onaylı öneriye çevirir.
///
/// Payload yalnızca daha önce onaylanmış kayıtlardan üretildiği için
/// [`ApprovedProposal::rehydrate`] kullanılır; bu fonksiyon dış girdiyle çağrılmamalıdır.
fn proposal_from_outbox(
    item: &OutboxItem,
    tenant: &TenantId,
) -> Result<ApprovedProposal, DomainError> {
    if item.kind != "price_update" {
        return Err(DomainError::InvariantViolated("bilinmeyen eylem türü"));
    }

    let proposal_id = uuid_field(item, "proposal_id")?;
    let listing = uuid_field(item, "listing_id")?;
    let approved_by = uuid_field(item, "approved_by")?;

    let raw_amount = item
        .payload
        .get("amount")
        .and_then(|value| value.as_str())
        .ok_or(DomainError::MissingField("amount"))?;
    let amount = Decimal::from_str(raw_amount)
        .map_err(|_| DomainError::InvalidAmount(raw_amount.to_owned()))?;

    let raw_currency = item
        .payload
        .get("currency")
        .and_then(|value| value.as_str())
        .ok_or(DomainError::MissingField("currency"))?;
    let currency = Currency::from_code(raw_currency)
        .ok_or(DomainError::InvariantViolated("bilinmeyen para birimi"))?;

    let new_price = Money::new(amount, currency)?;

    Ok(ApprovedProposal::rehydrate(
        *tenant,
        ProposalId::from_uuid(proposal_id),
        ProposedAction::UpdatePrice {
            listing: ListingId::from_uuid(listing),
            new_price,
        },
        UserId::from_uuid(approved_by),
    ))
}

fn uuid_field(item: &OutboxItem, field: &'static str) -> Result<Uuid, DomainError> {
    let raw = item
        .payload
        .get(field)
        .and_then(|value| value.as_str())
        .ok_or(DomainError::MissingField(field))?;
    Uuid::parse_str(raw).map_err(|_| DomainError::MissingField(field))
}
