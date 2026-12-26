# Hardware requirements and scaling 🟡 BETA

This page covers hardware requirements and horizontal scaling strategies for General Bots.

## Overview

General Bots is designed from the ground up to scale horizontally. The architecture supports:

- **Multi-tenancy**: Complete isolation between organizations
- **Regional sharding**: Data locality for compliance and performance
- **Database partitioning**: Efficient handling of high-volume tables
- **Stateless services**: Easy horizontal pod autoscaling

## Hardware and performance

- [Sharding Architecture](./sharding.md) - How data is distributed across shards
- [Hyperscale Cells and Regions](./hyperscale-cells.md) - Cell boundaries, partitioned outbox, connection tier and per-cell/region capacity model (#4617)
- [Multi-machine scale runbook](./multi-machine.md) - Cluster rollout, host channel, edge rendering and drain
- [Database Optimization](./database-optimization.md) - Schema design for billion-scale

## Key Concepts

### Tenant Isolation

Every piece of data in General Bots is associated with a `tenant_id`. This enables:

1. Complete data isolation between organizations
2. Per-tenant resource limits and quotas
3. Tenant-specific configurations
4. Easy data export/deletion for compliance

### Shard Architecture

```
┌─────────────────────────────────────────────────────────────┐
│                      Load Balancer                          │
└─────────────────────────┬───────────────────────────────────┘
                          │
        ┌─────────────────┼─────────────────┐
        │                 │                 │
        ▼                 ▼                 ▼
   ┌─────────┐       ┌─────────┐       ┌─────────┐
   │ Region  │       │ Region  │       │ Region  │
   │   USA   │       │   EUR   │       │   APAC  │
   └────┬────┘       └────┬────┘       └────┬────┘
        │                 │                 │
   ┌────┴────┐       ┌────┴────┐       ┌────┴────┐
   │ Shard 1 │       │ Shard 2 │       │ Shard 3 │
   │ Shard 4 │       │ Shard 5 │       │ Shard 6 │
   └─────────┘       └─────────┘       └─────────┘
```

### Database Design Principles

1. **SMALLINT enums** instead of VARCHAR for domain values (2 bytes vs 20+ bytes)
2. **Partitioned tables** for high-volume data (messages, sessions, analytics)
3. **Composite primary keys** including `shard_id` for distributed queries
4. **Snowflake-like IDs** for globally unique, time-sortable identifiers

## When to Scale

| Users | Sessions/day | Messages/day | Recommended Setup |
|-------|--------------|--------------|-------------------|
| < 10K | < 100K | < 1M | Single node |
| 10K-100K | 100K-1M | 1M-10M | 2-3 nodes, single region |
| 100K-1M | 1M-10M | 10M-100M | Multi-node, consider sharding |
| 1M-10M | 10M-100M | 100M-1B | Regional shards |
| > 10M | > 100M | > 1B | Global shards with Citus/CockroachDB |

## Quick Start

To enable sharding in your deployment:

1. Configure shard mapping in `shard_config` table
2. Set `SHARD_ID` environment variable per instance
3. Deploy region-specific instances
4. Configure load balancer routing rules

See [Sharding Architecture](./sharding.md) for detailed setup instructions.

## Capacity planning

- [Beginner's Guide: Buying Your First SBC](./buying-guide.md)
- [Mobile Deployment - Android & HarmonyOS](./mobile.md)

## Related

- [Configuration and deployment](../10-configuration-deployment/configuration-sources.md) — the settings that follow a sizing decision
- [Service-level objectives](./slo.md) — what the hardware has to sustain
- [Scaling and load balancing](../02-architecture-packages/scaling.md) — the application-level counterpart
