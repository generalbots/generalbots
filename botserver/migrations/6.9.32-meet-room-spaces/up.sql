-- #3147 — Meet rooms as persistent spaces.
--
-- A room becomes a durable place with a slug, description, icon, visibility,
-- join policy, a default channel, an owner and settings. Existing columns
-- (`name`, `description`, `is_private`, `conversation_type`) keep working; the
-- new columns are additive so deployed clients never break.
--
-- `is_private` remains the legacy boolean. `visibility` is the authoritative
-- value and is kept in step with it by the store.

ALTER TABLE meet_conversations
    ADD COLUMN IF NOT EXISTS slug TEXT,
    ADD COLUMN IF NOT EXISTS icon TEXT,
    ADD COLUMN IF NOT EXISTS color TEXT,
    ADD COLUMN IF NOT EXISTS visibility TEXT NOT NULL DEFAULT 'public',
    ADD COLUMN IF NOT EXISTS join_policy TEXT NOT NULL DEFAULT 'open',
    ADD COLUMN IF NOT EXISTS default_channel TEXT NOT NULL DEFAULT 'general',
    ADD COLUMN IF NOT EXISTS owner_id UUID,
    ADD COLUMN IF NOT EXISTS archived_at TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS deleted_at TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS post_policy TEXT NOT NULL DEFAULT 'everyone',
    ADD COLUMN IF NOT EXISTS invite_policy TEXT NOT NULL DEFAULT 'moderator',
    ADD COLUMN IF NOT EXISTS channel_policy TEXT NOT NULL DEFAULT 'moderator',
    ADD COLUMN IF NOT EXISTS retention_days INTEGER,
    ADD COLUMN IF NOT EXISTS notification_default TEXT NOT NULL DEFAULT 'mentions';

-- Backfill from the legacy columns without guessing: a private row was
-- invite-only before this migration, and an existing owner membership names
-- the owner. Rows with no owner stay NULL until the next owner-bearing write.
UPDATE meet_conversations
SET visibility = 'private'
WHERE is_private = TRUE AND visibility <> 'private';

UPDATE meet_conversations c
SET owner_id = m.user_id
FROM meet_conversation_members m
WHERE m.conversation_id = c.id
  AND m.role = 'owner'
  AND m.status = 'active'
  AND c.owner_id IS NULL;

-- Stable, unique-ish slug for existing rooms. A short id suffix guarantees a
-- value even when two rooms share a name; new rooms use the collision-checked
-- value computed by the store.
UPDATE meet_conversations
SET slug = COALESCE(
        NULLIF(lower(regexp_replace(name, '[^A-Za-z0-9]+', '-', 'g')), ''),
        'room'
    ) || '-' || left(id::text, 8)
WHERE slug IS NULL OR slug = '';

CREATE INDEX IF NOT EXISTS idx_meet_conversations_slug
    ON meet_conversations (org_id, lower(slug));
CREATE INDEX IF NOT EXISTS idx_meet_conversations_discover
    ON meet_conversations (visibility, join_policy, archived_at);
CREATE INDEX IF NOT EXISTS idx_meet_conversations_name
    ON meet_conversations (org_id, lower(name));

-- Private rooms are not joinable by an open policy: request or invite only.
UPDATE meet_conversations
SET join_policy = 'request'
WHERE visibility = 'private' AND join_policy = 'open';

-- Settings value checks. Defaults above already satisfy them; the constraints
-- stop a future writer from storing a value the role matrix cannot interpret.
ALTER TABLE meet_conversations
    DROP CONSTRAINT IF EXISTS meet_conversations_visibility_check,
    DROP CONSTRAINT IF EXISTS meet_conversations_join_policy_check,
    DROP CONSTRAINT IF EXISTS meet_conversations_post_policy_check,
    DROP CONSTRAINT IF EXISTS meet_conversations_invite_policy_check,
    DROP CONSTRAINT IF EXISTS meet_conversations_channel_policy_check,
    DROP CONSTRAINT IF EXISTS meet_conversations_notification_default_check;

ALTER TABLE meet_conversations
    ADD CONSTRAINT meet_conversations_visibility_check
        CHECK (visibility IN ('public', 'private')),
    ADD CONSTRAINT meet_conversations_join_policy_check
        CHECK (join_policy IN ('open', 'request', 'invite')),
    ADD CONSTRAINT meet_conversations_post_policy_check
        CHECK (post_policy IN ('everyone', 'moderator')),
    ADD CONSTRAINT meet_conversations_invite_policy_check
        CHECK (invite_policy IN ('everyone', 'moderator')),
    ADD CONSTRAINT meet_conversations_channel_policy_check
        CHECK (channel_policy IN ('everyone', 'moderator')),
    ADD CONSTRAINT meet_conversations_notification_default_check
        CHECK (notification_default IN ('all', 'mentions', 'muted'));

-- A request to join a public/request room. One row per (room, user); a denied
-- request can be re-opened by asking again.
CREATE TABLE IF NOT EXISTS meet_room_join_requests (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    conversation_id UUID NOT NULL REFERENCES meet_conversations(id) ON DELETE CASCADE,
    user_id UUID NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending',
    message TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    decided_by UUID,
    decided_at TIMESTAMPTZ,
    CONSTRAINT meet_room_join_requests_status_check
        CHECK (status IN ('pending', 'approved', 'denied', 'cancelled')),
    UNIQUE (conversation_id, user_id)
);

CREATE INDEX IF NOT EXISTS idx_meet_room_join_requests_room
    ON meet_room_join_requests (conversation_id, status, created_at);

-- Invites are links and/or targeted at a user or a directory group. The raw
-- token is never stored: `token_hash` is SHA-256 hex. `uses`/`max_uses` make
-- single-use the default; `expires_at` bounds the link even when unused.
CREATE TABLE IF NOT EXISTS meet_room_invites (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    conversation_id UUID NOT NULL REFERENCES meet_conversations(id) ON DELETE CASCADE,
    token_hash TEXT NOT NULL UNIQUE,
    invite_type TEXT NOT NULL DEFAULT 'link',
    target_user_id UUID,
    target_group_id UUID,
    email TEXT,
    role TEXT NOT NULL DEFAULT 'member',
    created_by UUID NOT NULL,
    expires_at TIMESTAMPTZ,
    max_uses INTEGER,
    uses INTEGER NOT NULL DEFAULT 0,
    revoked_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT meet_room_invites_type_check
        CHECK (invite_type IN ('user', 'group', 'email', 'link')),
    CONSTRAINT meet_room_invites_role_check
        CHECK (role IN ('moderator', 'member', 'guest')),
    CONSTRAINT meet_room_invites_uses_check CHECK (uses >= 0),
    CONSTRAINT meet_room_invites_max_uses_check CHECK (max_uses IS NULL OR max_uses > 0)
);

CREATE INDEX IF NOT EXISTS idx_meet_room_invites_room
    ON meet_room_invites (conversation_id, revoked_at, expires_at);

-- Append-only membership/settings audit. `details` carries before/after values
-- for a role change or settings edit; it never carries message content.
CREATE TABLE IF NOT EXISTS meet_room_audit (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    conversation_id UUID NOT NULL REFERENCES meet_conversations(id) ON DELETE CASCADE,
    actor_id UUID,
    action TEXT NOT NULL,
    target_user_id UUID,
    details JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_meet_room_audit_room
    ON meet_room_audit (conversation_id, created_at DESC);
