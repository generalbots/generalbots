-- #4384 rollback: removes the payment-operation idempotency table, duplicate
-- audit evidence and normalized reference index only. Confirmed payments,
-- invoices, allocations and linked reversals are preserved.

DROP INDEX IF EXISTS uq_billing_payments_reference_normalized;
DROP TABLE IF EXISTS billing_payment_duplicate_audit;
DROP TABLE IF EXISTS billing_payment_operations;
