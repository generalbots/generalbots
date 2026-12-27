# Independent Microsoft Project desktop fixture provenance

- Upstream: `EvotecIT/OfficeIMO`
- Repository: https://github.com/EvotecIT/OfficeIMO
- Pinned commit: `47945f31d530c301f9fbcf4994914d0e995589ff`
- Source files:
  - `Sources/OfficeIMO.Project.Tests/Fixtures/Project2024/delivery.mpp`
  - `Sources/OfficeIMO.Project.Tests/Fixtures/Project2024/delivery.xml`
- Producer: Microsoft Project 16.0, build 16.0.20326.20144 (declared in the
  OfficeIMO `Project2024/manifest.json` and in the reference XML `BuildNumber`).
- License: MIT (OfficeIMO repository license; see `OFFICEIMO-LICENSE.txt`).
- Content: synthetic schedule, no customer or third-party project data.
- SHA-256:
  - `mpp14-desktop-delivery.mpp`: `c18f06f32a44ce4285db7e7fdb977430f050c4e9c3c3eceadb58e231c087b610`
  - `mpp14-desktop-delivery.reference.xml`: `9379fe495d2bb58acbee37b9156cbd8237f1bf88d895c0cbf78ab7a51c93cd1b`

`mpp14-nested.mpp` remains the decoder-authored synthetic fixture. The
`mpp14-desktop-delivery` pair is the independent Microsoft Project-authored
control used by `mpp_reader_integration`.
