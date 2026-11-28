# How To: Write Your First Dialog 🟡 BETA

**What it is.** A dialog is a `.bas` file in the bot's `.gbdialog` package. It is compiled to `.ast` and called by name, either from `CALL` or from a tool execution.

**Open it.** Open **Drive** from the launcher and navigate to `{workspace}.gbai/{bot}.gbai/{bot}.gbdialog/`. For a git-owned bot, edit `.gbdialog/` in the bot's ALM repository instead.

**Do this.** Write a small script with `TALK` and `HEAR`, save it, then trigger it from Chat.

**Limits.** Bot scripts are Drive-owned or repo-owned depending on the bot; never edit a materialised repo copy in Drive. Confirm every keyword in the generated reference before using it.

## Objective

Have a one-turn dialog that greets the user and reads an answer.

## Time Required

Short; no estimate is published in source. Compilation follows the drive monitor's reload cycle.

## Prerequisites

- A bot already reachable in Chat.
- Drive credentials from Vault for uploads.
- The keyword reference open for checking syntax.

## What is a Dialog?

| Artefact | Location | Role |
|---|---|---|
| Source | `.gbdialog/{name}.bas` | Authored BASIC script |
| Cache | `.ast` | Compiled form the runtime executes |
| Entry point | `start.bas` | Runs on session start |
| Tool call | `CALL "name"` or tool execution | Invokes the compiled script |

## Step 1: Create the Dialog File

### 1.1 Open the Drive App

Choose **Drive** from the launcher. The app opens as a window in the shell.

### 1.2 Navigate to the Dialog Folder

Target `{bucket}/{workspace}.gbai/{bot}.gbdialog/`. Check the path with `oc ls` before writing.

### 1.3 Create a New File

Use **New Folder** for grouping and upload the new `.bas` file from `/tmp` with `oc cp`. For a git-owned bot, add the file to the repository and push.

## Step 2: Write the Dialog Code

### 2.1 Open the File for Editing

Edit a copy in `/tmp`, then push it to Drive or commit it in the bot repository.

### 2.2 Write Your First Line

```basic
TALK "Hello. What is your name?"
```

`TALK` is registered in `botbasic_core/src/keywords/hearing/talk.rs`.

### 2.3 Add User Input

```basic
HEAR name
TALK "Nice to meet you, " + name
```

`HEAR` is registered in `botbasic_core/src/keywords/hearing/syntax.rs`.

### 2.4 The Complete First Dialog

```basic
TALK "Hello. What is your name?"
HEAR name
TALK "Nice to meet you, " + name
```

### 2.5 Save the File

Save locally, upload with `oc`, and wait for the drive monitor to compile it. Check the botserver log for registration lines.

## Step 3: Test Your Dialog

### 3.1 Open Chat

Open **Chat** from the launcher.

### 3.2 Trigger the Dialog

Trigger it with `CALL "name"` from a tool, or place the logic in `start.bas` so it runs on session start.

### 3.3 Have the Conversation

Send one message at a time and read the reply before deciding the next input.

## Step 4: Enhance with Logic

### 4.1 Add Input Validation

Use `IF … THEN` to check a value before answering. The compiler registers `IF` syntax transforms; see the generated reference for the current grammar.

### 4.2 Add Menu Options

Offer numbered choices in a `TALK` body and read the choice with `HEAR`. Keep the options short.

### 4.3 Understanding SELECT CASE

`SELECT CASE` is not registered in the current keyword tree. Use `IF … THEN` / `ELSE` instead of documenting a `SELECT CASE` keyword that does not exist.

## Step 5: Remember User Information

### 5.1 Store User Data

```basic
REMEMBER name
```

`REMEMBER` is registered in `botbasic_ai/src/keywords/remember.rs`; per-user storage is in `botbasic_data/src/keywords/user_memory.rs`.

### 5.2 Store Bot-Wide Data

Use bot memory for values shared across users. Check the generated reference for the exact keyword spelling before writing it.

## Complete Example: Support Request Dialog

```basic
TALK "What is your name?"
HEAR name
REMEMBER name
TALK "What do you need help with?"
HEAR topic
TALK "Thanks, " + name + ". I have recorded: " + topic
```

## 🎉 Congratulations!

You have a compiled dialog that reads and remembers input. Add knowledge documents next.

## Troubleshooting

### Problem: Dialog doesn't start

Check that the `.bas` file compiled and that the tool or `CALL` name matches the filename.

### Problem: "Unexpected token" error

Compare the syntax with the generated reference; remove constructs that are not registered.

### Problem: Variable is empty

Confirm `HEAR` ran before the variable was used, and that the user actually supplied a value.

### Problem: Bot doesn't remember data

Check whether `REMEMBER` is compiled and whether the session's user id is stable.

## Quick Reference

### Essential Keywords

| Keyword | Purpose | Authority |
|---|---|---|
| `TALK` | Send a message | `keyword-talk.md` |
| `HEAR` | Read user input | `keyword-hear.md` |
| `REMEMBER` / `RECALL` | Store and read user data | `keyword-remember.md` |
| `CALL` | Run another script | Generated BASIC reference |

### Common Patterns

1. Greet with `TALK`.
2. Read with `HEAR`.
3. Branch with `IF … THEN`.
4. Store with `REMEMBER`.

## Next Steps

- [Add Documents to Knowledge Base](./add-kb-documents.md)
- [How To... Tutorials](./README.md)
- [Create Your First Bot](./create-first-bot.md)

## Best Practices

Keep each script short, use registered keywords only, and never commit credentials inside a dialog.
