CREATE TABLE banking_statement_history (
    id uuid PRIMARY KEY,
    branch_id uuid NOT NULL,
    account_id uuid NOT NULL,
    period_start timestamptz NOT NULL,
    period_end timestamptz NOT NULL CHECK (period_end > period_start),
    currency text NOT NULL,
    source_reference text NOT NULL,
    attested_by uuid NOT NULL,
    attested_at timestamptz NOT NULL DEFAULT now(),
    opening numeric(18,4) NOT NULL,
    closing numeric(18,4) NOT NULL,
    posted_entries jsonb NOT NULL,
    UNIQUE (branch_id, account_id, period_start)
);

-- banking_statements is created by the Banking storage bootstrap. Older
-- records lack this link and keep their original values as legacy snapshots.
CREATE TABLE banking_statement_sources (
    statement_id uuid PRIMARY KEY,
    history_id uuid NOT NULL REFERENCES banking_statement_history (id) ON DELETE RESTRICT
);
