# Template for Creating Templates (template.gbai) 🟡 BETA

`template.gbai` is the minimal meta-template used as a starting point for a new bot template.

## What it ships

| Concern | Source |
|---|---|
| Feature list | `bottemplates/bots/core/template.gbai/README.md` |
| Script | `template.gbdialog/send.bas` |
| Sample file | `template.gbdrive/template.docx` |

The directory is deliberately small: a README, one dialog script and one Drive sample. Copy it, rename the prefixes to the new bot name, then add the scripts and prompts the use case needs.

## Flow

```
copy template.gbai → rename .gbdialog / .gbot prefixes → add scripts and prompts → deploy
```

For git-owned bots the ALM repository is the source of truth; commit the new template there rather than editing a Drive copy.

## Limits

| Claim | Status |
|---|---|
| A generated project or scaffolding command | Not asserted; copying the directory is the documented starting point. |
| Required scripts | Only `send.bas` ships; a `start.bas` must be added when tools or KB are needed. |

## Related

- [BASIC Reference](../04-basic-scripting/README.md) — keyword surface.
- [Configuration overview](../10-configuration-deployment/README.md) — runtime settings.
- [Template Samples](./template-samples.md) — example conversations.
- [Bot Templates](./templates.md) — full inventory.
