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

## Pinned inputs, solo/full-corpus runs and results

The DOCX and XLSX controls use the exact pinned workday files in
`../fixtures/` (`FIN-204 Fee review.docx` SHA-256
`9c3fe74a88f3e699e087ff08958c0099f7eee7b232e41a972d9f9052694190fa` and
`FIN-204 Daily review.xlsx` SHA-256
`ae68d63653ee2b02f5f37281b97446e4f5641f55715b957429e5cfc61e84a9d7`).
The 200-file fallback archive is pinned at
`../fixtures/sample-workdays-10x10.zip` SHA-256
`6346bc44f0427e5e46ac377ffafd79f1e20552a5bd896fd4d9793acc93790084`.
A missing local fixture fails explicitly; no synthetic replacement is used.

Run one control alone with `--case <ID>` or all three together with the full
`negative-controls` command. The maintained Rust checks also run every control
alone (at threshold `0`) and inside the full 203-positive-control corpus
(200 workday files plus the 3 pinned complex starters) at threshold `1`.

Before/after machine-readable results for the 203 positive controls, the three
negative controls and one legitimate edited case per format (including
justified dependent XLSX cache updates) are committed in `../results/4247/`.
Similarity scores in those reports are diagnostic only; semantic failures
always produce a nonzero status.
