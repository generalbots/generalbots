# Dialog Basics 🟡 BETA

BASIC dialogs in General Bots are written for the LLM era: you describe tools
and context, and the model holds the conversation. The keywords below are
registered in the business crates; the generated BASIC reference is the
authoritative inventory.

## The four building blocks

| Idea | Keyword | What it does |
|---|---|---|
| Persistent facts | `GET BOT MEMORY "key"` / `SET BOT MEMORY "key", value` | key/value storage that survives sessions |
| Per-turn context | `SET CONTEXT "name" AS value` | gives the model a named piece of background text |
| Suggested replies | `ADD SUGGESTION "name" AS "label"`, `CLEAR SUGGESTIONS` | clickable prompts in the chat surface |
| Tools | `PARAM` / `DESCRIPTION` headers plus `USE TOOL "name"` | a `.bas` file the model may call |

## LLM-first example

```basic
' start.bas — load context once, then let the model answer
resume = GET BOT MEMORY "announcements"
company = GET BOT MEMORY "company_info"

SET CONTEXT "announcements" AS resume
SET CONTEXT "company" AS company

CLEAR SUGGESTIONS
ADD SUGGESTION "announcements" AS "Show me this week's updates"
ADD SUGGESTION "company" AS "Tell me about the company"

TALK "What would you like to know?"
```

## A tool the model can call

```basic
' update-summary.bas
PARAM topic AS STRING LIKE "Q4 Results" DESCRIPTION "Topic to summarize"
PARAM length AS STRING LIKE "brief" DESCRIPTION "brief or detailed"
DESCRIPTION "Creates a summary of the requested topic"

data = GET BOT MEMORY topic
summary = LLM "Summarize this " + length + ": " + data
TALK summary
```

## Traditional versus LLM-first

| Traditional | LLM + BASIC |
|---|---|
| Parse every user reply | The model understands the reply |
| Long IF/ELSE trees | Tools with typed `PARAM`s |
| Validate each field by hand | The model retries the tool call |
| Design rigid conversation paths | The model manages the conversation |

## Forms that do not exist

Older drafts of this page used shapes that the parser does not implement. They
are worth naming so a reader does not copy them:

| Draft form | What the code actually offers |
|---|---|
| `SET BOT MEMORY "key" AS value` | `SET BOT MEMORY "key", value` |
| `GET "url" WITH a, b` | `GET "url"`; put query parameters in the URL string |
| `SEND EMAIL TO x WITH body` | `SEND MAIL to, subject, body`, or the `SEND_TEMPLATE` form |
| `ADD TOOL "name"` | `USE TOOL "name"`; the old spelling stops compilation with `E-BAS-0002` |

## Where the owner page is

The maintained version of this material is the Dev edition page
[Basic runtime](/dev/en/04-assistant-ai/basic-runtime.html); the generated
reference lists every registered signature.
