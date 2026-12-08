-- Outbox: pazaryerine gidecek yazmaların kalıcı kuyruğu.
-- Yerel durum güncellemesi ile dış dünyaya yazma tek transaction değildir;
-- niyet önce buraya yazılır, gönderim ayrı adımda yapılır.

CREATE TABLE outbox (
    id UUID PRIMARY KEY,
    tenant_id UUID NOT NULL,
    aggregate_id UUID NOT NULL,
    kind TEXT NOT NULL,
    payload JSONB NOT NULL,
    attempts INTEGER NOT NULL DEFAULT 0,
    last_error TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    dispatched_at TIMESTAMPTZ
);

CREATE INDEX outbox_pending_idx ON outbox (tenant_id, created_at)
    WHERE dispatched_at IS NULL;
