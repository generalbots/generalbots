pub mod candidates;
mod dashboard;
pub mod db;
pub mod handlers;
pub mod models;
mod recruitment;
pub mod review_progress;
pub mod review_progress_actions;
pub mod review_progress_detail;
pub mod review_progress_save;
pub mod routes;
pub mod storage;

pub use routes::configure;
