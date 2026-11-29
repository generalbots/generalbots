# .gbai Architecture 🟡 BETA

A `.gbai` directory is the unit that groups a bot's prompts, scripts, knowledge and files under one workspace prefix.

<img src="../../assets/02-architecture-packages/package-structure.svg" alt="Layout of a .gbai package and its sibling .gbot, .gbdialog, .gbkb and .gbdrive directories.">

## Layout

```
{workspace}.gbai/
├── {bot}.gbot/        channel prompts
├── {bot}.gbdialog/    BASIC tool scripts
├── {bot}.gbkb/        knowledge documents
└── {bot}.gbdrive/     user files and media
```

An org workspace (`{org}.gborg`) can hold several bots in one `.gbai` prefix; there is no per-bot bucket in that layout. The drive monitors in `botserver/src/main_module/drive_monitors/` discover bots from object keys such as `{workspace}.gbai/{bot}.gbdialog/file.bas`.

## Source of truth

| Prefix | Git-owned bots | Legacy/local bots |
|---|---|---|
| `.gbot`, `.gbdialog` | Bot ALM repository, pulled every 15 s | Work directory |
| `.gbkb`, `.gbdrive` | Drive (OtterIO) | Drive (OtterIO) |

A change made directly in Drive to a git-owned prefix is archived, not used. The boot path recovers orphaned `.gbot` prompts; see the root `AGENTS.md`.

## Templates

Shipped starting points live in `bottemplates/bots/**/*.gbai` and are deployed during bootstrap. Each carries a `README.md` and the prefixes it needs; [Bot Templates](./templates.md) indexes them.

## Limits

| Claim | Status |
|---|---|
| One bucket per bot | Not the org-workspace layout described above. |
| Manifests or build files inside `.gbai` | Not asserted; the package is a directory tree. |
| Automatic URL per folder | Not asserted; bots are discovered by the drive monitors. |
| Exact collection or file limits | Read [System Limits](../../admin/deploy/system-limits.md) before quoting a number. |

## Related

- [.gbdialog Dialogs](./gbdialog.md) — the script prefix.
- [Bot content packages](./architecture.md#bot-content-packages) — the full prefix map (merged into Architecture Overview).
- [Drive settings](../../admin/deploy/drive.md) — where buckets are configured (Admin guide).
