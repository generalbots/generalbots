//! Example entry point for the Q04 workload adapter (#4718).
//!
//! Build on an authorized runner with:
//!   cargo build --locked --release -p bottest --example office_q04_adapter
//! Then point `officestress-tools q04 --run --workload-cmd` at
//! `target/release/examples/office_q04_adapter`.

#[path = "../tools/officestress/q04_adapter/mod.rs"]
mod q04_adapter;

fn main() -> std::process::ExitCode {
    q04_adapter::run(std::env::args().skip(1).collect())
}
