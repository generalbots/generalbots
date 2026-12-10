# Open Source Components in the Installer 🟡 BETA

The installer downloads pinned upstream binaries; the versions are in
`botserver/3rdparty.toml` and the licence record is
`LICENSES-desktop.md` at the repository root. The record names the licence
file it checked at the pinned tag and marks **NOT VERIFIED** where it could not
check one. `scripts/check_third_party_licenses.py` fails when a bundled
component has no entry or the About-surface copy drifts from the record.

## The components

| Component id | Upstream | Licence |
|---|---|---|
| `vault` | OpenBao (the shipped secrets server) | MPL-2.0 |
| `drive` / `mc` | OtterIO and the `oc` CLI | Apache-2.0 |
| `cache` | Valkey | BSD-3-Clause |
| `vector_db` | Qdrant | Apache-2.0 |
| `directory` | Zitadel | AGPL-3.0-only (parts Apache-2.0/MIT) |
| `caddy` | Caddy | Apache-2.0 |
| `tables` | PostgreSQL (EDB binaries on Windows) | PostgreSQL License |
| `llm` | llama.cpp | MIT |
| `meet` | LiveKit | Apache-2.0 |
| `email` | Stalwart | AGPL-3.0-only (exact form NOT VERIFIED) |
| `dns` | CoreDNS | Apache-2.0 |
| `timeseries_db` | InfluxDB | MIT |
| `observability` | Vector | MPL-2.0 |
| `alm` / `alm_ci` | Forgejo and the Forgejo runner | GPL-3.0-or-later (NOT VERIFIED) |
| `clamav` | ClamAV | GPL-2.0-or-later |

The bundled cache copies are not current components: Qdrant 1.12.0 is
Apache-2.0, Valkey 8.1.5 is BSD-3-Clause, PostgreSQL 17.2.0 is the PostgreSQL
License, and the legacy Vault 1.18.2 copy is **BUSL-1.1**, non-production use
only. The shipped secrets server is OpenBao.

## What this means for a redistribution

General Bots itself is MIT. The AGPL/GPL components carry source-offer
obligations that an MIT notice does not satisfy; the MPL and Apache components
require their notices to travel with the binaries. Read the record before
building an installer — do not infer a licence from a component's category, and
do not copy the old "all Apache-2.0" summary that this page used to carry.

## Local models

Model files are not listed here. The on-device catalogue is
`botserver/crates/botsettings/src/on_device_ai/catalog.rs`; the embedding
service default is `all-MiniLM-L6-v2`, not a BGE model. Check the model card at
the pinned revision before shipping a model.
