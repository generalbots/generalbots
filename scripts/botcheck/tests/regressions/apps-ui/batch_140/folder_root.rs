//! Converted feature test module (was `ui-tests-batch-140` / `src/bin/ui_tests_batch_140/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust ports for pending BotUI regressions (batch 140).
//!
//! Mapped JavaScript tests (scripts/botcheck/pending.txt lines 1081-1088):
//!   - botui/ui/suite/tests/webtest_gb7.js
//!   - botui/ui/suite/tests/webtest_uat_gaps.js
//!   - botui/ui/suite/tests/webtest_video.js
//!   - botui/ui/suite/video/tests/3519_camera_review_test.js
//!   - botui/ui/suite/tests/issue_4190_slides_canvas_scene_offline.js
//!   - botui/ui/suite/tests/issue_4174_settings_model_providers_offline.js
//!   - botui/ui/suite/tests/issue_4176_login_proxy_offline.js
//!   - botui/ui/suite/tests/issue_4185_lists_detail_offline.js
//!
//! The three webtest_* entries are suite aggregators that only require their
//! component modules and finish the shared harness. Their ports verify the
//! wiring, referenced sources and harness/runner contracts; the sub-modules
//! outside lines 1081-1088 are covered by their own batches. The runtime tests
//! either inspect shipped source contracts or mirror the pure review, canvas,
//! provider-picker, proxy-error and lists-detail rules in Rust fixtures. No
//! Node/Python process or JS VM is spawned; real DOM/vm execution remains a
//! reported gap.

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "gb7.rs"]
pub mod gb7;

#[cfg(test)]
#[path = "uat_gaps.rs"]
pub mod uat_gaps;

#[cfg(test)]
#[path = "webtest_video.rs"]
pub mod webtest_video;

#[cfg(test)]
#[path = "camera_review.rs"]
pub mod camera_review;

#[cfg(test)]
#[path = "camera_review_source.rs"]
pub mod camera_review_source;

#[cfg(test)]
#[path = "slides_canvas_scene.rs"]
pub mod slides_canvas_scene;

#[cfg(test)]
#[path = "settings_model_providers.rs"]
pub mod settings_model_providers;

#[cfg(test)]
#[path = "settings_model_flow.rs"]
pub mod settings_model_flow;

#[cfg(test)]
#[path = "login_proxy.rs"]
pub mod login_proxy;

#[cfg(test)]
#[path = "lists_detail.rs"]
pub mod lists_detail;

#[cfg(test)]
#[path = "lists_detail_guards.rs"]
pub mod lists_detail_guards;

