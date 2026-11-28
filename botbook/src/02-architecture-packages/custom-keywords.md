# Creating Custom Keywords 🟡 BETA

BASIC keywords are Rust registrations on the Rhai engine, split between local keywords in `botserver/src/basic/keywords/` and the `botbasic_*` crates under `botserver/crates/`.

## Where a keyword lives

| Location | Use |
|---|---|
| `botserver/src/basic/keywords/` | Local keyword implementations in the binary. |
| `botserver/crates/botbasic_core/src/keywords/` | Arrays, math, validation, date/time, strings and control flow. |
| `botserver/crates/botbasic_data/src/keywords/` | Database, tables, memory, KB, CRM and products. |
| `botserver/crates/botbasic_comms/src/keywords/` | Messaging, email, SMS, social, chat, webhooks and calendar. |
| `botserver/crates/botbasic_ai/src/keywords/` | LLM, AI tools, MCP, sandbox and web scraping. |
| `botserver/crates/botbasic_system/src/keywords/` | Bot management, files, scheduling, security and app server. |

The responsibility column comes from each crate's `Cargo.toml` `description`. Before adding a keyword, search these directories: a keyword that exists elsewhere must not be duplicated.

## Registration flow

```
implement fn → register_*_keywords(state, user, engine) → mod.rs re-export → feature gate → cargo test -p <crate>
```

Custom syntax uses `engine.register_custom_syntax([...], true, ...)`. Bridge async work explicitly with a current-thread runtime and handle every error path; `unwrap`, `expect` and `panic!` are forbidden in production code (root `AGENTS.md`).

## Verification

| Check | Command |
|---|---|
| Keyword really registered | `grep` for the literal in `botserver/crates/botbasic_*/src/keywords/` and `botserver/src/basic/keywords/`. |
| Generated reference | `python3 scripts/gen_basic_reference.py --check` from the repository root. |
| Crate compiles | `cargo check -p <botbasic_crate>` launched in the background. |

A keyword that is only mentioned in a page, with no registration in a source file, does not exist.

## Limits

| Claim | Status |
|---|---|
| `ADD_SELECTION` | Not registered; it must not be documented as available. |
| Keyword parameters and return types | Read the source or the generated reference; do not infer them from a name. |
| Feature gate | Confirm the flag is branched on in code before calling it a gate. |

## Related

- [Adding Dependencies](./dependencies.md) — sharing versions across the keyword crates.
- [BASIC Reference](../04-basic-scripting/README.md) — the published keyword pages.
- [Dev guide: BASIC](../dev/02-basic.md) — the curated keyword workflow.
