-- #3251 — organization units and membership for the goals hierarchy.
--
-- #3251 shipped the objective *level* (company/department/team/individual) and
-- the two unit ids as opaque UUIDs. Nothing defined those units, so a
-- department/team objective named an id the API could not resolve and there was
-- no way to say who leads a unit or who belongs to it. This migration adds the
-- two tables the remaining contract needs and alters no objective row:
--
--   okr_org_units          company → department → team, one parent chain per
--                          workspace. `kind` is constrained, the slug is unique
--                          per branch and a branch has at most one company root.
--   okr_org_unit_members   who is `lead` and who is `member` of a unit. The
--                          RBAC rules read the leads; visibility reads both.
--
-- The unit ids on `okr_objectives` stay plain UUIDs (no FK): arrow 6.9.25 was
-- applied before these rows could exist and an objective may legitimately keep
-- a historical unit id. The API refuses a write that names a unit outside the
-- workspace, and a unit delete is refused while objectives still reference it.
CREATE TABLE IF NOT EXISTS okr_org_units (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    org_id UUID NOT NULL,
    branch_id UUID NOT NULL,
    parent_id UUID REFERENCES okr_org_units (id) ON DELETE RESTRICT,
    kind VARCHAR(20) NOT NULL,
    name VARCHAR(255) NOT NULL,
    slug VARCHAR(80) NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT okr_org_units_kind_check
        CHECK (kind IN ('company', 'department', 'team')),
    CONSTRAINT okr_org_units_slug_check
        CHECK (slug ~ '^[a-z0-9]+(-[a-z0-9]+)*$'),
    CONSTRAINT okr_org_units_company_root_check
        CHECK (kind <> 'company' OR parent_id IS NULL)
);

-- One slug per workspace, one company root per workspace.
CREATE UNIQUE INDEX IF NOT EXISTS okr_org_units_slug_unique
    ON okr_org_units (branch_id, slug);
CREATE UNIQUE INDEX IF NOT EXISTS okr_org_units_company_unique
    ON okr_org_units (branch_id)
    WHERE kind = 'company';

-- The tree is read whole per workspace and walked parent → child and child →
-- parent, so both directions get an index.
CREATE INDEX IF NOT EXISTS idx_okr_org_units_parent
    ON okr_org_units (branch_id, parent_id);
CREATE INDEX IF NOT EXISTS idx_okr_org_units_org
    ON okr_org_units (org_id, branch_id, kind);

CREATE TABLE IF NOT EXISTS okr_org_unit_members (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    org_id UUID NOT NULL,
    branch_id UUID NOT NULL,
    unit_id UUID NOT NULL REFERENCES okr_org_units (id) ON DELETE CASCADE,
    user_id UUID NOT NULL,
    role VARCHAR(20) NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT okr_org_unit_members_role_check
        CHECK (role IN ('lead', 'member'))
);

-- One membership row per (unit, user); a user may lead one unit and belong to
-- another at the same time because the rows are distinct.
CREATE UNIQUE INDEX IF NOT EXISTS okr_org_unit_members_unique
    ON okr_org_unit_members (unit_id, user_id);
CREATE INDEX IF NOT EXISTS idx_okr_org_unit_members_user
    ON okr_org_unit_members (branch_id, user_id);
CREATE INDEX IF NOT EXISTS idx_okr_org_unit_members_unit
    ON okr_org_unit_members (unit_id, role);
