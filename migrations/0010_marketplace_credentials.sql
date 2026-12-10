-- Pazaryeri kimlik bilgileri (tenant başına).
-- UYARI: MVP'de düz metin; üretimde KMS/Vault ile şifrelenmelidir (AGENTS.md madde 9).

CREATE TABLE marketplace_credentials (
    id UUID PRIMARY KEY,
    tenant_id UUID NOT NULL,
    marketplace TEXT NOT NULL,
    seller_id BIGINT NOT NULL,
    api_key TEXT NOT NULL,
    api_secret TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT marketplace_credentials_tenant_marketplace_unique
        UNIQUE (tenant_id, marketplace),
    CONSTRAINT marketplace_credentials_seller_positive CHECK (seller_id > 0)
);
