# Chapter 4: BASIC Scripting 🟡 BETA

## Why BASIC?

In 1964, John Kemeny and Thomas Kurtz created BASIC with a revolutionary idea: programming should be for everyone. Today, General Bots brings this philosophy to the AI era.

**With BASIC + LLM, you write:**

```basic
TALK "What's your name?"
HEAR name
poem = LLM "Create a heartfelt poem for " + name
TALK poem
```

**Not 50 lines of boilerplate.**

## The Core Keywords

Just SEVEN main keywords power everything:

| Keyword | Purpose | Example |
|---------|---------|---------|
| **TALK** | Output | `TALK "Hello!"` |
| **HEAR** | Input | `HEAR name AS NAME` |
| **USE KB** | Knowledge | `USE KB "docs"` |
| **USE TOOL** | Functions | `USE TOOL "weather"` |
| **GET** | Data | `GET "api/users"` |
| **IF/THEN** | Logic | `IF age >= 18 THEN ...` |
| **FOR/NEXT** | Loops | `FOR i = 1 TO 10 ...` |

## Your First Tool

In the LLM world, you write tools that AI can use:

```basic
' enrollment.bas - An LLM-callable tool
PARAM name AS STRING LIKE "John Smith" DESCRIPTION "Full name"
PARAM email AS STRING LIKE "john@example.com" DESCRIPTION "Email"
PARAM course AS STRING LIKE "Introduction to AI" DESCRIPTION "Course"

DESCRIPTION "Enrolls a student in a course"

SAVE "enrollments.csv", name, email, course, NOW()
TALK "Enrolled " + name + " in " + course
```

The LLM handles the conversation. You define the action.

## Everyone Can Program

**You don't need:**
- A computer science degree
- Years of experience
- Understanding of algorithms

**You just need:**
- An idea
- 10 minutes to learn BASIC
- Creativity

## Getting Started

| Time | Goal |
|------|------|
| Minute 1 | `TALK "Hello, world!"` |
| Minute 5 | Add HEAR and LLM |
| Day 1 | Production-ready bot |

## Documentation Guide

| Document | Purpose |
|----------|---------|
| [Basics](./basics.md) | Core LLM-first concepts |
| [Keywords Reference](./keywords.md) | Complete keyword list |
| [Templates](./templates.md) | Real-world examples |
| [Universal Messaging](./universal-messaging.md) | Multi-channel support |

### Keyword Categories

- **Core:** [TALK](./keyword-talk.md), [HEAR](./keyword-hear.md)
- **Context:** [SET CONTEXT](./keyword-set-context.md), [USE KB](./keyword-use-kb.md)
- **Memory:** [GET/SET BOT MEMORY](./keyword-get-bot-memory.md), [GET/SET USER MEMORY](./keyword-get-user-memory.md)
- **Data:** [GET](./keyword-get.md), [SAVE](./keyword-save.md), [FIND](./keyword-find.md)
- **HTTP:** [POST](./keyword-post.md), [PUT](./keyword-put.md), [DELETE](./keyword-delete-http.md)
- **Files:** [READ](./keyword-read.md), [WRITE](./keyword-write.md), [UPLOAD](./keyword-upload.md)

## The Philosophy

BASIC in General Bots isn't about controlling conversation flow - it's about providing tools and context that LLMs use intelligently.

**Write simple tools. Let AI handle the complexity.**

---

*"The beauty of BASIC lies not in what it can do, but in who it enables to do it."*

## More pages in this chapter

- [API Possibilities](./api-possibilities.md)
- [RUN PYTHON / RUN JAVASCRIPT / RUN BASH](./keyword-run-code.md)
- [SWITCH](./keyword-switch.md)
- [Face API Keywords](./keyword-face-api.md)
- [GOTO Keyword](./keyword-goto.md)
- [Complete Keyword Reference](./keyword-reference-complete.md)
- [START MEET / JOIN MEET Keywords](./keyword-start-meet.md)
- [SYNCHRONIZE](./keyword-synchronize.md)
- [KB Statistics Keywords](./keywords-kb-statistics.md)
- [Media & Messaging Keywords](./keywords-media.md)
- [Enrollment Tool Example](./template-enrollment.md)
- [start.bas Template](./template-start.md)
- [generate-summary.bas Template](./template-summary.md)
- [Data Sync Tools](./tools-data-sync.md)
- [Default Template](./templates/default.md)
- [Sales Pipeline Template](./templates/sales-pipeline.md)
- [ERP Template](./templates/erp.md)
- [MODEL ROUTE Keywords](./keyword-model-route.md)
- [USE MCP](./keyword-use-mcp.md)
- [GPIO & IoT Keywords (not implemented)](./keywords-gpio.md)
- [Lead Scoring Keywords](./keywords-lead-scoring.md)
## Related

- [Multi-agent orchestration](../05-multi-agent/) — what the scripts are driving
- [Production readiness](../10-configuration-deployment/production-readiness.md) — running scripts in production
- [Custom keywords](../02-architecture-packages/custom-keywords.md) — adding new verbs to the language
