//! Onay akışı: geçersiz durumlar derleme zamanında imkânsız.
//!
//! Bir AI önerisi [`DraftProposal`] olarak doğar; yalnızca insan onayından
//! ([`DraftProposal::approve`]) sonra [`ApprovedProposal`]'a dönüşür ve eylem
//! yürütücüsü yalnızca `ApprovedProposal` kabul eder.

use crate::{ListingId, Money, ProposalId, TenantId, UserId};

/// Önerilen eylem.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProposedAction {
    /// İlan fiyatını güncelle.
    UpdatePrice {
        /// Hangi ilan.
        listing: ListingId,
        /// Yeni fiyat (guardrail'den geçmiş olmalı).
        new_price: Money,
    },
    /// İlan başlığını güncelle.
    UpdateTitle {
        /// Hangi ilan.
        listing: ListingId,
        /// Yeni başlık.
        title: String,
    },
}

/// Önerinin yaşam döngüsü.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProposalStatus {
    /// Karar bekliyor.
    Draft,
    /// Onaylandı; yürütme niyeti outbox'a yazılır.
    Approved,
    /// Reddedildi.
    Rejected,
}

impl ProposalStatus {
    /// Kanonik kod (DB'de saklanan metin).
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Approved => "approved",
            Self::Rejected => "rejected",
        }
    }

    /// Koddan durum; bilinmeyen kod `None`.
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "draft" => Some(Self::Draft),
            "approved" => Some(Self::Approved),
            "rejected" => Some(Self::Rejected),
            _ => None,
        }
    }
}

/// Henüz onaylanmamış öneri. Eylem yürütücüsüne verilemez.
#[derive(Clone, Debug)]
pub struct DraftProposal {
    id: ProposalId,
    tenant: TenantId,
    action: ProposedAction,
}

impl DraftProposal {
    /// Yeni taslak üretir.
    #[must_use]
    pub fn new(tenant: TenantId, action: ProposedAction) -> Self {
        Self {
            id: ProposalId::generate(),
            tenant,
            action,
        }
    }

    /// Öneri kimliği.
    #[must_use]
    pub fn id(&self) -> ProposalId {
        self.id
    }

    /// İzolasyon sınırı.
    #[must_use]
    pub fn tenant(&self) -> TenantId {
        self.tenant
    }

    /// Önerilen eylem.
    #[must_use]
    pub fn action(&self) -> &ProposedAction {
        &self.action
    }

    /// İnsan onayıyla kalıcı durum geçişi: taslak tüketilir, onaylı doğar.
    ///
    /// # Örnek
    ///
    /// ```
    /// use sellerpilot_domain::{
    ///     Currency, DraftProposal, ListingId, Money, ProposedAction, TenantId, UserId,
    /// };
    ///
    /// let draft = DraftProposal::new(TenantId::generate(), ProposedAction::UpdatePrice {
    ///     listing: ListingId::generate(),
    ///     new_price: Money::zero(Currency::Try),
    /// });
    /// let approved = draft.approve(UserId::generate());
    /// assert!(approved.approved_by().as_uuid().get_version_num() > 0);
    /// ```
    #[must_use]
    pub fn approve(self, by: UserId) -> ApprovedProposal {
        ApprovedProposal {
            id: self.id,
            tenant: self.tenant,
            action: self.action,
            approved_by: by,
        }
    }
}

/// Onaylanmış öneri. Eylem yürütücüsünün kabul ettiği tek tip.
///
/// # Örnek: yalnızca onaylı öneri yürütülebilir
///
/// ```
/// use sellerpilot_domain::{
///     ApprovedProposal, Currency, DraftProposal, ListingId, Money, ProposedAction,
///     TenantId, UserId,
/// };
///
/// fn execute(proposal: ApprovedProposal) -> ProposedAction {
///     proposal.action().clone()
/// }
///
/// let draft = DraftProposal::new(TenantId::generate(), ProposedAction::UpdatePrice {
///     listing: ListingId::generate(),
///     new_price: Money::zero(Currency::Try),
/// });
/// let approved = draft.approve(UserId::generate());
/// let _action = execute(approved);
/// ```
///
/// Onaysız öneri aynı fonksiyona geçirilemez; bu kod derlenmez:
///
/// ```compile_fail,E0308
/// use sellerpilot_domain::{
///     ApprovedProposal, Currency, DraftProposal, ListingId, Money, ProposedAction,
///     TenantId,
/// };
///
/// fn execute(_proposal: ApprovedProposal) {}
///
/// let draft = DraftProposal::new(TenantId::generate(), ProposedAction::UpdatePrice {
///     listing: ListingId::generate(),
///     new_price: Money::zero(Currency::Try),
/// });
/// execute(draft); // DraftProposal, ApprovedProposal beklenen yere verilemez
/// ```
#[derive(Clone, Debug)]
pub struct ApprovedProposal {
    id: ProposalId,
    tenant: TenantId,
    action: ProposedAction,
    approved_by: UserId,
}

impl ApprovedProposal {
    /// Öneri kimliği (taslakla aynıdır).
    #[must_use]
    pub fn id(&self) -> ProposalId {
        self.id
    }

    /// İzolasyon sınırı (onaylanan öneri kendi tenant'ında yürütülür).
    #[must_use]
    pub fn tenant(&self) -> TenantId {
        self.tenant
    }

    /// Onaylanan eylem.
    #[must_use]
    pub fn action(&self) -> &ProposedAction {
        &self.action
    }

    /// Onaylayan kullanıcı.
    #[must_use]
    pub fn approved_by(&self) -> UserId {
        self.approved_by
    }

    /// Kalıcı, onaylanmış bir kayıttan yeniden yükler.
    ///
    /// # Güvenlik
    /// Yalnızca daha önce [`DraftProposal::approve`] ile onaylanıp kalıcı hâle
    /// gelmiş kayıtlar için kullanılmalıdır; dış girdiyle asla çağrılmamalıdır.
    /// Kalıcı kayıt sınırında tip sistemi bu ayrımı garanti edemez; bu yüzden
    /// güvenilir depolama katmanı dışında kimse çağırmamalıdır.
    #[must_use]
    pub fn rehydrate(
        tenant: TenantId,
        id: ProposalId,
        action: ProposedAction,
        approved_by: UserId,
    ) -> Self {
        Self {
            id,
            tenant,
            action,
            approved_by,
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::Currency;

    fn draft() -> DraftProposal {
        DraftProposal::new(
            TenantId::generate(),
            ProposedAction::UpdatePrice {
                listing: ListingId::generate(),
                new_price: Money::zero(Currency::Try),
            },
        )
    }

    #[test]
    fn approval_preserves_identity_and_action() {
        let draft = draft();
        let id = draft.id();
        let action = draft.action().clone();
        let approved = draft.approve(UserId::generate());
        assert_eq!(approved.id(), id);
        assert_eq!(approved.action(), &action);
    }
}
