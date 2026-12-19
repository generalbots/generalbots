-- #4425 — distinguish an audit-only note from a committed routed transfer.
ALTER TABLE attendant_transfers
    ADD COLUMN IF NOT EXISTS audit_only BOOLEAN NOT NULL DEFAULT FALSE;
