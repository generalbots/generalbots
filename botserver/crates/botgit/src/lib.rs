pub mod command;
mod commit;
pub mod db;
pub mod diff;
pub mod handlers;
pub mod path_guard;
pub mod porcelain;
pub mod routes;
pub mod storage;

pub use routes::configure;

#[cfg(test)]
#[path = "issue_4504_tests.rs"]
mod issue_4504_tests;
