-- #4384 payment posting: stable operation keys, audit of historical
-- duplicates and retry-safe manual/bank allocation evidence.
--
-- Existing payments, invoices and allocations are preserved. Historical
-- duplicate payment references are recorded in billing_payment_duplicate_audit
-- before the normalized reference uniqueness index is enabled; when legacy
-- duplicates exist the index is intentionally skipped and the posting service
-- still serializes/fails closed on the duplicate reference.
--
-- Rollback: run down.sql. It drops only the new posting/audit tables and the
-- normalized reference index; payments, invoices, allocations and reversals
-- remain intact.

CREATE TABLE IF NOT EXISTS billing_payment_operations (
    branch_id UUID NOT NULL,
    operation_key TEXT NOT NULL,
    payment_id UUID NOT NULL,
    allocation_id UUID,
    invoice_id UUID,
    request_fingerprint TEXT NOT NULL,
    actor TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (branch_id, operation_key)
);

CREATE INDEX IF NOT EXISTS idx_billing_payment_operations_payment
    ON billing_payment_operations (branch_id, payment_id);
CREATE INDEX IF NOT EXISTS idx_billing_payment_operations_invoice
    ON billing_payment_operations (branch_id, invoice_id);

CREATE TABLE IF NOT EXISTS billing_payment_duplicate_audit (
    branch_id UUID NOT NULL,
    duplicate_kind VARCHAR(40) NOT NULL,
    duplicate_key TEXT NOT NULL,
    row_ids TEXT NOT NULL,
    details TEXT,
    detected_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (branch_id, duplicate_kind, duplicate_key, row_ids)
);

INSERT INTO billing_payment_duplicate_audit
    (branch_id, duplicate_kind, duplicate_key, row_ids, details)
SELECT
    branch_id,
    'payment_reference',
    lower(btrim(payment_reference)),
    string_agg(id::text, ',' ORDER BY created_at, id),
    'historical duplicate billing_payments.payment_reference within branch'
FROM billing_payments
WHERE payment_reference IS NOT NULL AND btrim(payment_reference) <> ''
GROUP BY branch_id, lower(btrim(payment_reference))
HAVING COUNT(*) > 1
ON CONFLICT DO NOTHING;

INSERT INTO billing_payment_duplicate_audit
    (branch_id, duplicate_kind, duplicate_key, row_ids, details)
SELECT
    branch_id,
    'allocation_identity',
    allocation_identity,
    string_agg(id::text, ',' ORDER BY created_at, id),
    'historical duplicate allocation_identity within branch'
FROM billing_payment_allocations
GROUP BY branch_id, allocation_identity
HAVING COUNT(*) > 1
ON CONFLICT DO NOTHING;

INSERT INTO billing_payment_duplicate_audit
    (branch_id, duplicate_kind, duplicate_key, row_ids, details)
SELECT
    branch_id,
    'allocation_source',
    source_type || ':' || source_transaction_id,
    string_agg(id::text, ',' ORDER BY created_at, id),
    'historical duplicate allocation source within branch'
FROM billing_payment_allocations
WHERE source_transaction_id IS NOT NULL
GROUP BY branch_id, source_type, source_transaction_id
HAVING COUNT(*) > 1
ON CONFLICT DO NOTHING;

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1
        FROM billing_payment_duplicate_audit
        WHERE duplicate_kind = 'payment_reference'
    ) THEN
        CREATE UNIQUE INDEX IF NOT EXISTS uq_billing_payments_reference_normalized
            ON billing_payments (branch_id, lower(btrim(payment_reference)))
            WHERE payment_reference IS NOT NULL AND btrim(payment_reference) <> '';
    END IF;
END $$;

CREATE UNIQUE INDEX IF NOT EXISTS uq_billing_payment_allocations_identity
    ON billing_payment_allocations (branch_id, allocation_identity);
CREATE UNIQUE INDEX IF NOT EXISTS uq_billing_payment_allocations_source
    ON billing_payment_allocations (branch_id, source_type, source_transaction_id)
    WHERE source_transaction_id IS NOT NULL;
CREATE UNIQUE INDEX IF NOT EXISTS uq_billing_payment_allocations_payment
    ON billing_payment_allocations (payment_id);
CREATE UNIQUE INDEX IF NOT EXISTS uq_billing_payment_reversals_key
    ON billing_payment_reversals (branch_id, operation_key)
    WHERE operation_key IS NOT NULL;
