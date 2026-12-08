-- AI maliyet defteri ve tenant kotaları.
-- Maliyet, kayan nokta yuvarlaması olmasın diye tam sayı mikro-USD (BIGINT) tutulur.

CREATE TABLE ai_usage (
    id UUID PRIMARY KEY,
    tenant_id UUID NOT NULL,
    job_kind TEXT NOT NULL,
    model TEXT NOT NULL,
    tokens_in BIGINT NOT NULL,
    tokens_out BIGINT NOT NULL,
    cost_micros BIGINT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ai_usage_tokens_non_negative CHECK (tokens_in >= 0 AND tokens_out >= 0),
    CONSTRAINT ai_usage_cost_non_negative CHECK (cost_micros >= 0)
);

CREATE INDEX ai_usage_tenant_time_idx ON ai_usage (tenant_id, created_at);

CREATE TABLE ai_quotas (
    tenant_id UUID PRIMARY KEY,
    monthly_limit_micros BIGINT NOT NULL,
    CONSTRAINT ai_quotas_limit_non_negative CHECK (monthly_limit_micros >= 0)
);
