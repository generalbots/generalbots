-- #1441 C4 — `xrm_accounts.annual_revenue` must match the diesel models.
--
-- `6.0.7-01-people` created the column as DECIMAL(15,2) while the consolidated
-- schema (`6.5.15.1-consolidated`) and both diesel models that read it
-- (`botxrm`, `botemail`) declare DOUBLE PRECISION — the same drift the
-- pipeline went through, which is why `xrm_leads_compat` /
-- `xrm_opportunities_compat` views exist for the other money columns.
--
-- Effect before this migration: any account row with a revenue failed to
-- deserialize ("Received more than 8 bytes while decoding an f64"), so
-- `GET /api/xrm/accounts` returned 500 and the Accounts grid rendered empty.
-- `xrm_deals.value` is already double precision, so the account revenue is cast
-- to match it.
--
-- `marketing_campaigns.budget` is deliberately NOT touched: `botmarketing`
-- models it as NUMERIC/BigDecimal (the correct type for money) while
-- `botxrm` reads it as float8 — the XRM grid therefore casts in SQL
-- (`budget::float8`) instead of changing the column for everyone.
ALTER TABLE xrm_accounts
    ALTER COLUMN annual_revenue TYPE double precision
    USING annual_revenue::double precision;
