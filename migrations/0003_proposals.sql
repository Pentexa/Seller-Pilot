-- Öneriler: AI/panel tarafından üretilen, insan onayından geçen eylemler.
-- Onay, aynı transaction içinde outbox'a yürütme niyeti yazar.

CREATE TABLE proposals (
    id UUID PRIMARY KEY,
    tenant_id UUID NOT NULL,
    listing_id UUID NOT NULL,
    proposed_price NUMERIC(18, 4) NOT NULL,
    currency TEXT NOT NULL,
    status TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    decided_at TIMESTAMPTZ,
    decided_by UUID,
    CONSTRAINT proposals_status_check CHECK (status IN ('draft', 'approved', 'rejected')),
    CONSTRAINT proposals_price_non_negative CHECK (proposed_price >= 0),
    -- Taslak kararsızdır; taslak olmayan her durum karar alanlarıyla tutarlı olmalı.
    CONSTRAINT proposals_decision_consistency
        CHECK ((status = 'draft') = (decided_at IS NULL AND decided_by IS NULL))
);

CREATE INDEX proposals_tenant_status_idx ON proposals (tenant_id, status, created_at);
