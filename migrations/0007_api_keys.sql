-- API anahtarları: tenant'ı kimlik doğrulayan bearer anahtarları.
-- Anahtar asla düz metin saklanmaz; yalnızca SHA-256 özeti tutulur.

CREATE TABLE api_keys (
    id UUID PRIMARY KEY,
    tenant_id UUID NOT NULL,
    key_hash TEXT NOT NULL UNIQUE,
    label TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    revoked_at TIMESTAMPTZ
);

CREATE INDEX api_keys_tenant_idx ON api_keys (tenant_id);
