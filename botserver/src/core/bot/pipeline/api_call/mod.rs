//! Declarative `{"__api_call__": …}` handling: extraction, argument recovery
//! and command execution with an optional composed answer.

mod args;
mod consent_class;
mod deliver;
mod handle;
mod humanize;
mod parse;

#[cfg(test)]
mod consent_class_tests;

pub(super) use handle::handle_api_call;
