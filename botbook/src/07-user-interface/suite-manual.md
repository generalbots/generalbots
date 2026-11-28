# General Bots Suite - User Manual 🟡 BETA

**What it is.** A task map for the apps in the suite shell. Each app opens as a window inside the shell; the launcher lists the apps registered for the current product.

**Open it.** Start the suite service and open the shell. Choose **All Apps** in the launcher to list the registered apps.

**Do this.** Pick an app, work in its window, and use **Chat** when you want the assistant to act on the same information.

**Limits.** App availability is decided by the registry and product configuration. A page describing an app does not mean that app is enabled in your edition.

![Desktop app map: Chat, Office, Tasks, Meet, Work apps, Settings and Help](../assets/guides/desktop-map.svg)

## Welcome to General Bots Suite

The suite is a shell plus app windows. The shell draws the title bar, sidebar, taskbar and launcher; apps supply their own content windows. Theme, language and window state belong to the shell.

## Part I: Getting Started

### Opening the Suite

1. Open a browser on a machine that can reach the suite service.
2. Use the address of your own deployment.
3. Sign in when the product requires it; the login service is the only domain that serves sign-in.

### Your First Look

The shell shows a title bar, a sidebar for conversations and quick files, a taskbar, and a content area where the default app opens. The catalog names the taskbar controls **Start**, **Search...**, **Notifications** and **Lock screen**.

### The Apps Menu

**All Apps** lists the registered apps. The registry gives each one an id, title, category, status and owner; the locale catalog supplies the navigation labels such as **Chat**, **Drive**, **Tasks**, **Mail**, **Calendar**, **Meet**, **Settings** and **Admin**.

| Category | Apps named in the registry |
|---|---|
| AI | Chat, Research, Automations, Memory, Video AI |
| Office | Mail, Calendar, Meet, Docs, Sheets, Slides, Paper, Tasks |
| Business | CRM, People, Campaigns, Lists, Billing, Products, Tickets |

## Part II: Chat - Your AI Assistant

### What Chat Does

Chat streams answers as they are written, accepts attachments and shows suggestions for the next turn. Tool activity appears as blocks in the answer.

### How to Use Chat

1. Open **Chat** from the launcher.
2. Type in the composer (`Type your message...`).
3. Choose **Send** and read the reply before sending anything else.

### Voice Input

The catalog defines a voice-conversation mode with listening, thinking and speaking states. Use the composer's voice control where the product exposes it.

### Quick Suggestions

Suggestion buttons come from the session's suggestion set. Choosing one sends that text as the next user message.

### Keyboard Shortcuts for Chat

Use the shell shortcuts listed in Part XV. Chat does not define a separate private shortcut table in this repository.

## Part III: Drive - File Management

### What Drive Does

Drive stores files in the bot's Drive packages. It is the surface for uploads, folders, search and attaching a file to a conversation.

### The Drive Interface

The catalog names **My Drive**, **Shared with me**, **Recent**, **Starred** and **Trash** as Drive views. The file list can be sorted by **Name**, **Date**, **Size** and **Type**.

### Creating and Uploading

Use **Upload** to add files and **New Folder** to group them. The drop target is labelled `Drop files here to upload`.

### Working with Files

Select a file to see its actions. **Use in chat** attaches it to the current conversation.

### View Options

Switch between **Grid View** and **List View**; search with **Search files...**.

### Keyboard Shortcuts for Drive

No Drive-only shortcut set is published here; use the shell shortcuts in Part XV.

## Part IV: Tasks - LLM-Powered Execution

### What Tasks Does

Tasks turns a goal into a plan of steps, runs those steps and reports the outcome. It is registered in the office category.

### The Tasks Interface

Open **Tasks** from **All Apps**. The window shows the task list and the plan for the selected task.

### Creating an Task

1. Open **Tasks**.
2. Describe the goal in plain language.
3. Review the plan before running it.

### Understanding the Plan

A plan is a sequence of steps with a status. The activity vocabulary uses `started`, `completed`, `failed` and `needs_input`.

### Execution Modes

A task runs immediately or on a schedule; scheduled jobs live under the bot's `.gbdialog/schedulers/` folder.

### Monitoring Tasks

Read the status of each step and the final outcome. Use the monitoring app for service health if a task stalls.

### Approvals & Decisions

A step needing a decision reports `needs_input`. Resolve the decision before starting another run.

### Creating Tasks from Chat

Ask the assistant in Chat to create the task. The chat surface uses the action model described in [App Action Model](./app-action-model.md).

## Part V: Mail - Email Management

### What Mail Does

Mail is the registered office app for email. Availability depends on the build features compiled into botserver.

### The Mail Interface

Open **Mail** from **All Apps**. The window lists messages and a reading pane.

### Reading Email

Select a message in the list to read it in the pane. Use the list filters to narrow the view.

### Composing Email

Start a new message, address it, write the body and send. Do not paste credentials into a message.

### Email Folders

Folders group messages by state or project. The exact folder set depends on the connected account.

### Email Actions

Reply, forward and archive are ordinary message actions. Confirm a recipient before sending.

## Part VI: Calendar - Scheduling

### What Calendar Does

Calendar is the registered office app for events and scheduling.

### The Calendar Interface

Open **Calendar** from **All Apps**. The window shows the calendar grid and the selected event's detail.

### Creating an Event

1. Open **Calendar**.
2. Choose a slot.
3. Enter the event details and save.

### Event Details

An event carries a title, a time and participants. Keep the time zone explicit.

### Calendar Views

Switch between the available views from the calendar toolbar. Do not quote a fixed list of view names: check the app's own markup.

### Keyboard Navigation

Use the shell shortcuts in Part XV; the calendar registers no separate shortcut table here.

## Part VII: Meet - Video Calls

### What Meet Does

Meet is the registered office app for meetings. It uses the local LiveKit client library shipped with the suite.

### Starting a Meeting

Open **Meet** from the launcher and start or join a meeting from its window.

### The Meeting Interface

The window shows the participant area and the meeting controls.

### Meeting Controls

Use the on-screen controls for microphone, camera and call state. The catalog includes recording labels such as **Record Meeting** and **Recordings**.

### Screen Sharing

Start sharing from the meeting controls. Stop sharing when finished; no background capture continues after the call ends.

### AI Features in Meetings

Meeting notes and minutes belong to the related apps. Do not claim an unregistered meeting feature.

## Part VIII: Paper - AI Writing

### What Paper Does

Paper is the registered office app for AI-assisted documents.

### The Paper Interface

Open **Paper** from the launcher. The window shows the document and its writing controls.

### Creating a Document

Create a new document in the app, then write or ask the assistant to draft.

### Formatting Toolbar

The toolbar formats the selected text. Use local controls rather than pasting remote HTML.

### AI Writing Assistant ✨

Ask for a draft or a rewrite in the document. Review the result before saving.

### Auto-Save

The document app saves its own state. Keep important content in Drive as well.

## Part IX: Research - AI Search

### What Research Does

Research is the registered AI app for search over knowledge sources.

### The Research Interface

Open **Research** from the launcher. The window shows the query field and the results.

### Search Modes

Choose the mode that matches your question. The current mode names are defined in the app's own markup; do not guess them.

### Using Research

Ask a focused question, read the answer, and verify it against the source document.

### Collections

Collections group sources. Put related documents together to keep answers grounded.

### Pro Tips

Ask one question at a time and include the document's own vocabulary in the query.

## Part X: Analytics - Reports & Insights

### What Analytics Does

Analytics is the registered app for reports and measures. It is distinct from the Monitoring operations window.

### The Analytics Interface

Open **Analytics** from **All Apps**. The window shows the configured reports.

### Key Metrics

Read the labels in the report itself. Do not copy sample numbers from documentation.

### Time Ranges

Choose the range in the report controls; the range is part of the query, not a page setting.

### Exporting Data

Use the report's own export action. Treat exported data as sensitive.

## Part XI: Designer - Visual Dialog Builder

### What Designer Does

Designer is the registered office app for building dialogs visually.

### The Designer Interface

Open **Designer** from the launcher. The window shows a canvas and a block palette; the app loads its canvas with JavaScript and its file operations through HTML fragments.

### Building a Dialog

1. Open the canvas.
2. Add a block.
3. Connect it to the next step.
4. Save the dialog.

### Block Types

The available blocks are defined by the app's palette. Confirm a block name in the markup before documenting it.

### Example: Simple Greeting Dialog

A greeting dialog uses a `TALK` step with a welcome sentence. Keep the text in the bot's locale catalog when it is UI-visible.

### Keyboard Shortcuts in Designer

Use the shell shortcuts in Part XV. Designer does not publish a separate shortcut table here.

## Part XII: Sources - Prompts & Templates

### What Sources Does

Sources is the discovery surface for repositories, apps, prompts, templates and MCP servers. Its catalog subtitle is `Repositories, Apps, Prompts, Templates & MCP Servers`.

### The Sources Interface

Open **Sources** from **All Apps**. The window has tabs for each source family.

### Tabs Explained

| Tab | Content |
|---|---|
| Repositories | Connected repositories with **Connect** and **Browse** actions |
| Apps | Installable apps with **Install** and **Open** |
| Prompts | Reusable prompts with **Use** and **Copy** |
| Templates | Templates with **Preview** and **Use Template** |
| MCP Servers | Servers with **Connect** and **Configure** |

### Using a Prompt

Open the Prompts tab, choose a prompt and use **Use** or **Copy**.

### Installing a Template

Preview the template, then choose **Use Template**. Confirm what files it brings into the bot.

### Available Models

The Models tab lists providers and context information. Model names shown there come from the running deployment, not from documentation.

## Part XIII: Tools - System Utilities

### Compliance Scanner

The compliance app is registered as a business app. Run its scan from its own window and read the findings there; do not invent a scanner result.

## Part XIV: Settings

### Accessing Settings

Choose **Settings** from the launcher or sidebar. Personal settings are separate from the Admin Panel.

### Setting Categories

The catalog lists **General**, **Account**, **Profile**, **Notifications**, **Privacy**, **Security**, **Language** and **Theme**, plus **Integrations** and **AI accounts**. Save with **Save Changes**.

## Part XV: Keyboard Shortcuts Reference

### Global Shortcuts

The shell exposes Alt+1 for Chat in the single-page shell. No other global shortcut table is verified here.

### Common Shortcuts

Use browser shortcuts for navigation and the shell's own controls for switching apps. Do not document an unverified chord.

## Part XVI: Tips & Best Practices

### Daily Workflow

Open Chat, check the sidebar history, use Drive for files and switch apps from the launcher.

### Productivity Tips

Attach a file with **Use in chat** instead of copying its contents into a message.

### Getting Help

Check the troubleshooting appendix, then the botserver log. See also [How To... Tutorials](./how-to/README.md).

## Appendix A: Troubleshooting

### Common Issues

| Symptom | First check |
|---|---|
| App missing | Registry status and product configuration |
| Chat silent | API service and session |
| File missing | Drive path and upload |

### Error Messages

Read the structured error text and its code. Do not guess a hidden setting from a message.

## Appendix B: Glossary

| Term | Meaning |
|---|---|
| Shell | Window manager, sidebar and taskbar around the apps |
| App | A registered window loaded into the shell |
| Bot | A Drive package with config, dialogs, knowledge and files |
| Activity block | A rendered step in an assistant answer |
| Consent card | A pending VM permission decision |

## Related

- [Chapter overview](../07-user-interface/README.md)
- [App Action Model](./app-action-model.md)
- [Monitoring Dashboard](./monitoring.md)
- [How To... Tutorials](./how-to/README.md)
