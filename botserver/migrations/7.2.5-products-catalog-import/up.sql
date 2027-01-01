-- Bring forward seller snapshots from the parallel 7.2.4 release.
-- Refuse conflicting histories rather than discarding either seller's updates.
DO $$
BEGIN
    IF EXISTS (
        SELECT 1 FROM product_offer_snapshots s
        JOIN products_cloud_catalogs c USING (seller_branch_id)
        WHERE c.payload <> s.payload
    ) THEN
        RAISE EXCEPTION 'Conflicting seller catalog revisions, reconcile before migration';
    END IF;
END $$;
INSERT INTO products_cloud_catalogs (seller_branch_id, generation, payload)
SELECT seller_branch_id, 1, payload FROM product_offer_snapshots
ON CONFLICT (seller_branch_id) DO NOTHING;
