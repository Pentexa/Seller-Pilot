-- İlan birim maliyeti: satıcı girmişse marj hesapları için kullanılır.
ALTER TABLE listings ADD COLUMN cost NUMERIC(18, 4);

ALTER TABLE listings ADD CONSTRAINT listings_cost_non_negative
    CHECK (cost IS NULL OR cost >= 0);
