# Negative fidelity controls

The permanent negative controls are described in `../manifest.json` under
`negative_controls`. They are also executable offline from the Rust botcheck
`bottest-fidelity negative-controls` command and from
`scripts/botcheck/tests/office_fidelity_certification.rs`:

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

All negative controls must fail nonzero even at similarity threshold `1.0`.
