# Tools 🟡 PREVIEW - Security

<img src="../../../assets/suite/tools-screen.svg" alt="Security tools screen">

<img src="../../../assets/guides/desktop-map.svg" alt="Where security tools fit in the General Bots desktop">

> **Not a launcher app.** Tools is a security dashboard page without a catalogue entry.

<!-- botbook:not-an-app reason="security dashboard without a catalogue entry" -->

## What it is

Tools documents the security dashboard vocabulary; it is not a registry app and has no tile of its own.

## Open it

There is no `tools` id in `all_apps()`, so **Start** cannot launch it. The security surfaces that do ship are [Admin](./admin.md), [Compliance](./compliance.md) and the [Compliance API](./compliance-api.md).

## Do this

| Task | Where to go |
|---|---|
| Users, groups and RBAC | [Admin](./admin.md) |
| Compliance scan and evidence | [Compliance](./compliance.md) |
| Compliance endpoints | [Compliance API](./compliance-api.md) |
| Role rules | [RBAC overview](../../../admin/security/rbac-overview.md) |
| Suite overview | [Suite apps](./README.md) |

1. Open [Admin](./admin.md) for the shipped user and group controls.
2. Open [Compliance](./compliance.md) for the shipped audit and evidence controls.
3. Use the [Compliance API](./compliance-api.md) when calling the endpoints directly.

## Limits

- No `tools` registry entry, launcher tile or `botui/ui/suite/tools/` module exists, so no button is attributed to this page.
- The screen SVG is illustrative; controls are documented only on the apps above.

## Related

- [Suite apps](./README.md)
- [Admin](./admin.md)
- [Compliance](./compliance.md)
- [Compliance API](./compliance-api.md)
- [RBAC overview](../../../admin/security/rbac-overview.md)
