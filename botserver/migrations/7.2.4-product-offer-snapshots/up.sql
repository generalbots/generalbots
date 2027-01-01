-- #4226. Each seller serializes publication with its draft and revision history.
CREATE TABLE IF NOT EXISTS product_offer_snapshots (
    seller_branch_id UUID PRIMARY KEY REFERENCES branches(id),
    payload JSONB NOT NULL CHECK (jsonb_typeof(payload) = 'object'),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
