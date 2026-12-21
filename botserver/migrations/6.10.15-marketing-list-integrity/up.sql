-- #4641/#4642 — marketing list integrity.
-- Membership is a single model: `marketing_contacts` is one canonical row per
-- (branch, normalized e-mail), `marketing_list_contacts` is the only list
-- membership source, and counters/list deletion stay consistent.

-- 1. Merge any remaining duplicate contacts by (branch_id, lower(btrim(email))).
DO $$
DECLARE
    grp RECORD;
    keeper UUID;
    dup_ids UUID[];
BEGIN
    IF to_regclass('public.marketing_contacts') IS NULL THEN
        RETURN;
    END IF;
    FOR grp IN
        SELECT branch_id,
               lower(btrim(email)) AS normalized_email,
               array_agg(id ORDER BY created_at, id) AS ids
        FROM marketing_contacts
        GROUP BY branch_id, lower(btrim(email))
        HAVING count(*) > 1
    LOOP
        keeper := grp.ids[1];
        dup_ids := grp.ids[2:array_length(grp.ids, 1)];
        IF to_regclass('public.marketing_list_contacts') IS NOT NULL THEN
            INSERT INTO marketing_list_contacts (list_id, contact_id, added_at)
            SELECT list_id, keeper, coalesce(added_at, NOW())
            FROM marketing_list_contacts
            WHERE contact_id = ANY(dup_ids)
            ON CONFLICT DO NOTHING;
            DELETE FROM marketing_list_contacts WHERE contact_id = ANY(dup_ids);
        END IF;
        IF to_regclass('public.marketing_recipients') IS NOT NULL THEN
            UPDATE marketing_recipients
            SET contact_id = keeper
            WHERE contact_id = ANY(dup_ids);
        END IF;
        UPDATE marketing_contacts
        SET email = grp.normalized_email,
            updated_at = NOW()
        WHERE id = keeper AND email <> grp.normalized_email;
        DELETE FROM marketing_contacts WHERE id = ANY(dup_ids);
    END LOOP;
END $$;

-- 2. Drop the legacy per-list uniqueness rule; identity is branch + e-mail.
DO $$
DECLARE
    con RECORD;
    idx RECORD;
BEGIN
    IF to_regclass('public.marketing_contacts') IS NULL THEN
        RETURN;
    END IF;
    FOR con IN
        SELECT c.conname
        FROM pg_constraint c
        WHERE c.conrelid = 'marketing_contacts'::regclass
          AND c.contype = 'u'
          AND (
              SELECT array_agg(a.attname::text ORDER BY a.attname::text)
              FROM pg_attribute a
              WHERE a.attrelid = c.conrelid AND a.attnum = ANY (c.conkey)
          ) = ARRAY['email', 'list_id']::text[]
    LOOP
        EXECUTE format('ALTER TABLE marketing_contacts DROP CONSTRAINT %I', con.conname);
    END LOOP;
    FOR idx IN
        SELECT i.relname AS name
        FROM pg_index x
        JOIN pg_class i ON i.oid = x.indexrelid
        WHERE x.indrelid = 'marketing_contacts'::regclass
          AND x.indisunique
          AND NOT x.indisprimary
          AND (
              SELECT array_agg(a.attname::text ORDER BY a.attname::text)
              FROM pg_attribute a
              WHERE a.attrelid = 'marketing_contacts'::regclass AND a.attnum = ANY (x.indkey)
          ) = ARRAY['email', 'list_id']::text[]
    LOOP
        EXECUTE format('DROP INDEX IF EXISTS %I', idx.name);
    END LOOP;
END $$;

CREATE UNIQUE INDEX IF NOT EXISTS marketing_contacts_branch_email_norm_uidx
    ON marketing_contacts (branch_id, lower(btrim(email)));

-- 3. Remove orphan memberships, then make the join table referentially sound.
DO $$
BEGIN
    IF to_regclass('public.marketing_list_contacts') IS NULL THEN
        RETURN;
    END IF;
    DELETE FROM marketing_list_contacts mlc
    WHERE NOT EXISTS (SELECT 1 FROM marketing_lists ml WHERE ml.id = mlc.list_id)
       OR NOT EXISTS (SELECT 1 FROM marketing_contacts mc WHERE mc.id = mlc.contact_id);

    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
        WHERE conrelid = 'marketing_list_contacts'::regclass
          AND conname = 'marketing_list_contacts_list_id_fkey'
    ) THEN
        ALTER TABLE marketing_list_contacts
            ADD CONSTRAINT marketing_list_contacts_list_id_fkey
            FOREIGN KEY (list_id) REFERENCES marketing_lists(id) ON DELETE CASCADE;
    END IF;
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
        WHERE conrelid = 'marketing_list_contacts'::regclass
          AND conname = 'marketing_list_contacts_contact_id_fkey'
    ) THEN
        ALTER TABLE marketing_list_contacts
            ADD CONSTRAINT marketing_list_contacts_contact_id_fkey
            FOREIGN KEY (contact_id) REFERENCES marketing_contacts(id) ON DELETE CASCADE;
    END IF;
END $$;

-- 4. Recalculate list counters from membership rows.
UPDATE marketing_lists ml
SET member_count = counts.n,
    contact_count = counts.n
FROM (
    SELECT ml2.id,
           (SELECT count(*)::int
            FROM marketing_list_contacts mlc
            WHERE mlc.list_id = ml2.id) AS n
    FROM marketing_lists ml2
) counts
WHERE ml.id = counts.id
  AND (ml.member_count IS DISTINCT FROM counts.n OR ml.contact_count IS DISTINCT FROM counts.n);

-- 5. Reconcile campaigns that already finished sending.
UPDATE marketing_campaigns
SET status = 'sent',
    updated_at = COALESCE(updated_at, NOW())
WHERE sent_at IS NOT NULL
  AND status = 'draft';
