# Combined reference cases

This directory is reserved for the immutable combined fixtures:

- `DOCX-AGREEMENT-01.docx`
- `XLSX-CLOSE-01.xlsx`
- `PPTX-BOARD-01.pptx`

Status: `not-run-native-authoring-required`.

Each combined case must be authored, saved, reopened and checked in native
desktop Word, Excel or PowerPoint, stripped of personal metadata, licensed for
repository redistribution, and pinned with its own SHA-256 in
`../manifest.json`. Do not copy a hash from the existing complex starter
fixtures into these paths. The offline harness fails explicitly when a required
fixture is absent instead of substituting a simpler file.
