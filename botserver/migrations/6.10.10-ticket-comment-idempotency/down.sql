DROP INDEX IF EXISTS idx_ticket_comments_client_request;
ALTER TABLE ticket_comments
    DROP COLUMN IF EXISTS client_request_id;
