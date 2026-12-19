-- #4427 — a ticket reply retry must not create a second comment.
--
-- The UI keeps one logical send's client_request_id across retries. The
-- server stores it with the comment and serializes replies on the locked
-- ticket row, so a post-commit lost response re-submitted with the same key
-- returns the committed comment instead of inserting another one.
ALTER TABLE ticket_comments
    ADD COLUMN IF NOT EXISTS client_request_id TEXT;

CREATE UNIQUE INDEX IF NOT EXISTS idx_ticket_comments_client_request
    ON ticket_comments (ticket_id, client_request_id)
    WHERE client_request_id IS NOT NULL AND client_request_id <> '';
