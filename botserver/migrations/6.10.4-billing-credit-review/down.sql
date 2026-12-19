-- #4389 rollback: removes reviewer-decision and discrepancy records only.
-- Confirmed billing payments, invoices, allocations (billing_payment_allocations)
-- and reversals (billing_payment_reversals) are intentionally preserved so
-- existing financial history stays auditable.

DROP TABLE IF EXISTS billing_credit_discrepancies;
DROP TABLE IF EXISTS billing_credit_reviews;
