# Intelligent Email Triaging 🟡 BETA

Email triage in `botemail` classifies an incoming message into a small set of categories using the configured LLM.

![Developer guide map](../../assets/guides/dev-map.svg)

## Overview

`triage_email(headers, body_text)` calls `call_llm_triage` and returns an `EmailTriagingResult`: a category, a confidence value and a reasoning string. The input `EmailHeaders` carries message id, from, to, cc, subject, date and thread references.

## Email Classification

| Category | Identifier |
|---|---|
| Urgent | `urgent` |
| Meeting request | `meeting_request` |
| Informational | `informational` |
| Spam | `spam` |

`FromStr` also accepts `meeting request` and `meeting` as aliases for `meeting_request`; unknown values are rejected.

## Calendar Conflict Resolution Flow

| Step | Mechanism |
|---|---|
| 1. Inbound message enters the unified inbox | `botemail::unified_inbox` |
| 2. Headers and body are classified | `email_triage::triage_email` |
| 3. A meeting request is offered to the calendar flow | Calendar app |
| 4. The agent confirms or rejects the meeting | UI action |

## Calendar Conflict Detector

The calendar surface decides whether a proposed slot conflicts with existing events. Triage itself returns a category only; it does not create or move events.

## LLM-Assisted Draft Refinement

Refining a draft is a separate generation call. Triage output can inform the prompt, but no category automatically sends a message.

## UI

See [Mail - Email Client](../../desktop/interface/apps/mail.md) for the email interface and [Calendar - Scheduling](../../desktop/interface/apps/calendar.md) for calendar integration.

## Limits

- Triage is classification, not automatic action; no category triggers sending by itself.
- A missing LLM configuration prevents classification.
- Confidence and reasoning are model-produced text, not a calibrated score.

## Related

- [Chapter overview](./README.md) - Index of this chapter.

## See Also

- [Email Integration](./email.md) - Mail configuration
- [Mail app](../../desktop/interface/apps/mail.md) - UI surface
- [Calendar app](../../desktop/interface/apps/calendar.md) - Scheduling
