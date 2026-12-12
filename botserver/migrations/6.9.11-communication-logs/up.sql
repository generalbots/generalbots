-- #3083 — the chat e-mail keyword records every outbound message in
-- communication_logs, but no migration ever created the table: the insert was
-- silently dropped (a warning in the log) and the XRM/billing activity had no
-- row to point at. Idempotent so it can be applied to an existing database.
CREATE TABLE IF NOT EXISTS communication_logs (
    id text PRIMARY KEY,
    user_id uuid,
    bot_id uuid,
    message_id text NOT NULL,
    recipient text NOT NULL,
    subject text NOT NULL,
    status text NOT NULL,
    timestamp timestamptz NOT NULL DEFAULT now(),
    type text NOT NULL DEFAULT 'email'
);

CREATE INDEX IF NOT EXISTS idx_communication_logs_user_time
    ON communication_logs (user_id, timestamp DESC);
CREATE INDEX IF NOT EXISTS idx_communication_logs_bot_time
    ON communication_logs (bot_id, timestamp DESC);
CREATE INDEX IF NOT EXISTS idx_communication_logs_message
    ON communication_logs (message_id);
