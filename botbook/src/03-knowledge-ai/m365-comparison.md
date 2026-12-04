# Enterprise Platform Migration 🟡 BETA

<img src="../assets/feature-parity-flow.svg" alt="Feature Parity Flow" style="max-height: 400px; width: 100%; object-fit: contain;">

General Bots provides complete feature parity with enterprise cloud productivity suites while offering significant advantages: self-hosting, open source licensing, no per-user fees, and native AI integration.

## Migration Overview

<img src="../assets/api-comparison-matrix.svg" alt="API Comparison Matrix" style="max-height: 500px; width: 100%; object-fit: contain;">

Organizations evaluating self-hosted alternatives find General Bots delivers equivalent functionality with full data sovereignty. The sections below map common enterprise APIs to their General Bots equivalents.

## API Endpoint Mapping

### Mail and Communication

Enterprise mail APIs handle sending, receiving, and managing email. General Bots provides the same capabilities through Stalwart Mail Server and BASIC keywords.

| Enterprise API | General Bots Equivalent | Implementation |
|----------------|------------------------|----------------|
| Messages endpoint | Stalwart IMAP/JMAP | Full mailbox access |
| Send mail endpoint | `SEND MAIL` keyword | `SEND MAIL TO email SUBJECT s BODY b` |
| Mail folders | Stalwart folders | Standard IMAP folders |
| Attachments | File keywords | `READ`, `WRITE` with attachments |

The BASIC syntax is straightforward:

```basic
SEND MAIL TO "client@company.com" SUBJECT "Report Ready" BODY report_content
```

For receiving mail, configure webhooks or use scheduled scripts to process incoming messages through the Stalwart API.

### Calendar and Scheduling

Calendar APIs manage events, appointments, and scheduling. General Bots integrates CalDAV with the `BOOK` keyword.

| Enterprise API | General Bots Equivalent | Implementation |
|----------------|------------------------|----------------|
| Calendar events | Calendar API | `/api/calendar/events` |
| Create event | `BOOK` keyword | `BOOK "Meeting" AT datetime` |
| Calendar view | Calendar range query | Date-filtered event retrieval |
| Free/busy lookup | Availability API | Schedule availability |

Schedule appointments conversationally:

```basic
TALK "When would you like to schedule your appointment?"
HEAR appointment_time AS DATE
BOOK "Consultation" AT appointment_time
TALK "Your appointment is confirmed for " + FORMAT(appointment_time, "MMMM d 'at' h:mm a")
```

### Files and Storage

Cloud storage APIs handle file operations, versioning, and sharing. OtterIO provides S3-compatible storage with full versioning support.

| Enterprise API | General Bots Equivalent | Implementation |
|----------------|------------------------|----------------|
| List files | `LIST` keyword | `LIST "/documents/"` |
| File listing | Drive API | `/api/files/list` |
| File content | `READ` keyword | `content = READ "file.pdf"` |
| File versions | Versions API | `/api/files/versions` |
| Permissions | Sharing API | Permission management |

File operations in BASIC:

```basic
files = LIST "/reports/"
FOR EACH file IN files
    content = READ file.path
    processed = LLM "Summarize this document: " + content
    WRITE "/summaries/" + file.name + ".summary.txt", processed
NEXT file
```

### Tasks and Planning

Task management APIs create, update, and track work items. General Bots implements a complete task system with project organization.

| Enterprise API | General Bots Equivalent | Implementation |
|----------------|------------------------|----------------|
| Tasks endpoint | Tasks API | `/api/tasks` |
| Task lists | Task lists | Board-based organization |
| Create task | `CREATE TASK` keyword | Task creation |
| Task details | Task CRUD | Full task lifecycle |

Create tasks from conversations:

```basic
TALK "What task should I create?"
HEAR task_title

TALK "When is it due?"
HEAR due_date AS DATE

CREATE TASK task_title DUE due_date
TALK "Task created: " + task_title
```

### Users and Directory

User management APIs handle identity, groups, and permissions. Zitadel provides enterprise-grade IAM with OIDC/OAuth2.

| Enterprise API | General Bots Equivalent | Implementation |
|----------------|------------------------|----------------|
| Users endpoint | Users API | `/api/users` |
| Current user | Current user | Session context |
| Groups | Groups API | `/api/groups` |
| Directory | Directory API | Zitadel directory |
| Memberships | Membership API | Group memberships |

### Automation and Workflows

Cloud automation platforms provide flow-based workflow design. General Bots offers BASIC scripting with more power and flexibility.

| Cloud Automation | General Bots Equivalent | Advantage |
|------------------|------------------------|-----------|
| Scheduled flows | `SET SCHEDULE` | Cron syntax, unlimited |
| HTTP triggers | `WEBHOOK` | Instant API creation |
| Connectors | `GET`, `POST`, GraphQL | Any REST/GraphQL API |
| Conditions | `IF/THEN/ELSE` | Full programming logic |
| Loops | `FOR EACH` | Native iteration |
| Data operations | `TABLE`, `INSERT`, `UPDATE` | Direct database access |

A workflow that would require a visual designer elsewhere becomes simple BASIC:

```basic
SET SCHEDULE "0 9 * * 1-5"

' Daily sales report - runs weekdays at 9 AM
sales = AGGREGATE "orders", "SUM", "total", "date = TODAY()"
count = AGGREGATE "orders", "COUNT", "id", "date = TODAY()"

SET CONTEXT "You are a business analyst. Create a brief executive summary."
summary = LLM "Sales: $" + sales + ", Orders: " + count

SEND MAIL TO "executives@company.com" SUBJECT "Daily Sales Report" BODY summary
```

### AI and Intelligence

Cloud AI assistants typically require additional per-user licensing. General Bots includes AI capabilities at no extra cost.

| Cloud AI Feature | General Bots Equivalent | Advantage |
|------------------|------------------------|-----------|
| AI Assistant | `LLM` keyword | Free (bring your API key) |
| Document analysis | `USE KB` + `LLM` | Built-in RAG |
| Image generation | `IMAGE` keyword | Local generation available |
| Speech-to-text | `HEAR AS AUDIO` | Whisper integration |
| Text-to-speech | `AUDIO` keyword | TTS models |
| Vision/OCR | `SEE` keyword | Vision models |

AI integration is native:

```basic
USE KB "product-docs"
SET CONTEXT "You are a helpful product specialist."

TALK "How can I help you today?"
HEAR question
response = LLM question
TALK response
```

## Feature Parity Matrix

### Core Services

| Service Category | Enterprise Cloud | General Bots | Status |
|------------------|------------------|--------------|--------|
| Email | Cloud mail service | Stalwart Mail | ✅ Complete |
| Calendar | Cloud calendar | CalDAV + Calendar API | ✅ Complete |
| Files | Cloud storage | OtterIO | ✅ Complete |
| Video | Cloud meetings | LiveKit | ✅ Complete |
| Chat | Cloud messaging | Multi-channel | ✅ Complete |
| Tasks | Cloud tasks | Tasks Module | ✅ Complete |
| Identity | Cloud identity | Zitadel | ✅ Complete |
| Search | Cloud search | Qdrant Vectors | ✅ Semantic |

### Automation

| Capability | Cloud Platform | General Bots | Status |
|------------|----------------|--------------|--------|
| Scheduled tasks | Scheduled flows | `SET SCHEDULE` | ✅ Complete |
| Webhooks | HTTP triggers | `WEBHOOK` | ✅ Complete |
| API calls | Connectors | HTTP keywords | ✅ Flexible |
| Custom logic | Expressions | Full BASIC | ✅ Powerful |
| Database | Cloud datastore | Direct SQL | ✅ Direct |
| Pricing | Per-user fees | Included | ✅ Free |

### AI Capabilities

| Feature | Cloud AI (extra cost) | General Bots | Status |
|---------|----------------------|--------------|--------|
| Chat assistance | ✅ | `LLM` keyword | ✅ Included |
| Document Q&A | ✅ | `USE KB` + RAG | ✅ Included |
| Code generation | ✅ | `LLM` with context | ✅ Included |
| Image generation | Limited | `IMAGE` keyword | ✅ Full |
| Video generation | ❌ | `VIDEO` keyword | ✅ Available |
| Custom models | ❌ | Any provider | ✅ Flexible |

## Cost Comparison

### Cost

A self-hosted deployment replaces per-user licences with infrastructure and
provider costs, but the amount depends on the hardware, the LLM provider and the
storage you choose. This repository contains no price list and no benchmark
comparing the two, so no total is quoted here; the architecture pages describe
the components you would have to size.

## Migration Approach

### Phase 1: Assessment

Inventory current service usage and map to General Bots equivalents. Most organizations find complete feature coverage for core productivity scenarios.

### Phase 2: Parallel Deployment

Run General Bots alongside existing services during transition. Configure identity federation between Zitadel and existing directory services.

### Phase 3: Data Migration

There is no bundled import tool. Files are moved into Drive with the Files API
(see [Files API](../08-rest-api-tools/files-api.md)) or the desktop client, and
mail is reached through the IMAP/OAuth connector. Plan the data move as a manual
step; the connectors cover access, not bulk transfer.

### Phase 4: Cutover

Redirect DNS, update client configurations, and deprecate cloud subscriptions.

## What You Gain

**Data Sovereignty** - Your data stays on your infrastructure. No third-party access, no cross-border data concerns.

**Cost Control** - Predictable infrastructure costs instead of per-user licensing that scales with your organization.

**Customization** - Full source code access. Modify, extend, and integrate as needed.

**AI Integration** - Native LLM support without additional licensing. Use any provider or run models locally.

**Automation** - Automations are BASIC scripts in `.gbdialog`, versioned with the bot, instead of visual flow builders.

**No Vendor Lock-in** - Data lives in open formats and stores (IMAP for mail, S3-compatible Drive storage, PostgreSQL, OIDC for identity).

## Migration resources

This repository ships the Microsoft 365 and Google Workspace connectors
(`botm365`, `botemail` OAuth flows) but no bulk import, API-compatibility or
data-validation tool. A migration is a connector configuration plus a manual
move of the data; the comparison above is about the target platform, not about a
turnkey migration product.

## Summary

What the self-hosted deployment actually changes:

- data stays in the storage and database you run (Drive, PostgreSQL, Qdrant)
- no per-user licence fee is charged by General Bots itself
- the LLM provider is your choice and is billed by that provider
- automation runs as BASIC scripts in `.gbdialog`, not as visual flows
- the source is MIT-licensed and inspectable

Whether that is cheaper or more capable than a cloud suite depends on the
organisation; the tables above list where the two differ, and the linked pages
say what each feature does.

## See Also

- [Quick Start](../01-getting-started/quick-start.md) - Deploy in minutes
- [Keywords Reference](../04-basic-scripting/keywords.md) - Full BASIC reference
- [REST API Reference](../08-rest-api-tools/) - Complete API documentation
- [Migration Guide](../12-ecosystem-reference/) - Detailed migration steps