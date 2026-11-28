# Lead Scoring Keywords 🟡 BETA

Lead scoring keywords are available with the `people` feature.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## What it does

The CRM registration exposes `SCORE LEAD`, `GET LEAD SCORE`, `QUALIFY LEAD`, `IS QUALIFIED`, `UPDATE LEAD SCORE`, `SET LEAD SCORE` and `AI SCORE LEAD`.

## Keyword → effect

| Keyword | Effect |
|---|---|
| `SCORE LEAD` | Score a lead |
| `GET LEAD SCORE` | Read a stored score |
| `QUALIFY LEAD` | Test against a threshold |
| `UPDATE LEAD SCORE` | Adjust a score |
| `AI SCORE LEAD` | Model-assisted scoring |

## Limits

- Registered at `crates/botbasic_data/src/keywords/crm/score_lead/score_lead_keyword.rs`; it is not part of the closed generator catalog, so the runtime help is authoritative for its arguments.
- Available only when the `people` Cargo feature is enabled (`botserver/src/basic/keywords/mod.rs`).
- These names are not in the generator catalog, so this page does not publish argument order or default thresholds.

## Related

- [SEND TEMPLATE](./keywords.md)
- [SET SCHEDULE](./keyword-set-schedule.md)
- [ON Keyword](./keyword-on.md)
- [GET / POST](./keywords-http.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)
