-- Lists common pack. The caller supplies transaction-local scope inside the
-- module savepoint. Do not create campaigns, recipients or scheduled work.
DO $fixture$
DECLARE
    branch uuid := current_setting('gb.lists_sample_branch')::uuid;
    seed uuid := current_setting('gb.lists_sample_run')::uuid;
    org uuid;
    bot uuid;
    audience uuid := md5(branch::text || ':4751:static')::uuid;
    segment uuid := md5(branch::text || ':4751:dynamic')::uuid;
    stamp timestamptz := '2026-12-01 09:00:00+00';
    domain text := '@' || branch::text || '.lists4751.example.test';
BEGIN
    SELECT b.org_id, t.id INTO STRICT org, bot
    FROM sample_data_runs r
    JOIN branches b ON b.id = r.branch_id
    JOIN bots t ON t.branch_id = b.id
    WHERE r.id = seed AND r.branch_id = branch AND r.marker = 'gb-sample'
      AND r.status = 'enabled' AND t.id = current_setting('gb.lists_sample_bot')::uuid
    FOR UPDATE OF r;

    IF EXISTS (SELECT FROM sample_data_objects WHERE seed_run = seed
               AND table_name = 'marketing_lists' AND row_id = audience) THEN
        RETURN;
    END IF;

    -- Fail atomically on unexpected collisions. Never register pre-existing rows.
    WITH people AS (
        SELECT n, ('Orion ' || n) AS label, ('orion' || n || domain) AS address,
               md5(branch::text || ':4751:contact:' || n)::uuid AS cid
        FROM generate_series(1,5) n
    ), audiences AS (
        INSERT INTO marketing_lists AS l
            (id, org_id, bot_id, branch_id, name, list_type, is_dynamic, criteria,
             contact_count, member_count, created_at, updated_at)
        VALUES
            (audience, org, bot, branch, 'Orion 4751', 'static', false, '{}', 5, 5, stamp, stamp),
            (segment, org, bot, branch, 'Orion 4751 Δ', 'dynamic', true,
             jsonb_build_object('match','all','groups',jsonb_build_array(
                 jsonb_build_object('field','email','op','contains','value',domain))),
             0, 0, stamp, stamp)
        RETURNING id, md5(to_jsonb(l)::text) AS hash
    ), contacts AS (
        INSERT INTO marketing_contacts AS c
            (id, branch_id, name, email, subscribed, metadata, created_at, updated_at)
        SELECT cid, branch, label, address, n <> 5, '{}', stamp, stamp FROM people
        RETURNING id, md5(to_jsonb(c)::text) AS hash
    ), membership AS (
        -- Composite key, deleted by the membership FKs when the pack is disabled.
        INSERT INTO marketing_list_contacts (list_id, contact_id, added_at)
        SELECT a.id, c.id, stamp FROM audiences a CROSS JOIN contacts c WHERE a.id = audience
    ), candidates AS (
        -- Segment preview reads XRM. Its legacy org_id FK references branches.
        INSERT INTO xrm_contacts AS x
            (id, org_id, bot_id, branch_id, first_name, last_name, email, status,
             tags, custom_fields, created_at, updated_at)
        SELECT md5(cid::text || ':xrm')::uuid, branch, bot, branch, 'Orion', n::text,
               address, 'active', ARRAY['gb-sample'], '{}', stamp, stamp FROM people
        RETURNING id, md5(to_jsonb(x)::text) AS hash
    ), optout AS (
        INSERT INTO marketing_suppressions AS s
            (id, branch_id, email, channel, reason, created_at)
        SELECT md5(cid::text || ':optout')::uuid, branch, address, 'email', 'unsubscribed', stamp
        FROM people WHERE n = 5
        RETURNING id, md5(to_jsonb(s)::text) AS hash
    )
    INSERT INTO sample_data_objects (marker, seed_run, branch_id, module, table_name, row_id, row_hash)
    SELECT 'gb-sample', seed, branch, 'lists', kind, id, hash FROM (
        SELECT 'marketing_lists' AS kind, id, hash FROM audiences
        UNION ALL SELECT 'marketing_contacts', id, hash FROM contacts
        UNION ALL SELECT 'xrm_contacts', id, hash FROM candidates
        UNION ALL SELECT 'marketing_suppressions', id, hash FROM optout
    ) records;
END
$fixture$;
