// The HR policy is exercised in isolation until it is attached to the private routes.
#[cfg(test)]
mod access;
pub mod candidates;
mod dashboard;
pub mod db;
pub mod employees;
pub mod employee_schedule;
#[cfg(test)]
mod employee_schedule_tests;
pub mod fixture;
mod fixture_rows;
pub mod goals;
pub mod handlers;
pub mod models;
mod recruitment;
mod recruitment_apply;
pub mod recruitment_public;
mod recruitment_public_html;
mod recruitment_public_pages;
mod recruitment_public_shell;
pub mod recruitment_publish;
mod recruitment_stage;
mod recruitment_store;
pub mod review_progress;
pub mod review_progress_actions;
pub mod review_progress_detail;
pub mod review_progress_save;
pub mod routes;
pub mod storage;
pub mod workforce;

pub use routes::configure;
