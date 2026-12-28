-- #4778 — make Tax's fiscal document tables durable so sample data is present
-- before the first request (the runtime schema helper remains idempotent).

CREATE TABLE IF NOT EXISTS brazil_nfe (
    id UUID PRIMARY KEY,
    number TEXT NOT NULL,
    series TEXT NOT NULL DEFAULT '1',
    emitter_cnpj TEXT NOT NULL DEFAULT '',
    recipient_cnpj TEXT NOT NULL DEFAULT '',
    total NUMERIC(18,2) NOT NULL DEFAULT 0,
    status VARCHAR(30) NOT NULL DEFAULT 'pending',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    authorized_at TIMESTAMPTZ,
    branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'
);

CREATE TABLE IF NOT EXISTS brazil_nfse (
    id UUID PRIMARY KEY,
    number TEXT NOT NULL,
    service_code TEXT NOT NULL DEFAULT '',
    provider_cnpj TEXT NOT NULL DEFAULT '',
    total NUMERIC(18,2) NOT NULL DEFAULT 0,
    status VARCHAR(30) NOT NULL DEFAULT 'pending',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'
);

CREATE TABLE IF NOT EXISTS brazil_cte (
    id UUID PRIMARY KEY,
    number TEXT NOT NULL,
    sender_cnpj TEXT NOT NULL DEFAULT '',
    recipient_cnpj TEXT NOT NULL DEFAULT '',
    modality TEXT NOT NULL DEFAULT 'normal',
    total NUMERIC(18,2) NOT NULL DEFAULT 0,
    status VARCHAR(30) NOT NULL DEFAULT 'pending',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'
);

CREATE TABLE IF NOT EXISTS brazil_sped (
    id UUID PRIMARY KEY,
    period TEXT NOT NULL,
    kind TEXT NOT NULL DEFAULT 'fiscal',
    status VARCHAR(30) NOT NULL DEFAULT 'open',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'
);

CREATE INDEX IF NOT EXISTS idx_brazil_nfe_branch_created ON brazil_nfe(branch_id, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_brazil_nfse_branch_created ON brazil_nfse(branch_id, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_brazil_cte_branch_created ON brazil_cte(branch_id, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_brazil_sped_branch_created ON brazil_sped(branch_id, created_at DESC);
