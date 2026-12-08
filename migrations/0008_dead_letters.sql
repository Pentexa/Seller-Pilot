-- Ölü mektuplar: yeniden denenemeyen veya denemeleri tükenen eylemler.
-- Log ile yetinmek yerine kalıcı kayıt tutulur; operasyon bunları inceleyebilir.

CREATE TABLE dead_letters (
    id UUID PRIMARY KEY,
    tenant_id UUID NOT NULL,
    proposal_id UUID NOT NULL,
    attempts INTEGER NOT NULL,
    last_error TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT dead_letters_attempts_positive CHECK (attempts > 0)
);

CREATE INDEX dead_letters_tenant_idx ON dead_letters (tenant_id, created_at);
