-- Run after the sample tenant and Goals pack, in a single session.
BEGIN;
CREATE TEMP TABLE tasks_4779_scope AS
SELECT b.id AS branch_id, b.org_id, bot.id AS bot_id, m.user_id
FROM branches b JOIN bots bot ON bot.branch_id=b.id AND bot.org_id=b.org_id AND bot.tenant_id=b.tenant_id
JOIN user_organizations m ON m.org_id=b.org_id
WHERE b.tenant_id='70000000-0000-0000-0000-000000000001'
  AND b.org_id='70000000-0000-0000-0000-000000000002'
  AND b.id='70000000-0000-0000-0000-000000000003' AND b.is_active
  AND bot.id='70000000-0000-0000-0000-000000000004'
  AND m.user_id='70000000-0000-0000-0000-000000000010';

INSERT INTO tasks (id,branch_id,title,status,assignee_id,reporter_id,due_date,due_timezone,progress,actual_hours,completed_at)
SELECT '47790000-0000-4000-8000-000000000001',branch_id,'Launch review','in_progress',user_id,user_id,
       CURRENT_TIMESTAMP + INTERVAL '2 hours','UTC',50,1.5,NULL FROM tasks_4779_scope WHERE TRUE
ON CONFLICT (id) DO NOTHING;

INSERT INTO tasks (id,branch_id,title,status,assignee_id,reporter_id,due_date,progress,completed_at)
SELECT '47790000-0000-4000-8000-000000000002',branch_id,'Review brief','completed',user_id,user_id,
       CURRENT_TIMESTAMP - INTERVAL '1 day',100,CURRENT_TIMESTAMP - INTERVAL '1 day'
FROM tasks_4779_scope WHERE TRUE ON CONFLICT (id) DO NOTHING;

CREATE TEMP TABLE tasks_4779_parent AS
SELECT s.*,t.id AS task_id,t.title FROM tasks_4779_scope s
JOIN tasks t ON t.branch_id=s.branch_id AND t.reporter_id=s.user_id
WHERE t.id='47790000-0000-4000-8000-000000000001';

INSERT INTO tasks (id,branch_id,title,status,assignee_id,reporter_id,due_date,parent_id,dependencies)
SELECT '47790000-0000-4000-8000-000000000003',p.branch_id,'Check launch copy','todo',p.user_id,p.user_id,
       CURRENT_TIMESTAMP - INTERVAL '1 hour',p.task_id,ARRAY[d.id]
FROM tasks_4779_parent p JOIN tasks d ON d.branch_id=p.branch_id AND d.reporter_id=p.user_id
WHERE d.id='47790000-0000-4000-8000-000000000002' ON CONFLICT (id) DO NOTHING;

INSERT INTO task_time_entries (id,task_id,user_id,started_at,ended_at,duration_minutes)
SELECT '47790000-0000-4000-8000-000000000004',task_id,user_id,CURRENT_TIMESTAMP - INTERVAL '90 minutes',CURRENT_TIMESTAMP,90
FROM tasks_4779_parent WHERE TRUE ON CONFLICT (id) DO NOTHING;

INSERT INTO collab_comments (id,resource_type,resource_id,author_id,author_name,body)
SELECT '47790000-0000-4000-8000-000000000005','task',task_id::text,user_id::text,'Sample','Brief reviewed.'
FROM tasks_4779_parent WHERE TRUE ON CONFLICT (id) DO NOTHING;

INSERT INTO task_reminder_policies (id,branch_id,task_id,status)
SELECT '47790000-0000-4000-8000-000000000006',branch_id,task_id,'paused'
FROM tasks_4779_parent WHERE TRUE ON CONFLICT DO NOTHING;

INSERT INTO entity_links (id,org_id,source_kind,source_id,source_title,target_kind,target_id,target_title,created_by)
SELECT '47790000-0000-4000-8000-000000000007',p.org_id,'task',p.task_id::text,p.title,'goal',g.id::text,g.title,p.user_id
FROM tasks_4779_parent p JOIN okr_objectives g ON g.org_id=p.org_id AND g.branch_id=p.branch_id AND g.bot_id=p.bot_id
WHERE g.archived_at IS NULL AND g.owner_id=p.user_id ORDER BY g.id LIMIT 1 ON CONFLICT DO NOTHING;

INSERT INTO auto_tasks (id,branch_id,bot_id,title,intent,status,execution_mode)
SELECT '47790000-0000-4000-8000-000000000008',branch_id,bot_id,'Review preview','Review preview','waiting_approval','manual'
FROM tasks_4779_scope WHERE TRUE ON CONFLICT (id) DO NOTHING;

INSERT INTO task_approvals (id,bot_id,task_id,action_type,action_description,status)
SELECT '47790000-0000-4000-8000-000000000009',s.bot_id,a.id,'review','Review preview','pending'
FROM tasks_4779_scope s JOIN auto_tasks a ON a.branch_id=s.branch_id AND a.bot_id=s.bot_id
WHERE a.id='47790000-0000-4000-8000-000000000008' AND a.status='waiting_approval'
ON CONFLICT (id) DO NOTHING;

INSERT INTO auto_tasks (id,branch_id,bot_id,title,intent,status,execution_mode,error)
SELECT '47790000-0000-4000-8000-000000000010',branch_id,bot_id,'Validate brief','Validate brief','failed','manual','Missing brief'
FROM tasks_4779_scope WHERE TRUE ON CONFLICT (id) DO NOTHING;

DROP TABLE tasks_4779_parent;
DROP TABLE tasks_4779_scope;
COMMIT;
