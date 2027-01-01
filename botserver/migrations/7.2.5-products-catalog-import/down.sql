-- Keep revisions available when rolling back to the snapshot reader.
INSERT INTO product_offer_snapshots (seller_branch_id, payload)
SELECT seller_branch_id, payload FROM products_cloud_catalogs
ON CONFLICT (seller_branch_id) DO UPDATE SET payload = EXCLUDED.payload, updated_at = now();
