//! Tip güvenli kimlikler: ham `Uuid` yerine Newtype.
//!
//! AGENTS.md madde 5: aynı tip iki parametrenin yanlışlıkla yer değiştirmesi
//! derleme zamanında imkânsız olmalı.

use std::fmt;

use uuid::Uuid;

macro_rules! id_newtype {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(Uuid);

        impl $name {
            /// Var olan bir UUID'den oluşturur (veritabanı/HTTP sınırında).
            #[must_use]
            pub const fn from_uuid(value: Uuid) -> Self {
                Self(value)
            }

            /// Yeni rastgele kimlik üretir.
            #[must_use]
            pub fn generate() -> Self {
                Self(Uuid::new_v4())
            }

            /// Altındaki ham UUID.
            #[must_use]
            pub const fn as_uuid(&self) -> Uuid {
                self.0
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}({})", stringify!($name), self.0)
            }
        }
    };
}

id_newtype!(
    /// Bir müşterinin (satıcının) izolasyon sınırı.
    /// Veri erişimi bu olmadan çalışmaz.
    TenantId
);
id_newtype!(
    /// Bir pazaryeri ilanı.
    ListingId
);
id_newtype!(
    /// Bir pazaryeri siparişi.
    OrderId
);
id_newtype!(
    /// Onay kuyruğundaki bir AI önerisi.
    ProposalId
);
id_newtype!(
    /// Panel kullanıcısı.
    UserId
);

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn roundtrip_preserves_uuid() {
        let raw = Uuid::new_v4();
        let tenant = TenantId::from_uuid(raw);
        assert_eq!(tenant.as_uuid(), raw);
    }

    #[test]
    fn generated_ids_are_unique() {
        assert_ne!(TenantId::generate(), TenantId::generate());
    }
}
