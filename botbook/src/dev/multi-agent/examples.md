# Examples 🟡 BETA

These examples describe shapes of generated apps: tables, sources and automation, all produced by the same classify–compile–execute path.

![Developer guide map](../../assets/guides/dev-map.svg)

## Example shapes

| Scenario | Tables typically declared | Automation |
|---|---|---|
| Cellphone store CRM | customers, devices, sales | follow-up schedule |
| Restaurant reservations | customers, bookings, tables | reminder schedule |
| Property management | properties, tenants, contracts | due-date handler |
| Gym membership | members, plans, check-ins | renewal schedule |
| Event planning | events, attendees, tasks | reminder schedule |
| Medical clinic | patients, appointments, records | confirmation handler |
| Inventory system | items, movements, suppliers | low-stock schedule |

## Execution Steps

Every scenario follows the same flow.

1. Describe the app in the Designer or Automations surface.
2. Classify the intent at `POST /api/autotask/classify`.
3. Compile a plan at `POST /api/autotask/compile` and review it.
4. Execute at `POST /api/autotask/execute`.
5. Inspect sources and tables, then refine through [Designer](./designer.md).

## Complexity Guide

| Complexity | What changes |
|---|---|
| Low | One table, no dependencies |
| Medium | Several tables with relationships and a schedule |
| High | Multiple apps sharing tables, approval-gated actions |

## Tips for Better Results

State the entities and their relationships explicitly. Name the schedule or event you want, and review the compiled plan before executing it.

## Limits

- These are illustrative shapes, not shipped templates; no template id is asserted.
- Generated sources depend on the compiled features and the product profile.
- No example creates a credential or a channel connection; those are configured separately.

## Related

- [Chapter overview](./README.md) - Index of this chapter.

## Next Steps

- [Task Workflow](./workflow.md) - How tasks execute
- [App Generation](./app-generation.md) - Technical details
- [Data Model](./data-model.md) - Table structure
