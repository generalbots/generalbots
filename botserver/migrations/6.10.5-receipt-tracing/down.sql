-- #4390 rollback: removes only the receipt-trace audit table and guard.
-- Confirmed billing payments, invoices, allocations, reversals, credit review
-- decisions and existing ERP rows are intentionally preserved.

DROP TRIGGER IF EXISTS trg_billing_receipt_traces_append_only
    ON billing_receipt_traces;
DROP TABLE IF EXISTS billing_receipt_traces;
DROP FUNCTION IF EXISTS billing_receipt_traces_append_only();
