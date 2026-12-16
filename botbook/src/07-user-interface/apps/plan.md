# Plan 🟡 PREVIEW

> **Preview application.** Usable today, not yet part of the supported surface.


<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/plan-screen.svg" alt="Plan Interface Screen" width="960" height="600"></div></figure>

Plan is a board for tracking work in flight: what is being done, by whom, at what priority and how far along.

## What it does

| Capability | Detail |
|---|---|
| **Planning board** | A plan containing its work items |
| **Status** | Items move through stages — in progress, in review, completed |
| **Priority** | Items are ranked, including an urgent level |
| **Responsibility** | Each item has an owner |
| **Progress** | Items carry start information and a completion percentage |
| **Dates** | An item carries a start date and a deadline; a new item opens on today with a seven-day window |
| **New item draft** | **New Task** opens an unsaved editor; cancel, close, backdrop dismissal or Escape leave the board and the stored plan unchanged, and only Save sends the create request. A rejected create keeps the entered values for a retry |
| **Views** | The same items as a Kanban board, a Gantt timeline or a list. The timeline scrolls on its own, prints each row's start and end dates, and keeps the previous view when a redraw fails, offering a retry |
| **Comments** | Discussion attached to the item rather than to a separate thread |
| **Import and export** | **Export** downloads the plan as JSON. **Import** parses a chosen JSON file, validates every task (title, identifier, dates, progress, status, priority and lists) and previews the incoming task count before replacing the board; a malformed file, a malformed task (named by position) or a cancelled confirmation leaves the current plan, its local cache and pending sync unchanged |
| **Empty plan** | A deliberately empty plan reopens empty; no sample work is generated. The empty board offers a first-task action and a separate sample-work action that only runs on request |
| **Recovery** | Unreadable saved data is reported and left in place, without seeding or overwriting it; the user can retry the read or explicitly start a new plan |

> **Language note.** Some of the shipped board labels are in Portuguese (*Meu Plano*, *Em Andamento*, *Em Revisão*, *Concluído*, *Urgente*, *Responsável*). The empty and recovery states use the shared localization catalogs; the board labels listed here do not yet.

## Choosing between the planning apps

| App | Shape |
|---|---|
| **Plan** | A board of work items with status, priority and progress |
| [Goals](./goals.md) | Objectives and key results |
| [Project](./project.md) | Projects with phases and deliverables |
| [Tasks](./tasks.md) | Individual tasks, including AI execution |

## Opening it

Plan is a **preview** application. Turn on the **Preview** switch in the left sidebar, then open **Plan** from the app menu.

## See Also

- [Goals](./goals.md) - OKR tracking
- [Project](./project.md) - Phases and deliverables
- [Apps overview](./) - Stability classification for the whole suite
