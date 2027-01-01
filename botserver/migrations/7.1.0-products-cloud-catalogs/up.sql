CREATE TABLE products_cloud_catalogs (
    seller_branch_id UUID PRIMARY KEY REFERENCES branches(id) ON DELETE CASCADE,
    generation BIGINT NOT NULL CHECK (generation > 0),
    payload JSONB NOT NULL CHECK (jsonb_typeof(payload) = 'object')
);
