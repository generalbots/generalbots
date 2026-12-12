-- #3330 / #3331 — reverse the form tricks / handoff / task / prompt migration.
DROP INDEX IF EXISTS xrm_prompts_one_active;
DROP INDEX IF EXISTS xrm_prompts_slug_version;
DROP TABLE IF EXISTS xrm_prompts;

DROP INDEX IF EXISTS xrm_profile_form_data_scope;
DROP TABLE IF EXISTS xrm_profile_form_data;

DROP INDEX IF EXISTS xrm_profile_fields_scope_key;
DROP TABLE IF EXISTS xrm_profile_fields;

DROP INDEX IF EXISTS xrm_programme_forms_scope_url;
DROP TABLE IF EXISTS xrm_programme_forms;

DROP INDEX IF EXISTS xrm_tasks_queue;
DROP INDEX IF EXISTS xrm_tasks_scope_key;
DROP TABLE IF EXISTS xrm_tasks;

DROP INDEX IF EXISTS xrm_form_fill_runs_task;
DROP INDEX IF EXISTS xrm_form_fill_runs_scope;
DROP TABLE IF EXISTS xrm_form_fill_runs;

DROP INDEX IF EXISTS xrm_form_tricks_pattern;
DROP INDEX IF EXISTS xrm_form_tricks_vendor;
DROP INDEX IF EXISTS xrm_form_tricks_scope_field;
DROP TABLE IF EXISTS xrm_form_tricks;
