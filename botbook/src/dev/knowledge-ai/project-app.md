# Project App User Guide 🟡 BETA

The Project app is the web surface over `botproject`, which stores projects, tasks, resources and dependencies in PostgreSQL and serves them through REST routes.

![Developer guide map](../../assets/guides/dev-map.svg)

## Overview

`botproject::configure` registers both `/projects*` routes and `/api/projects*` aliases, so the suite and external callers reach the same handlers.

## Getting Started

| Action | Route |
|---|---|
| List projects | `GET /api/projects` |
| Create a project | `POST /api/projects` |
| Open one project | `GET /api/projects/:project_id` |
| Update status | `POST /api/projects/:project_id/status` |

## Working with Tasks

Tasks belong to a project. The app creates, updates, assigns and deletes them through the project routes; progress is written with `PUT /tasks/:task_id/progress`.

| Feature | Route |
|---|---|
| Tasks for a project | `GET /api/projects/:project_id/tasks` |
| Gantt chart | `GET /api/projects/:project_id/gantt` |
| Timeline | `GET /api/projects/:project_id/timeline` |
| Critical path | `GET /api/projects/:project_id/critical-path` |

## Task Dependencies and Resources

Dependencies are added and removed through `/tasks/:task_id/dependencies`; resources are created under `/projects/:project_id/resources` and assigned to tasks.

## Reports

The project service has export and analysis modules. Exported project data is produced by those handlers rather than by a separate report store.

## Integration with Other Apps

Project data is ordinary bot data: it can be queried from scripts and linked from Tasks and Calendar. See [Projects](./projects.md) for the data model and the [Project app](../../desktop/interface/apps/project.md) for UI details.

## Limits

- A task and its dependencies are scoped to a project; removing the project removes that scope.
- Import and export formats are defined by `botproject`; arbitrary file formats are not supported.
- No Gantt colour or duration default is specified here; the UI owns presentation.

## Related

- [Chapter overview](./README.md) - Index of this chapter.

## Related Topics

- [Task Management](../../desktop/interface/apps/tasks.md) - Task app integration
- [Calendar Integration](../../desktop/interface/apps/calendar.md) - Scheduling
- [Projects](./projects.md) - Data model
