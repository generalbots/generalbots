# Drive Monitor 🟡 BETA

The Drive monitor scans OtterIO buckets, materialises bots into the work directory and recompiles changed script and knowledge files.

![Developer guide map](../assets/guides/dev-map.svg)

## Overview

`botserver/src/main_module/drive_monitors/` contains the startup and reconciliation logic: bucket discovery, tenant and organisation resolution, branch schema checks and per-bot processing.

## Architecture

| Stage | File under `main_module/drive_monitors/` |
|---|---|
| Start background monitors | `start_drive_monitors.rs` |
| Discover org buckets and workspaces | `process_org_bucket.rs` |
| Ensure tenant and organisation rows | `ensure_tenant_and_org.rs` |
| Ensure branch schema | `ensure_org_branches_schema.rs` |

## Implementation

### Core Components

Discovery reads `{org}.gborg` buckets, lists `.gbai/` workspaces and extracts bot names from object keys such as `{workspace}.gbai/{bot}.gbdialog/file.bas`. One bot row is created per discovered bot.

### Monitoring Process

For git-owned bots, `git_bot_monitor` pulls the bot's ALM repository on a 15-second cadence and materialises `.gbdialog` and `.gbot` into the work tree. Drive copies of those prefixes are archived rather than read. `.gbkb` and `.gbdrive` remain Drive-owned.

### File Type Handlers

| Prefix | Handling |
|---|---|
| `.bas` | Compiled to `.ast`; a changed script triggers recompilation. |
| `.gbkb` | Re-indexed into tenant-scoped collections. |
| `.gbtheme` | Loaded as theme assets. |
| `.gbot` | Prompt and configuration files, sourced from the repository. |

## Configuration

No port or path is hard-coded in this chapter; Drive credentials are resolved from Vault at runtime.

## Performance Considerations

Change detection avoids recompiling unchanged files. A fresh bootstrap takes longer than a steady-state reload because bots and schemas must be created first.

## Error Handling

A workspace discovered directly in Drive has no cloud workspace row until one is created; the monitor can auto-create the organisation and bots, but that is a separate table from the signup flow.

## Monitoring and Debugging

Monitor logs use the `[drive_monitor]` prefix. Check them when a bot does not appear or a script change is not reflected.

## Limits

- Git-owned scripts and prompts must be changed in the bot's repository, not in Drive.
- Work-directory files and `.ast` caches are artifacts, never sources.
- A bot without a channel prompt falls back to the generic prompt silently.

## Related

- [Chapter overview](./README.md) - Index of this chapter.

## See Also

- [.gbkb Package](../02-architecture-packages/gbkb.md) - Knowledge folder layout
- [Storage and Data](./storage.md) - Store ownership
- [Configuration](../10-configuration-deployment/drive.md) - Drive settings
