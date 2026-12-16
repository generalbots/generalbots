# Negative fidelity controls

The permanent negative controls are described in `../manifest.json` under
`negative_controls`. They are also executable offline from the Rust botcheck
`bottest-fidelity negative-controls` command and from
`scripts/botcheck/tests/office_fidelity_certification.rs`:

| Control | Deliberate break | Required rejection |
| --- | --- | --- |
| `NEG-DOCX-CHANGED-HEADER` | `word/header1.xml`: `FIN-204` → `FIN-999` | Header story, section relationship and changed token reported |
| `NEG-XLSX-WRONG-FORMULA` | `xl/worksheets/sheet1.xml` `F7`: `D7-E7` → `D7+E7`, cached `0` unchanged | Cell address, formula expression and stale cached value reported |
| `NEG-PPTX-SWAPPED-PICTURES` | `ppt/slides/_rels/slide6.xml.rels`: swap `image5.jpg` and `image2.jpg` targets | Slide, owning shape, relationship and resolved target hashes reported |

All three controls must fail nonzero even at similarity threshold `1.0`.
