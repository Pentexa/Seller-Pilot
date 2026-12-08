-- İlanlar: satıcının pazaryerindeki ürünleri.
-- Onaylı fiyat yazımı, ilan kimliğinden barkoda bu tablo üzerinden çözülür.

CREATE TABLE listings (
    id UUID PRIMARY KEY,
    tenant_id UUID NOT NULL,
    marketplace TEXT NOT NULL,
    barcode TEXT NOT NULL,
    title TEXT NOT NULL,
    price NUMERIC(18, 4) NOT NULL,
    currency TEXT NOT NULL,
    quantity INTEGER NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT listings_tenant_marketplace_barcode_unique
        UNIQUE (tenant_id, marketplace, barcode),
    CONSTRAINT listings_price_non_negative CHECK (price >= 0),
    CONSTRAINT listings_quantity_non_negative CHECK (quantity >= 0)
);

CREATE INDEX listings_tenant_idx ON listings (tenant_id);
