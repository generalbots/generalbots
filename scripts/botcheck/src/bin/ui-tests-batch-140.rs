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
#[path = "ui_tests_batch_140/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_140/gb7.rs"]
mod gb7;

#[cfg(test)]
#[path = "ui_tests_batch_140/uat_gaps.rs"]
mod uat_gaps;

#[cfg(test)]
#[path = "ui_tests_batch_140/webtest_video.rs"]
mod webtest_video;

#[cfg(test)]
#[path = "ui_tests_batch_140/camera_review.rs"]
mod camera_review;

#[cfg(test)]
#[path = "ui_tests_batch_140/camera_review_source.rs"]
mod camera_review_source;

#[cfg(test)]
#[path = "ui_tests_batch_140/slides_canvas_scene.rs"]
mod slides_canvas_scene;

#[cfg(test)]
#[path = "ui_tests_batch_140/settings_model_providers.rs"]
mod settings_model_providers;

#[cfg(test)]
#[path = "ui_tests_batch_140/settings_model_flow.rs"]
mod settings_model_flow;

#[cfg(test)]
#[path = "ui_tests_batch_140/login_proxy.rs"]
mod login_proxy;

#[cfg(test)]
#[path = "ui_tests_batch_140/lists_detail.rs"]
mod lists_detail;

#[cfg(test)]
#[path = "ui_tests_batch_140/lists_detail_guards.rs"]
mod lists_detail_guards;

fn main() {
    println!(
        "ui-tests-batch-140 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-140"
    );
}
