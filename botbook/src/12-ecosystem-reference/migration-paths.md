# Data migration paths

Choose the destination by the kind of data you need to move.

| Data | Interface | Details |
|---|---|---|
| Application bundles | [Migration console](../07-user-interface/apps/migration.md) | [Migration routes](../08-rest-api-tools/generated/api-migration.md) |
| Users and groups | [SCIM provisioning](../08-rest-api-tools/scim-api.md) | [SCIM routes](../08-rest-api-tools/generated/api-scim.md) |
| Files | [Drive](../07-user-interface/apps/drive.md) | [File routes](../08-rest-api-tools/generated/api-files.md) |
| Knowledge documents | [`.gbkb`](../02-architecture-packages/gbkb.md) | [Retrieval settings](../10-configuration-deployment/context-config.md) |
| Microsoft services | [o365 connection and sync](../07-user-interface/apps/o365.md) | [Provider routes](../08-rest-api-tools/generated/api-o365.md) |
| Database changes | [Schema](./schema/index.md) | [Table definitions](./tables.md) |

For an upgrade or a move between hosts, see the [Dev migration guide](/dev/en/appendices/migration-guides.html). Verify recovery with the [restore runbook](../10-configuration-deployment/operations/runbook-restore-backup.md) before decommissioning the source.
