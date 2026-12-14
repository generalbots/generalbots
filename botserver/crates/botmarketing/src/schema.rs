// Canonical definitions live in `botschema` (#1497).

pub use botschema::bots;
pub use botschema::system_automations;
pub use botschema::{
    advisor_recommendations, campaign_metrics, xrm_activities, xrm_contacts, xrm_leads, xrm_opportunities,
    email_tracking, ip_reputation, ip_rotations, marketing_campaign_events, marketing_campaigns,
    marketing_contacts, marketing_email_opens, marketing_list_contacts, marketing_lists,
    marketing_publish_keys, marketing_recipients, marketing_suppressions, marketing_templates,
    org_ips, warmup_schedules,
};
