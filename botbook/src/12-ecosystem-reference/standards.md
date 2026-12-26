# Code Standards 🟡 BETA

The standards are the repository's working rules, not a style preference. CI
enforces what a machine can check; review enforces the rest. The Dev edition's
**Coding standards** page owns the full list; these are the rules a change is
most likely to violate.

## Errors are handled, never suppressed

`botserver` serves many sessions at once; a panic takes them all down. Outside
tests, `unwrap`, `expect`, `panic!`, `todo!` and `unimplemented!` are
forbidden.

| Forbidden | Replacement |
|---|---|
| `value.unwrap()` | `value?` or `value.ok_or_else(|| Error::X)?` |
| `value.expect("msg")` | `value.context("msg")?` or `map_err` |
| `panic!("…")` | `return Err(Error::X.into());` |
| silent `Err(_) => default` | log the error, then fall back |

Error responses go through `log_and_sanitize`; the client gets a safe message
and the detail stays in the log.

## Security-mandatory patterns

| Instead of | Use |
|---|---|
| `Command::new(user_input)` | `SafeCommand::new("allowed_command")?.arg("safe_arg")?.execute()` |
| `format!("SELECT * FROM {}", table)` | `sql_guard::sanitize_identifier` + `validate_table_name` |
| `Json(json!({ "error": e.to_string() }))` | `log_and_sanitize(&e, "context", None)` |

## Style and structure

- No `#[allow()]`: fix the code; no lint exceptions in code or `Cargo.toml`.
- No unused parameters and no `_` prefixes for ignored values.
- No commented-out code: fix it or delete it.
- Files stay under 450 lines; split near 350 into submodules and update
  `mod.rs`.
- No CDN links and no new files at the repository root.
- `cargo fmt` and `cargo clippy` (0 warnings) are gates.
- `table!`/`joinable!` live only in `botschema`; change schema through a
  migration, then `diesel print-schema`, then the declaration, committed
  together.

## See also

- [Development setup](./setup.md)
- [Testing](/dev/en/10-testing-observability/test-strategy.html)
- [Schema overview](./schema.md)
