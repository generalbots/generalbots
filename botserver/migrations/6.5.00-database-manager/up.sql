CREATE TABLE IF NOT EXISTS database_query_history (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    bot_id UUID NOT NULL REFERENCES bots(id) ON DELETE CASCADE,
    user_id UUID NOT NULL,
    query_text TEXT NOT NULL,
    is_mutation BOOLEAN NOT NULL DEFAULT FALSE,
    row_count BIGINT DEFAULT 0,
    duration_ms BIGINT DEFAULT 0,
    error_message TEXT,
    executed_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_db_query_history_user_id ON database_query_history(user_id);
CREATE INDEX IF NOT EXISTS idx_db_query_history_executed_at ON database_query_history(executed_at DESC);

CREATE TABLE IF NOT EXISTS database_saved_queries (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    bot_id UUID NOT NULL REFERENCES bots(id) ON DELETE CASCADE,
    user_id UUID NOT NULL,
    name VARCHAR(255) NOT NULL,
    query_text TEXT NOT NULL,
    description TEXT,
    is_shared BOOLEAN DEFAULT FALSE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- The consolidated 6.5.15.1 migration created these tables before the
-- per-bot scope was introduced. Add the scope columns idempotently so an
-- upgraded database follows the same path as a fresh database.
ALTER TABLE database_query_history ADD COLUMN IF NOT EXISTS bot_id UUID;
ALTER TABLE database_saved_queries ADD COLUMN IF NOT EXISTS bot_id UUID;

DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'database_query_history_bot_id_fkey') THEN
        ALTER TABLE database_query_history ADD CONSTRAINT database_query_history_bot_id_fkey
            FOREIGN KEY (bot_id) REFERENCES bots(id) ON DELETE CASCADE;
    END IF;
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'database_saved_queries_bot_id_fkey') THEN
        ALTER TABLE database_saved_queries ADD CONSTRAINT database_saved_queries_bot_id_fkey
            FOREIGN KEY (bot_id) REFERENCES bots(id) ON DELETE CASCADE;
    END IF;
END $$;

CREATE INDEX IF NOT EXISTS idx_db_query_history_bot_id ON database_query_history(bot_id);

CREATE INDEX IF NOT EXISTS idx_db_saved_queries_bot_id ON database_saved_queries(bot_id);
CREATE INDEX IF NOT EXISTS idx_db_saved_queries_user_id ON database_saved_queries(user_id);

CREATE OR REPLACE FUNCTION update_db_saved_queries_updated_at()
RETURNS TRIGGER AS $$
BEGIN
    NEW.updated_at = NOW();
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

DROP TRIGGER IF EXISTS trigger_db_saved_queries_updated_at ON database_saved_queries;
CREATE TRIGGER trigger_db_saved_queries_updated_at
    BEFORE UPDATE ON database_saved_queries
    FOR EACH ROW
    EXECUTE FUNCTION update_db_saved_queries_updated_at();
