CREATE TABLE IF NOT EXISTS ticket_resolution_attempts (
    ticket_id UUID NOT NULL REFERENCES support_tickets(id) ON DELETE CASCADE,
    id UUID NOT NULL,
    worksheet JSONB NOT NULL,
    source_title TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (ticket_id, id)
);
