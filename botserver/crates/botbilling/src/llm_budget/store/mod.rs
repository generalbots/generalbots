//! Durable PostgreSQL ledger for platform-funded LLM usage.
//!
//! One `llm_budget_accounts` row per organization is locked with `FOR UPDATE`
//! for every reservation/settlement/release, which serializes concurrent turns
//! across replicas. `llm_budget_reservations` records each operation with its
//! bot, plan, source, model, day/month and real token/cost settlement so usage
//! survives restarts and can be summarized per org/bot/day/month.

mod common;
mod reserve;
mod settle;
mod summary;

pub use common::LlmReservation;
pub use reserve::*;
pub use settle::*;
pub use summary::*;
