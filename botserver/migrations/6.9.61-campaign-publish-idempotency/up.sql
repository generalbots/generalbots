-- #3363 — campaign publish idempotency.
--
-- A client-generated key claims one logical fan-out: the first request inserts
-- the claim and publishes, and a retry with the same key returns the stored
-- result instead of sending again. Two different keys stay two publishes.
CREATE TABLE IF NOT EXISTS marketing_publish_keys (
    id              uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    campaign_id     uuid NOT NULL REFERENCES marketing_campaigns(id) ON DELETE CASCADE,
    idempotency_key varchar(200) NOT NULL,
    result          jsonb,
    created_at      timestamptz NOT NULL DEFAULT now(),
    completed_at    timestamptz,
    UNIQUE (campaign_id, idempotency_key)
);
