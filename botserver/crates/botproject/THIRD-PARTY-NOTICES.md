# Third-party notices for `botproject`

## Native Microsoft Project (`.mpp`) reader/writer

| Crate | Version | License | Upstream | Source |
|---|---|---|---|---|
| `alterion-mpp-parser` | `0.2.0` | Apache-2.0 | <https://github.com/Alterion-Software/Alterion-mpp-parser> | vendored at commit `bbcd93fab4ab9ac959884cd39735ecfdb1fa7914` |

`alterion-mpp-parser` 0.2.0 is a local, read-only-by-default parser and MPP14
writer for the Microsoft Project OLE Compound File table layout. It is
vendored under `3rdparty/alterion-mpp-parser` because crates.io publishes only
the read-only 0.1.1; the 0.2.0 upstream source adds the writer. It is declared
in the workspace `Cargo.toml` and consumed by `botproject` with
`alterion-mpp-parser = { workspace = true }`. Its runtime dependencies are the
already-locked `cfb 0.14.0`, `chrono` and `uuid`.

The Apache-2.0 license is on the workspace allowlist in `deny.toml`. Local
Apache-2.0 section 4(b) changes are recorded in
`3rdparty/alterion-mpp-parser/VENDORED.md`: the Microsoft Project timestamp
epoch was corrected to 1983-12-31 (day 1 = 1984-01-01) and the resource-name
key `739` fallback was restored. The upstream writer remains unverified against
Microsoft Project desktop, and native `.mpp` writing remains **unadvertised**
(`MPP_NATIVE_WRITE_VERIFIED=false`) until a recorded Microsoft Project desktop
round trip exists (#4266); the writer is evaluated only through the candidate
seam and independent container reader. ProjectLibre 1.9.8/MPXJ compatibility
post-processing (presentation storage, table property slots, assignment
variable entries and calendar day layout) lives in General Bots at
`botserver/crates/botproject/src/export/mpp_compat.rs`, not in the vendored
crate, so upstream parser updates remain drop-in.

No additional crate or license is required for the MPP14 writer evaluation:
the vendored crate already uses only the locked `cfb 0.14.0`, `chrono` and
`uuid` dependencies. Candidate output passes the independent container reader,
MPXJ/ProjectLibre oracle and General Bots cold reopen tests, but no production
native-save scope is exposed while the Microsoft Project desktop round trip is
unproven; export errors stay truthful (`unsupported_format`, preflight and
Project XML action).

The dependency's end-to-end proof fixtures live in
`botserver/crates/botproject/tests/fixtures/mpp/` with their reference XML and
manifest. `mpp14-nested.mpp` is decoder-authored synthetic coverage;
`mpp14-desktop-delivery.mpp` and its reference XML come from
`EvotecIT/OfficeIMO` Project2024 at commit
`47945f31d530c301f9fbcf4994914d0e995589ff` (MIT; see the fixtures folder),
authored by Microsoft Project 16.0.20326.20144. Future fixture edits require a
reviewed replacement in this directory and updated manifest hashes.

The fixture directory is an immutable checked-in release input: there is no Node.js/npm fixture generator;
release artifacts are reviewed files, not generated during the build.
