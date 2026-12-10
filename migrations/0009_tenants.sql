-- Tenant kayıt defteri: mağazaların kimlik ve ad kaydı.
-- Not: mevcut tablolardaki tenant_id kolonlarına ileride yabancı anahtar eklenecek.

CREATE TABLE tenants (
    id UUID PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    deactivated_at TIMESTAMPTZ
);
