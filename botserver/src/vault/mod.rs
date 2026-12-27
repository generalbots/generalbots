//! Vault credentials app (#3321).
//!
//! Metadata is queryable in PostgreSQL, secret values live only in HashiCorp
//! Vault KV (`gbo/credentials/<item_id>`), and every reveal/rotate/share/delete
//! writes an audit row. Mounted from `server_layers::add_vault_routes`.

pub mod acl;
pub mod fixture;
pub mod handlers_audit;
pub mod handlers_import;
pub mod handlers_items;
pub mod handlers_secrets;
pub mod handlers_shares;
pub mod models;
pub mod routes;
pub mod stepup;

#[cfg(test)]
mod tests;

pub use routes::configure_vault_routes;
