//! Delegated provider workspace (#4239): scoped staff operations over the
//! seller's own Products, Billing, XRM and commercial customer timeline.

pub(crate) mod ai;
pub mod authz;
pub mod billing;
pub mod customers;
pub mod grants;
pub mod model;
pub mod products;
pub mod routes;
pub mod settings;
pub mod workspaces;

#[cfg(test)]
mod tests;

pub use routes::configure_provider_workspace_routes;
