-- Kanonik siparişler ve satırları.
-- Tüm parasal alanlar NUMERIC (AGENTS.md madde 2); zamanlar TIMESTAMPTZ (UTC).

CREATE TABLE orders (
    id UUID PRIMARY KEY,
    tenant_id UUID NOT NULL,
    marketplace TEXT NOT NULL,
    external_id TEXT NOT NULL,
    status TEXT NOT NULL,
    gross_total NUMERIC(18, 4) NOT NULL,
    total_discount NUMERIC(18, 4) NOT NULL,
    currency TEXT NOT NULL,
    ordered_at TIMESTAMPTZ NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT orders_tenant_marketplace_external_unique
        UNIQUE (tenant_id, marketplace, external_id),
    CONSTRAINT orders_gross_total_non_negative CHECK (gross_total >= 0),
    CONSTRAINT orders_total_discount_non_negative CHECK (total_discount >= 0)
);

CREATE INDEX orders_tenant_idx ON orders (tenant_id);

CREATE TABLE order_lines (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    order_id UUID NOT NULL REFERENCES orders (id) ON DELETE CASCADE,
    tenant_id UUID NOT NULL,
    external_line_id TEXT,
    barcode TEXT,
    quantity INTEGER NOT NULL CHECK (quantity > 0),
    line_total NUMERIC(18, 4) NOT NULL,
    discount NUMERIC(18, 4) NOT NULL,
    currency TEXT NOT NULL,
    CONSTRAINT order_lines_line_total_non_negative CHECK (line_total >= 0),
    CONSTRAINT order_lines_discount_non_negative CHECK (discount >= 0)
);

CREATE INDEX order_lines_order_idx ON order_lines (order_id);
CREATE INDEX order_lines_tenant_idx ON order_lines (tenant_id);
