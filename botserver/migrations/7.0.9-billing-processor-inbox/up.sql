-- Only verified, bounded provider identifiers. No event body, email or card data.
CREATE TABLE IF NOT EXISTS billing_processor_inbox (
    processor text NOT NULL,
    environment text NOT NULL,
    settlement_account text NOT NULL,
    event_id text NOT NULL,
    event_kind text NOT NULL,
    object_id text NOT NULL,
    state text NOT NULL CHECK (state IN ('received', 'applied', 'retryable', 'needs_review')),
    attempt_id uuid NOT NULL,
    attempts integer NOT NULL DEFAULT 1,
    received_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (processor, environment, settlement_account, event_id)
);
CREATE INDEX IF NOT EXISTS billing_processor_inbox_unresolved
    ON billing_processor_inbox (processor, environment, settlement_account, updated_at)
    WHERE state IN ('retryable', 'needs_review');
