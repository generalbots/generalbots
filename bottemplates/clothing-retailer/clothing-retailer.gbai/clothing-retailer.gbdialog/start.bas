' start.bas — clothing retailer demo entry point (#3229)
'
' Runs once per chat session. `USE TOOL` associates a tool with this session:
' without it the tool button and the LLM tool call are refused by the
' declarative gate (`tool_context::is_tool_associated_with_session`), which is
' why the associations come first.
'
' The suggestion chips below are TOOL chips (message type 6): pressing one runs
' the program directly, without an LLM turn, so a demo never depends on the
' model choosing a tool.
'
' The assistant's instructions live in `.gbot/PROMPT-WEB.md` /
' `.gbot/PROMPT-WHATSAPP.md`, not here: a `BEGIN SYSTEM PROMPT` block inside a
' .bas file is not a supported block (only BEGIN TALK / BEGIN MAIL are).

CLEAR SUGGESTIONS

USE TOOL "seed-demo"
USE TOOL "sell-through-weekly"
USE TOOL "low-stock-monitor"
USE TOOL "social-queue-draft"
USE TOOL "social-queue"
USE TOOL "approve-post"

ADD SUGGESTION TOOL "seed-demo" AS "bot-suggest-clothing-seed-the-demo-season"
ADD SUGGESTION TOOL "sell-through-weekly" AS "bot-suggest-clothing-run-the-monday-check-in"
ADD SUGGESTION TOOL "low-stock-monitor" AS "bot-suggest-clothing-check-low-stock-now"
ADD SUGGESTION TOOL "social-queue-draft" AS "bot-suggest-clothing-draft-the-social-queue"
ADD SUGGESTION TOOL "social-queue" AS "bot-suggest-clothing-show-the-social-queue"

BEGIN TALK
**Clothing retailer — summer collection**

Seed the season, then run the three AutoTasks from the buttons below. Goals
(OKR → Runs tab) shows every AutoTask badge, its check-ins and its failures.
END TALK
