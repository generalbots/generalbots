# Development Setup 🟡 BETA

A working environment is a Rust toolchain, a recursive clone, a debug build,
the bootstrap stack and a browser. This is the short version; the Dev edition's
**Development setup** page owns the full sequence.

## Toolchain and build

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
sudo apt install -y clang lld mold build-essential pkg-config libssl-dev libpq-dev cmake git
cargo install diesel_cli --no-default-features --features postgres

git clone --recursive https://github.com/GeneralBots/generalbots.git
cd gb
cargo build -p botserver          # debug build — the documented dev default
```

The workspace sets `jobs = 3` and the clang+mold linker; only override it when
the host cannot fit it.

## First boot

```bash
cd botserver
./target/debug/botserver --noconsole > botserver.log 2>&1 &
tail -f botserver.log             # wait for "Bootstrap process completed!"
curl -s -o /dev/null -w '%{http_code}' http://localhost:8080/health
```

First boot provisions PostgreSQL, Valkey, Vault, Drive, the directory and
optionally a local LLM into `botserver-stack/`. `.env` holds **only** `VAULT_*`
values; every other credential is read from Vault at boot. Never restart the
server for a `config.csv` change — the Drive monitor reloads on ETag change.

Reset (destroys local data):

```bash
killall -9 botserver vault postgres valkey otterio qdrant zitadel 2>/dev/null
rm -rf botserver-stack/ work/ .env botserver.log
```

## The surfaces

| Surface | URL |
|---|---|
| Suite | http://localhost:3000 |
| Cloud | http://localhost:4000 |
| Login | http://localhost:5000/login |
| API | http://localhost:8080/api |

Frontend files in `botui/ui/` need no rebuild; Rust changes in `botui/src/`
need `cargo build -p botui`.

## Tests and gates

```bash
cargo test -p <crate>
cargo test -p botserver --bin botserver
cargo clippy --workspace            # 0 warnings
rustfmt --emit stdout <changed-file> > /dev/null
python3 scripts/botbook_guards.py --check
```

Browser verification over Chrome CDP is mandatory for user-facing changes; the
test layers and the UAT evidence rules are in [Testing](/dev/en/10-testing-observability/test-strategy.html).

## See also

- [Code standards](./standards.md)
- [Testing](/dev/en/10-testing-observability/test-strategy.html)
- [CI/CD integration](/dev/en/10-testing-observability/ci-quality.html)
