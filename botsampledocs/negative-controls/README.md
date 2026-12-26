# Negative fidelity controls

The permanent negative controls are described in `../manifest.json` under
`negative_controls`. They are also executable offline from the Rust botcheck
`office-fidelity negative-controls` command and from
`scripts/botcheck/tests/regressions/office/office_fidelity_certification.rs`:

| Control | Deliberate break | Required rejection |
| --- | --- | --- |
| `NEG-DOCX-CHANGED-HEADER` | `word/header1.xml`: `FIN-204` → `FIN-999` | Header story, section relationship and changed token reported |
| `NEG-XLSX-WRONG-FORMULA` | `xl/worksheets/sheet1.xml` `F7`: `D7-E7` → `D7+E7`, cached `0` unchanged | Cell address, formula expression and stale cached value reported |
| `NEG-XLSX-FOLLOWER-ONLY` | `xl/worksheets/sheet1.xml`: remove D5's shared master expression, leaving E5 follower-only (`t="shared" si="0"`) | Follower-only cell, missing master expression and `si=0` reported |
| `NEG-PPTX-SWAPPED-PICTURES` | `ppt/slides/_rels/slide6.xml.rels`: swap `image5.jpg` and `image2.jpg` targets | Slide, owning shape, relationship and resolved target hashes reported |
| `NEG-PPTX-WRONG-OWNER-NOTES` | Two slides with identical visible title `Review`: swap their `notesSlide` relationship targets | Slide ownership, notes part, note text and unchanged visible title reported |
| `NEG-PPTX-WRONG-OWNER-COMMENTS` | Two slides with identical visible title `Review`: swap their `comments` relationship targets | Slide ownership, comment part, author names and comment text reported |
| `NEG-PPTX-LAYOUT-REDIRECT` | Redirect slide 1 from `slideLayout1.xml` (master A) to the same-named `Title Only` `slideLayout4.xml` (master B); slide XML, text and object counts stay identical | Owner part, relationship chain, layout target before/after and non-zero failure at threshold `1` reported; paired native PowerPoint renders are pending desktop PowerPoint |
| `NEG-XLSX-MISSING-CACHE-RELATION` | Remove the workbook `pivotCacheDefinition` relationship for `cacheId="0"` while the pivot table and cache parts remain | Targeted `pivot_cache` diagnostic naming `pivotTable1.xml`, `cacheId=0` and the missing cache relationship |
| `NEG-XLSX-CHARTSHEET-MISCLASSIFIED` | Re-type Chart2's workbook relationship from `/chartsheet` to `/worksheet` for `xl/chartsheets/sheet1.xml` | Targeted `chartsheet` diagnostic naming Chart2, the chartsheet part and the misclassification |
| `NEG-DOCX-SWAPPED-FOOTER` | Swap odd/even footer relationship targets in the three-section `sections_three_sections.docx` fixture with an inherited footer | Section binding diagnostic naming `section 2`, `pages 3-4`, `footer2.xml` and `footer3.xml` |
| `NEG-DOCX-EXTERNAL-HYPERLINK-TARGET` | Change the declared inert hyperlink target in `word/_rels/document.xml.rels` from `https://example.invalid/contract` to `https://example.invalid/tampered` | Relationship-graph diagnostic naming `word/document.xml` and both targets; the allowed inert hyperlink must never drift silently |

All negative controls must fail nonzero even at similarity threshold `1.0`.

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

Run one control alone with `--case <ID>` or every manifest control with the
full `negative-controls` command. The maintained Rust checks also run every
manifest control alone and inside the full 203-positive-control corpus
(200 workday files plus the 3 pinned complex starters) at threshold `1`.
The workday archive and local catalog are both hash-pinned in the manifest, and
`office_corpus_catalog_audit.rs` verifies all 200 Office entries against the
catalog hashes offline.

Before/after machine-readable results for the 203 positive controls, the three
core #4247 negative controls and one legitimate edited case per format
(including justified dependent XLSX cache updates) are committed in
`../results/4247/`. Similarity scores in those reports are diagnostic only;
semantic failures always produce a nonzero status.
