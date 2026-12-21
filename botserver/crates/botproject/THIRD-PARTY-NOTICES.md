# Third-party notices for `botproject`

## Native Microsoft Project (`.mpp`) reader

| Crate | Version | License | Upstream | Locked checksum |
|---|---|---|---|---|
| `alterion-mpp-parser` | `0.1.1` | Apache-2.0 | <https://gitlab.com/Alterion-Software/alterion-mpp-parser> | `040109c4fed35c6d8e7cb8cb4160933fa2927b8f21631266853cd2377a67adfe` |

`alterion-mpp-parser` 0.1.1 is a local, read-only parser for the MPP14 OLE
Compound File table layout. It is a crates.io registry dependency declared in
the workspace `Cargo.toml` (`alterion-mpp-parser = "0.1.1"`) and consumed by
`botproject` with `alterion-mpp-parser = { workspace = true }`. Its only
runtime dependencies are the already-locked `cfb 0.14.0` and `chrono`.

The Apache-2.0 license is on the workspace allowlist in `deny.toml`. No source
patches are carried. The crate does not write `.mpp` files; native write stays
unavailable until a separate desktop round-trip proof exists (#4266).

The dependency's end-to-end proof fixtures live in
`botserver/crates/botproject/tests/fixtures/mpp/` with their reference XML and
manifest. The crate's own synthetic end-to-end tests were also used to verify
the table stream layout while authoring these fixtures. The fixtures are
reviewed, immutable checked-in OLE Compound Files validated by the manifest
SHA-256 entries and `mpp_reader_integration` tests — never renamed XML. There
is no Node.js/npm fixture generator; future fixture edits require a reviewed
replacement in this directory and updated manifest hashes.
