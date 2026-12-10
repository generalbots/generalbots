# Updating Components 🟡 BETA

Stack components move when `botserver/3rdparty.toml` moves. The manifest is
the single provenance record: each component entry names a versioned URL, the
local filename and the SHA-256 digest for every platform the installer
supports (`url`/`sha256`, `url_win`/`sha256_win`, `url_arm64`/`sha256_arm64`).
The installer reads that entry; nothing else carries a version constant except
the llama.cpp fallback in `botserver/crates/botcorepkg/src/installer/llama.rs`.

## The update model

1. **Pins, not latest.** A component upgrades only when its entry in
   `3rdparty.toml` changes. `latest` is not a pin and an empty digest is a
   declared gap.
2. **One download, cached.** Files land in `botserver-installers/`
   (`cache_settings.cache_dir`). A reinstall reuses the cached archive; deleting
   the file forces a fresh download.
3. **Digest before execution.** `scripts/check_component_checksums.py` checks
   every entry and fails on a missing or malformed digest. The same gate runs in
   the security workflow, so a pin cannot land unverified.
4. **Platform selection is explicit.** Windows wins over arm64, arm64 wins over
   x86_64, and a missing variant falls back to the x86_64 asset
   (`select_url`). A variant with no published checksum — Linux arm64
   llama.cpp, the BotModels pythonbox — skips verification and says so in the
   manifest comment.

## Changing a pin

```bash
# 1. Pick the release and its published checksum.
#    The manifest keeps one entry per component; update every platform
#    variant the component ships, not just the current host.

# 2. Edit botserver/3rdparty.toml: url, filename and sha256 (plus
#    url_win/url_arm64 and their digests when the asset exists).

# 3. Prove the record before installing it.
python3 scripts/check_component_checksums.py

# 4. Install the component on a disposable host and read its health probe.
botserver install <component-id>
```

There is no `botserver update <component>` subcommand. `botserver version --all`
prints the botserver version, build target, the installed component **ids** and
Vault connectivity — not each component's version; the pin in `3rdparty.toml`
is the version. If a release note tells you to run an update command, the note
is wrong.

For llama.cpp, also keep the fallback in step: `LLAMA_CPP_VERSION` in
`installer/llama.rs` names the CPU pin used when `get_llama_cpp_url()` cannot
match a platform variant. The `3rdparty/llm_releases.json` catalog is a
provider/model catalogue for the cloud UI, not a second binary manifest; do not
treat it as the place to change a llama.cpp download.

## llama.cpp variants

The LLM component is the one place where the pin differs by platform:

| Platform | Pin | Variant |
|---|---|---|
| Linux x86_64 | b7345 | CPU (`llm`) and Vulkan (`llm_linux_vulkan`) |
| Linux arm64 | b12189 | CPU tarball; no upstream checksum, verification skipped |
| Linux s390x | b7345 | CPU |
| macOS arm64 / x64 | b7345 | CPU archives |
| Windows x64 | b12483 | CPU, CUDA 12.4, CUDA 13.5, Vulkan |

Windows releases also fetch the matching `cudart_win_cuda12` or
`cudart_win_cuda13` runtime, so a CUDA toolkit is not a host prerequisite.
b12483 is deliberate: b7345 cannot open newer model architectures on Windows.

## What an update does not change

- **Data layout.** `data/<component>/`, `conf/`, `logs/<component>/` and
  `bin/<component>/` keep their names. A component that renamed its directory
  is a migration, not an update.
- **Generated configuration.** Vault's `config.hcl`, the Corefile and zone, the
  Caddyfile, the mail config and the LiveKit config are rendered from the
  installer; replacing a binary does not rewrite them.
- **PostgreSQL schema.** Migrations are applied by botserver at boot. Swapping
  the PostgreSQL binary does not apply them, and swapping botserver back does
  not roll them back.

## Updating OtterIO (Drive)

OtterIO is the `drive` component. The pin is the `RELEASE.2026-11-25T20-30-00Z`
entry in `3rdparty.toml` (Linux amd64/arm64 and the Windows executable), with
a published SHA-256 for each asset. Change the URL, filename and digest, run
`python3 scripts/check_component_checksums.py`, and reinstall the component on
a test host.

OtterIO keeps its data under `data/drive/` and its configuration under
`conf/drive/`. The health probe is
`curl --cacert conf/drive/certs/CAs/ca.crt https://127.0.0.1:9100/otterio/health/live`;
the admin console is on 9101. A drive update is not a bot migration: the
`{org}.gborg` buckets and their `.gbai` trees are data, not binaries.

## Verifying and rolling back

Health is a probe, not a process count: each registration carries a
`check_cmd` (Vault on 8200, PostgreSQL on 5432, the LLM on 8081/8082, OtterIO on
9100, Vector on 8686) and the install fails when the probe does not answer.

Keep the previous binary and UI tree next to the live ones before an update.
Rollback swaps them back and restarts; a release that included a migration
becomes a restore instead. The Ops edition's release process, staged rollout
and rollback runbooks own the exact commands; the legacy copies are
[Backup and recovery](./backup-recovery.md) and
[Troubleshooting](./troubleshooting.md).

## Offline and air-gapped installs

Pre-place the exact filenames from `3rdparty.toml` in
`botserver-installers/` on the target host. The installer trusts a cached file
whose digest matches the manifest and never contacts the network. A filename
that differs by one character is a cache miss, and the install tries to
download.

## See also

- [Component reference](./component-reference.md) — ids, pins, ports and paths
- [Backup and recovery](./backup-recovery.md) — what to snapshot before a change
- [Security auditing](./security-auditing.md) — supply-chain and vulnerability checks
