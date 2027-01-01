-- On an enabled sample branch, pass -v branch_id=... to psql.
-- Test both runs inside one transaction and leave the branch unchanged.
\set ON_ERROR_STOP on
BEGIN;
\ir lists_4751.sql
\ir lists_4751.sql
DO $check$
DECLARE
    branch uuid := current_setting('gb.lists_sample_branch')::uuid;
    audience uuid := md5(branch::text || ':4751:static')::uuid;
    segment uuid := md5(branch::text || ':4751:dynamic')::uuid;
    members integer;
    eligible integer;
    suppressed integer;
BEGIN
    SELECT count(*), count(*) FILTER (WHERE c.subscribed AND s.id IS NULL),
           count(*) FILTER (WHERE NOT c.subscribed AND s.id IS NOT NULL)
    INTO members, eligible, suppressed
    FROM marketing_lists l
    JOIN marketing_list_contacts m ON m.list_id = l.id
    JOIN marketing_contacts c ON c.id = m.contact_id AND c.branch_id = l.branch_id
    JOIN xrm_contacts x ON x.email = c.email AND x.branch_id = l.branch_id
    JOIN marketing_lists d ON d.id = segment AND d.branch_id = l.branch_id
    LEFT JOIN marketing_suppressions s ON s.branch_id = l.branch_id
         AND s.email = c.email AND s.channel = 'email'
    WHERE l.branch_id = branch AND l.id = audience AND l.member_count = 5
      AND d.is_dynamic AND d.criteria #>> '{groups,0,field}' = 'email'
      AND d.criteria #>> '{groups,0,op}' = 'contains'
      AND position(d.criteria #>> '{groups,0,value}' IN x.email) > 0;

    IF (members, eligible, suppressed) <> (5, 4, 1) THEN
        RAISE EXCEPTION 'Unexpected counts: %, %, %', members, eligible, suppressed;
    END IF;
    IF (SELECT count(*) FROM sample_data_objects o
        WHERE o.branch_id = branch AND o.seed_run = current_setting('gb.lists_sample_run')::uuid
          AND o.module = 'lists' AND o.row_hash IS NOT NULL AND o.row_id IN (
            SELECT id FROM marketing_lists WHERE id IN (audience, segment)
            UNION ALL SELECT contact_id FROM marketing_list_contacts WHERE list_id = audience
            UNION ALL SELECT id FROM xrm_contacts WHERE branch_id = branch
                AND email LIKE '%@' || branch::text || '.lists4751.example.test'
            UNION ALL SELECT id FROM marketing_suppressions WHERE branch_id = branch
                AND email LIKE '%@' || branch::text || '.lists4751.example.test'
          )) <> 13 THEN
        RAISE EXCEPTION 'Missing Lists ledger entries';
    END IF;
    RAISE NOTICE 'Lists fixture after two runs: % members, % eligible, % suppressed',
        members, eligible, suppressed;
END
$check$;
ROLLBACK;
