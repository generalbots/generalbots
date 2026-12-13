# BASIC Examples 🟡 BETA

The complete, tested examples live in the starter packages under
`bottemplates/bots/` (57 `.gbai` packages in 22 categories). This page keeps a
few short patterns that are reproducible from the registered keywords, and
points at the packages for full bots.

## A tool the model can call

```basic
' enrollment.bas — one tool per file
PARAM name AS STRING LIKE "John Smith" DESCRIPTION "Full name"
PARAM email AS STRING LIKE "john@example.com" DESCRIPTION "Email"
PARAM course AS STRING LIKE "Introduction to AI" DESCRIPTION "Course"
DESCRIPTION "Enrols a student in a course"

record = #{
    name: name,
    email: email,
    course: course,
    created: NOW()
}
SAVE "enrollments", record
RETURN "Enrolled " + name + " in " + course
```

Activate it once in `start.bas` with `USE TOOL "enrollment"`. There is no
`ADD TOOL` form; the compiler rejects that pre-release spelling with
`E-BAS-0002` and names `USE TOOL` as the replacement.

## A scheduled summary

```basic
' update-summary.bas — runs on the bot's schedule
SET SCHEDULE "59 * * * *"

text = GET "announcements.gbkb/news/news.pdf"
resume = LLM "In a few words, summarise this: " + text
SET BOT MEMORY "resume", resume
```

`SET SCHEDULE` accepts a 5- or 6-field cron expression or a natural-language
form such as `every 15 minutes`. The directive is consumed at compile time, so
the script itself is the job.

## HTTP inside a tool

```basic
PARAM order_id AS STRING DESCRIPTION "Order identifier"
DESCRIPTION "Looks up an order in the fulfilment service"

SET HEADER "Authorization" AS "Bearer " + token
order = GET api_base + "/orders/" + order_id
IF order.error THEN
    RETURN {"success": false, "error": order.error}
END IF
RETURN order
```

## Where the full examples are

| Use case | Package |
|---|---|
| Smallest working bot | `bottemplates/bots/core/default.gbai` |
| Skeleton to copy | `bottemplates/bots/core/template.gbai` |
| Document Q&A | `bottemplates/bots/core/ai-search.gbai` |
| Tool-calling patterns | `bottemplates/bots/ai/llm-tools.gbai` |
| Headless JSON service | `bottemplates/bots/ai/llm-server.gbai` |
| Support handoff | `bottemplates/bots/sales/attendance-crm.gbai` |

Each package is an ordinary bot: copy the folder, rename the inner
`{name}.gbdialog`, `{name}.gbkb`, `{name}.gbot` and `{name}.gbdrive`
directories to match, and let the Drive monitor compile it.

## Forms this page does not use

`INCLUDE`, `NEW OBJECT`, `SEND EMAIL` and `BEGIN SYSTEM PROMPT` are not
registered keywords. Use `USE TOOL`, `#{ … }` object literals, `SEND MAIL`, and
`BEGIN TALK` / `BEGIN MAIL` blocks instead. The generated BASIC reference is
the authoritative list of what exists.
