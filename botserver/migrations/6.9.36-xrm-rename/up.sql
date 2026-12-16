-- #3329 — CRM → XRM. Rename physical relations only; columns are unchanged.

DO $$ BEGIN IF to_regclass('public.crm_accounts') IS NOT NULL AND to_regclass('public.xrm_accounts') IS NULL THEN ALTER TABLE public.crm_accounts RENAME TO xrm_accounts; END IF; END $$;
DO $$ BEGIN IF to_regclass('public.crm_contacts') IS NOT NULL AND to_regclass('public.xrm_contacts') IS NULL THEN ALTER TABLE public.crm_contacts RENAME TO xrm_contacts; END IF; END $$;
DO $$ BEGIN IF to_regclass('public.crm_leads') IS NOT NULL AND to_regclass('public.xrm_leads') IS NULL THEN ALTER TABLE public.crm_leads RENAME TO xrm_leads; END IF; END $$;
DO $$ BEGIN IF to_regclass('public.crm_deals') IS NOT NULL AND to_regclass('public.xrm_deals') IS NULL THEN ALTER TABLE public.crm_deals RENAME TO xrm_deals; END IF; END $$;
DO $$ BEGIN IF to_regclass('public.crm_opportunities') IS NOT NULL AND to_regclass('public.xrm_opportunities') IS NULL THEN ALTER TABLE public.crm_opportunities RENAME TO xrm_opportunities; END IF; END $$;
DO $$ BEGIN IF to_regclass('public.crm_pipeline_stages') IS NOT NULL AND to_regclass('public.xrm_pipeline_stages') IS NULL THEN ALTER TABLE public.crm_pipeline_stages RENAME TO xrm_pipeline_stages; END IF; END $$;
DO $$ BEGIN IF to_regclass('public.crm_activities') IS NOT NULL AND to_regclass('public.xrm_activities') IS NULL THEN ALTER TABLE public.crm_activities RENAME TO xrm_activities; END IF; END $$;
DO $$ BEGIN IF to_regclass('public.crm_notes') IS NOT NULL AND to_regclass('public.xrm_notes') IS NULL THEN ALTER TABLE public.crm_notes RENAME TO xrm_notes; END IF; END $$;
DO $$ BEGIN IF to_regclass('public.crm_attachments') IS NOT NULL AND to_regclass('public.xrm_attachments') IS NULL THEN ALTER TABLE public.crm_attachments RENAME TO xrm_attachments; END IF; END $$;
DO $$ BEGIN IF to_regclass('public.crm_audit_logs') IS NOT NULL AND to_regclass('public.xrm_audit_logs') IS NULL THEN ALTER TABLE public.crm_audit_logs RENAME TO xrm_audit_logs; END IF; END $$;
DO $$ BEGIN IF to_regclass('public.crm_deal_segments') IS NOT NULL AND to_regclass('public.xrm_deal_segments') IS NULL THEN ALTER TABLE public.crm_deal_segments RENAME TO xrm_deal_segments; END IF; END $$;
DO $$ BEGIN IF to_regclass('public.email_crm_links') IS NOT NULL AND to_regclass('public.email_xrm_links') IS NULL THEN ALTER TABLE public.email_crm_links RENAME TO email_xrm_links; END IF; END $$;
DO $$ BEGIN IF to_regclass('public.crm_contacts_bak_20261002') IS NOT NULL AND to_regclass('public.xrm_contacts_bak_20261002') IS NULL THEN ALTER TABLE public.crm_contacts_bak_20261002 RENAME TO xrm_contacts_bak_20261002; END IF; END $$;
DO $$ BEGIN IF to_regclass('public.crm_contacts_email_backup_20260925') IS NOT NULL AND to_regclass('public.xrm_contacts_email_backup_20260925') IS NULL THEN ALTER TABLE public.crm_contacts_email_backup_20260925 RENAME TO xrm_contacts_email_backup_20260925; END IF; END $$;

DROP VIEW IF EXISTS public.crm_leads_compat;
DROP VIEW IF EXISTS public.crm_opportunities_compat;

CREATE OR REPLACE VIEW public.xrm_leads_compat AS
SELECT d.id, d.org_id, d.bot_id, d.contact_id, d.account_id,
       COALESCE(d.title, d.name, ''::character varying) AS title,
       d.description, d.value, d.currency, d.stage_id,
       COALESCE(d.stage, 'new'::character varying) AS stage,
       d.probability, d.source, d.expected_close_date, d.owner_id,
       d.lost_reason, d.tags, d.custom_fields, d.created_at, d.updated_at, d.closed_at
FROM public.xrm_deals d
WHERE (d.stage)::text = ANY (ARRAY['new','qualified']) OR d.stage IS NULL;

CREATE OR REPLACE VIEW public.xrm_opportunities_compat AS
SELECT d.id, d.org_id, d.bot_id, d.lead_id, d.account_id, d.contact_id,
       COALESCE(d.name, d.title, ''::character varying) AS name,
       d.description, d.value, d.currency, d.stage_id,
       COALESCE(d.stage, 'proposal'::character varying) AS stage,
       d.probability, d.source, d.expected_close_date, d.actual_close_date,
       d.won, d.owner_id, d.tags, d.custom_fields, d.created_at, d.updated_at
FROM public.xrm_deals d
WHERE (d.stage)::text = ANY (ARRAY['proposal','negotiation','won','lost']);
