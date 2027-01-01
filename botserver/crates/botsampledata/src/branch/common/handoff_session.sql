-- #4745. Run inside the attendant transaction, after registering the queue.
DO $handoff$
DECLARE
    branch uuid := current_setting('gb.handoff_branch')::uuid;
    queue uuid := current_setting('gb.handoff_queue')::uuid;
    sid uuid := current_setting('gb.handoff_session')::uuid;
    target record;
BEGIN
    -- Both the session bot and the reply author must be real FK targets.
    SELECT q.user_id, b.id AS bot_id, br.tenant_id, r.id AS run_id
      INTO STRICT target
      FROM handoff_queue q
      JOIN branches br ON br.id = q.branch_id
      JOIN bots b ON b.id = q.bot_id AND b.branch_id = br.id
      JOIN users u ON u.id = q.user_id
      JOIN sample_data_objects o ON o.table_name = 'handoff_queue' AND o.row_id = q.id
          AND o.module = 'attendant' AND o.marker = 'gb-sample' AND o.branch_id = br.id
      JOIN sample_data_runs r ON r.id = o.seed_run AND r.branch_id = br.id
          AND r.marker = o.marker AND r.status = 'enabled'
     WHERE q.id = queue AND q.branch_id = branch AND q.session_id = sid
       AND q.topic = 'Sample handoff'
       FOR UPDATE OF q, r;

    INSERT INTO user_sessions
        (id, user_id, bot_id, branch_id, tenant_id, title, context_data, session_id, data)
    VALUES (sid, target.user_id::text, target.bot_id, branch, target.tenant_id,
            'Sample handoff', '{}'::jsonb, sid::text, '{"fixture":"gb-sample-handoff"}'::jsonb)
    ON CONFLICT (id) DO NOTHING;

    IF FOUND THEN
        INSERT INTO sample_data_objects
            (marker, seed_run, branch_id, module, table_name, row_id, row_hash)
        SELECT 'gb-sample', target.run_id, branch, 'attendant', 'user_sessions',
               s.id, md5(to_jsonb(s)::text)
          FROM user_sessions s WHERE s.id = sid;
    ELSIF NOT EXISTS (
        SELECT FROM user_sessions s
        JOIN sample_data_objects o ON o.table_name = 'user_sessions' AND o.row_id = s.id
         WHERE s.id = sid AND s.branch_id = branch AND s.bot_id = target.bot_id
           AND s.user_id = target.user_id::text AND s.data->>'fixture' = 'gb-sample-handoff'
           AND o.marker = 'gb-sample' AND o.module = 'attendant'
           AND o.branch_id = branch AND o.seed_run = target.run_id
    ) THEN
        RAISE EXCEPTION 'Sample handoff session ID belongs to another conversation';
    END IF;
END
$handoff$;
