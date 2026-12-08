ALTER TABLE vibe_projects
    ADD COLUMN IF NOT EXISTS limits JSONB NOT NULL DEFAULT '{"run_timeout_secs":600,"llm_cost_per_1m_tokens":0}';
