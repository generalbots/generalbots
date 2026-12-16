mod access;
pub mod candidates;
mod dashboard;
pub mod db;
pub mod employees;
pub mod handlers;
pub mod models;
pub mod review_progress;
pub mod review_progress_actions;
pub mod review_progress_detail;
pub mod review_progress_save;
pub mod routes;
pub mod storage;

pub use routes::configure;
