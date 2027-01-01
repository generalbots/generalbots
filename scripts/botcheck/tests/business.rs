//! Business regression suites: banking, billing, xrm/crm, goals, projects, tasks, HR, campaigns, social, analytics, POS, research, memory, drive.
//!
//! Layout: `tests/regressions/<area>/<behavior>.rs` modules; historical issue numbers
//! remain in each module doc comment.

#[path = "regressions/business/analytics_period_races.rs"]
mod analytics_period_races;
#[path = "regressions/business/attendant_reply_delivery.rs"]
mod attendant_reply_delivery;
#[path = "regressions/business/attendant_transfer_atomic.rs"]
mod attendant_transfer_atomic;
#[path = "regressions/business/automations_retry.rs"]
mod automations_retry;
#[path = "regressions/business/banking_consent_binding.rs"]
mod banking_consent_binding;
#[path = "regressions/business/banking_consent_wiring.rs"]
mod banking_consent_wiring;
#[path = "regressions/business/banking_epic.rs"]
mod banking_epic;
#[path = "regressions/business/banking_import.rs"]
mod banking_import;
#[path = "regressions/business/banking_import_wiring.rs"]
mod banking_import_wiring;
#[path = "regressions/business/banking_reconcile.rs"]
mod banking_reconcile;
#[path = "regressions/business/banking_statements.rs"]
mod banking_statements;
#[path = "regressions/business/banking_sync.rs"]
mod banking_sync;
#[path = "regressions/business/batch_06/folder_impl_src.rs"]
mod batch_06;
#[path = "regressions/business/batch_100/folder_root.rs"]
mod batch_100;
#[path = "regressions/business/batch_125/folder_root.rs"]
mod batch_125;
#[path = "regressions/business/batch_143/folder_root.rs"]
mod batch_143;
#[path = "regressions/business/batch_16/folder_root.rs"]
mod batch_16;
#[path = "regressions/business/batch_17/folder_impl_src.rs"]
mod batch_17;
#[path = "regressions/business/batch_22/folder_root.rs"]
mod batch_22;
#[path = "regressions/business/batch_25/folder_impl_src.rs"]
mod batch_25;
#[path = "regressions/business/batch_29/folder_impl_src.rs"]
mod batch_29;
#[path = "regressions/business/batch_30/batch_common.rs"]
mod batch_30;
#[path = "regressions/business/batch_32/batch_common.rs"]
mod batch_32;
#[path = "regressions/business/batch_37/folder_root.rs"]
mod batch_37;
#[path = "regressions/business/batch_41/folder_root.rs"]
mod batch_41;
#[path = "regressions/business/batch_62/folder_root.rs"]
mod batch_62;
#[path = "regressions/business/batch_67/folder_root.rs"]
mod batch_67;
#[path = "regressions/business/batch_69/folder_root.rs"]
mod batch_69;
#[path = "regressions/business/batch_70/folder_root.rs"]
mod batch_70;
#[path = "regressions/business/batch_72/folder_root.rs"]
mod batch_72;
#[path = "regressions/business/batch_73/folder_root.rs"]
mod batch_73;
#[path = "regressions/business/batch_74/folder_root.rs"]
mod batch_74;
#[path = "regressions/business/batch_76/folder_root.rs"]
mod batch_76;
#[path = "regressions/business/batch_82/folder_root.rs"]
mod batch_82;
#[path = "regressions/business/batch_84/folder_root.rs"]
mod batch_84;
#[path = "regressions/business/batch_86/folder_root.rs"]
mod batch_86;
#[path = "regressions/business/billing_credit_review.rs"]
mod billing_credit_review;
#[path = "regressions/business/billing_invoice_drafts.rs"]
mod billing_invoice_drafts;
#[path = "regressions/business/billing_mobile_4446.rs"]
mod billing_mobile_4446;
#[path = "regressions/business/billing_review.rs"]
mod billing_review;
#[path = "regressions/business/campaign_transports.rs"]
mod campaign_transports;
#[path = "regressions/business/campaigns.rs"]
mod campaigns;
#[path = "regressions/business/drive_my_files.rs"]
mod drive_my_files;
#[path = "regressions/business/drive_my_files_backend.rs"]
mod drive_my_files_backend;
#[path = "regressions/business/drive_my_files_upload.rs"]
mod drive_my_files_upload;
#[path = "regressions/business/goal_commitments.rs"]
mod goal_commitments;
#[path = "regressions/business/goal_milestones.rs"]
mod goal_milestones;
#[path = "regressions/business/goals_cascade.rs"]
mod goals_cascade;
#[path = "regressions/business/goals_initiatives.rs"]
mod goals_initiatives;
#[path = "regressions/business/goals_zero_targets.rs"]
mod goals_zero_targets;
#[path = "regressions/business/growth_plan_reconcile.rs"]
mod growth_plan_reconcile;
#[path = "regressions/business/growth_plan_revenue.rs"]
mod growth_plan_revenue;
#[path = "regressions/business/growth_plan_review_publish.rs"]
mod growth_plan_review_publish;
#[path = "regressions/business/handoff_transfer_atomic.rs"]
mod handoff_transfer_atomic;
#[path = "regressions/business/hr_retail_readiness.rs"]
mod hr_retail_readiness;
#[path = "regressions/business/store_hr_lifecycle_trace.rs"]
mod store_hr_lifecycle_trace;
#[path = "regressions/business/hr_review_backend_contract.rs"]
mod hr_review_backend_contract;
#[path = "regressions/business/hr_review_private_feedback.rs"]
mod hr_review_private_feedback;
#[path = "regressions/business/hr_vacancies_mobile_4449.rs"]
mod hr_vacancies_mobile_4449;
#[path = "regressions/business/invoice_transaction.rs"]
mod invoice_transaction;
#[path = "regressions/business/jukebox_poll_disposal.rs"]
mod jukebox_poll_disposal;
#[path = "regressions/business/kyc_commit.rs"]
mod kyc_commit;
#[path = "regressions/business/learn_durability.rs"]
mod learn_durability;
#[path = "regressions/business/memory_stale_responses.rs"]
mod memory_stale_responses;
#[path = "regressions/business/monitoring_disposal.rs"]
mod monitoring_disposal;
#[path = "regressions/business/monitoring_pause_compare_resume.rs"]
mod monitoring_pause_compare_resume;
#[path = "regressions/business/mpp_reader_release_blockers.rs"]
mod mpp_reader_release_blockers;
#[path = "regressions/business/mpp_save.rs"]
mod mpp_save;
#[path = "regressions/business/payment_allocation.rs"]
mod payment_allocation;
#[path = "regressions/business/photos_media_lifetime.rs"]
mod photos_media_lifetime;
#[path = "regressions/business/plaid_feeds.rs"]
mod plaid_feeds;
#[path = "regressions/business/planning_schedule.rs"]
mod planning_schedule;
#[path = "regressions/business/player_disposal.rs"]
mod player_disposal;
#[path = "regressions/business/pluggy_pilot.rs"]
mod pluggy_pilot;
#[path = "regressions/business/pluggy_rollout.rs"]
mod pluggy_rollout;
#[path = "regressions/business/pos_mobile_4444.rs"]
mod pos_mobile_4444;
#[path = "regressions/business/pos_receipt_recovery.rs"]
mod pos_receipt_recovery;
#[path = "regressions/business/products_event_ownership.rs"]
mod products_event_ownership;
#[path = "regressions/business/project_assignments.rs"]
mod project_assignments;
#[path = "regressions/business/project_durability.rs"]
mod project_durability;
#[path = "regressions/business/project_mpp_reliability.rs"]
mod project_mpp_reliability;
#[path = "regressions/business/project_planning.rs"]
mod project_planning;
#[path = "regressions/business/project_planning_publish.rs"]
mod project_planning_publish;
#[path = "regressions/business/project_simulation.rs"]
mod project_simulation;
#[path = "regressions/business/qa_research_4379.rs"]
mod qa_research_4379;
#[path = "regressions/business/receipt_journey.rs"]
mod receipt_journey;
#[path = "regressions/business/receipt_trace.rs"]
mod receipt_trace;
#[path = "regressions/business/receipt_trace_wiring.rs"]
mod receipt_trace_wiring;
#[path = "regressions/business/research_collection_save.rs"]
mod research_collection_save;
#[path = "regressions/business/research_mobile_4453.rs"]
mod research_mobile_4453;
#[path = "regressions/business/resource_leveling.rs"]
mod resource_leveling;
#[path = "regressions/business/resource_units.rs"]
mod resource_units;
#[path = "regressions/business/schedule_constraints.rs"]
mod schedule_constraints;
#[path = "regressions/business/schedule_revisions.rs"]
mod schedule_revisions;
#[path = "regressions/business/social_analytics.rs"]
mod social_analytics;
#[path = "regressions/business/social_follow.rs"]
mod social_follow;
#[path = "regressions/business/social_publish_receipts.rs"]
mod social_publish_receipts;
#[path = "regressions/business/stock_atomic_adjustments.rs"]
mod stock_atomic_adjustments;
#[path = "regressions/business/store_confirmation.rs"]
mod store_confirmation;
#[path = "regressions/business/task_deadline_delivery.rs"]
mod task_deadline_delivery;
#[path = "regressions/business/task_reminder_delivery.rs"]
mod task_reminder_delivery;
#[path = "regressions/business/task_reminder_ui.rs"]
mod task_reminder_ui;
#[path = "regressions/business/task_replies.rs"]
mod task_replies;
#[path = "regressions/business/tasks_campaigns.rs"]
mod tasks_campaigns;
#[path = "regressions/business/ticket_reply_atomic.rs"]
mod ticket_reply_atomic;
#[path = "regressions/business/truelayer.rs"]
mod truelayer;
#[path = "regressions/business/unlimited_stock_value.rs"]
mod unlimited_stock_value;
#[path = "regressions/business/wbs_generation.rs"]
mod wbs_generation;
#[path = "regressions/business/windows_authenticode_4796.rs"]
mod windows_authenticode_4796;
#[path = "regressions/business/wise_statements.rs"]
mod wise_statements;
#[path = "regressions/business/xrm_bulk_stage.rs"]
mod xrm_bulk_stage;
#[path = "regressions/business/xrm_currency_aggregation.rs"]
mod xrm_currency_aggregation;
#[path = "regressions/business/xrm_document_form.rs"]
mod xrm_document_form;
#[path = "regressions/business/xrm_lead_conversion.rs"]
mod xrm_lead_conversion;
#[path = "regressions/business/xrm_mvp_fixture.rs"]
mod xrm_mvp_fixture;
#[path = "regressions/business/xrm_terminal_transition.rs"]
mod xrm_terminal_transition;
#[path = "regressions/business/zero_duration_milestone.rs"]
mod zero_duration_milestone;

#[path = "regressions/business/products_services/products_services.rs"]
mod products_services;

#[path = "regressions/business/products_services/products_services_error_contracts.rs"]
mod products_services_error_contracts;

#[path = "regressions/business/products_services/products_services_extra.rs"]
mod products_services_extra;

#[path = "regressions/business/products_services/products_services_4455.rs"]
mod products_services_4455;

#[path = "regressions/business/products_services/products_services_4461.rs"]
mod products_services_4461;

#[path = "regressions/business/products_services/products_services_4468.rs"]
mod products_services_4468;

#[path = "regressions/business/products_services/products_services_4485.rs"]
mod products_services_4485;

#[path = "regressions/business/public_vacancies/public_vacancies.rs"]
mod public_vacancies;

#[path = "../../../botserver/crates/botbanking/src/feed_model.rs"]
pub mod feed_model;
#[path = "../../../botserver/crates/botbanking/src/feed_core.rs"]
pub mod feed_core;
#[path = "../../../botserver/crates/botbanking/src/feed_provider.rs"]
pub mod feed_provider;
#[path = "../../../botserver/crates/botbanking/src/feed_runtime.rs"]
pub mod feed_runtime;
#[path = "../../../botserver/crates/botbilling/src/receipt_core.rs"]
pub mod receipt_core;
