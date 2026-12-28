DELETE FROM user_sessions s
 WHERE s.id = $1 AND s.data->>'fixture' = 'gb-sample-handoff'
   AND NOT EXISTS (SELECT FROM handoff_queue q WHERE q.session_id = s.id)
   AND NOT EXISTS (SELECT FROM message_history m WHERE m.session_id = s.id)
