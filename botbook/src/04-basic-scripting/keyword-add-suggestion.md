# ADD SUGGESTION / CLEAR SUGGESTIONS Keywords 🟡 BETA

> **Reference lookup.** The authoritative signature, status and source file for this keyword are in the [generated BASIC reference](/04-basic-scripting/generated/index.html). The notes below are hand-written usage; where they disagree with the generated reference or the code, the generated reference and the code win.

Display quick-reply suggestion buttons to users during conversations.

## Keywords

| Keyword | Purpose |
|---------|---------|
| `ADD SUGGESTION` | Add a suggestion button |
| `CLEAR SUGGESTIONS` | Remove all suggestions |

## ADD SUGGESTION

```basic
ADD SUGGESTION "Yes"
ADD SUGGESTION "No"
ADD SUGGESTION "Maybe later"
```

With a context name (the two-argument form is `AS`, not a comma):

```basic
ADD SUGGESTION "order" AS "View Order"
ADD SUGGESTION "track" AS "Track Package"
```

`ADD_SUGGESTION_TOOL "tool" AS "button text"` binds a tool, and
`ADD_SUGGESTION_TEXT "text" AS "button text"` binds literal text.

## CLEAR SUGGESTIONS

```basic
CLEAR SUGGESTIONS
```

## Example: Product Selection

```basic
TALK "What type of product are you interested in?"

ADD SUGGESTION "Electronics"
ADD SUGGESTION "Clothing"
ADD SUGGESTION "Home & Garden"
ADD SUGGESTION "Books"

HEAR choice
CLEAR SUGGESTIONS

TALK "Great! Let me show you our " + choice + " collection."
```

## Example: Confirmation Flow

```basic
TALK "Your order total is $99.00. Would you like to proceed?"

ADD SUGGESTION "Confirm Order"
ADD SUGGESTION "Modify Cart"
ADD SUGGESTION "Cancel"

HEAR response
CLEAR SUGGESTIONS
```

## Behavior

- Suggestions appear as clickable buttons in supported channels
- Clicking a suggestion sends its text as user input
- Suggestions persist until cleared or new ones are added
- Maximum suggestions varies by channel (typically 3-10)

## Channel Support

Suggestions are stored in the session so the chat surface can render them as
buttons. How many buttons a channel shows, and whether it shows them at all, is
a client/protocol detail; the keyword itself does not enforce a count.

## See Also

- [TALK](./keyword-talk.md)
- [HEAR](./keyword-hear.md)
- [CARD](./keyword-card.md)