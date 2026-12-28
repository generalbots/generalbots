# Translation

Translation creates a draft, detects its source language, applies selected
glossary terms while segments are reviewed, and keeps approved versions
restorable and exportable. Drafts, glossaries, versions, and spend are scoped
to the signed-in translation owner.

## Sample data

The branch `translation` sample module seeds one deterministic glossary with
the `invoice → fatura` and `ledger → livro razão` terms, one three-segment
draft with a visible glossary mismatch, one approved version snapshot, and a
zero-cost daily spend row. UUIDv5 row IDs are derived from the selected branch;
rerunning the module is idempotent and makes no provider or paid-model call.
