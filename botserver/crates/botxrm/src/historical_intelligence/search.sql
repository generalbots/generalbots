SELECT d.id AS deal_id, a.id AS account_id, t.id AS activity_id,
       d.title AS title, f.object_key AS path,
       left(coalesce(d.description, ''), 600) AS summary
FROM xrm_deals d
JOIN xrm_accounts a ON a.id = d.account_id AND a.branch_id = d.branch_id
JOIN xrm_links l ON l.branch_id = d.branch_id AND l.from_id = d.id
 AND l.from_type = 'deal' AND l.to_type = 'activity' AND l.relation = 'historical_timeline'
JOIN xrm_activities t ON t.id = l.to_id AND t.branch_id = d.branch_id
 AND t.account_id = a.id AND t.activity_type = 'historical_import'
JOIN xrm_attachments f ON f.opportunity_id = d.id AND f.branch_id = d.branch_id
 AND f.object_key = d.custom_fields->>'archive_path'
WHERE d.branch_id = $1 AND d.title IS NOT NULL
 AND d.custom_fields @> '{"historical_import":true,"confidential":false}'::jsonb
 AND (to_tsvector('english', concat_ws(' ', a.name, d.title, d.description,
                      d.custom_fields->>'document_kind', d.custom_fields->>'status',
                      d.custom_fields->>'services', f.object_key))
        @@ plainto_tsquery('english', $2)
      OR strpos(lower(d.title), lower($2)) > 0)
ORDER BY t.due_date DESC NULLS LAST, d.id
LIMIT 25
