# How To: Add Documents to Knowledge Base 🟡 BETA

**What it is.** A knowledge base is the bot's `.gbkb` package in Drive. Documents placed in its `docs/` prefix become retrieval sources for the bot's answers.

**Open it.** Open **Drive** from the launcher, then open the bot's `.gbkb` folder. The locale catalog lists **Upload** and **New Folder** as the Drive actions.

**Do this.** Upload a document, wait for the drive monitor to pick it up, then ask a question in Chat.

**Limits.** There is no verified manual "index now" button. File size limits are not published in a single authoritative page; do not quote one.

## Objective

Make one document answerable in Chat.

## Time Required

No fixed estimate. Indexing follows the drive monitor's reload cycle.

## Prerequisites

- A bot already visible in Chat.
- Drive credentials from Vault for the `oc` operations.
- A text-bearing document; scanned images need the product's extraction path.

## What is a Knowledge Base?

| Package | Content |
|---|---|
| `{bot}.gbot` | Configuration and channel prompts |
| `{bot}.gbdialog` | BASIC scripts and tools |
| `{bot}.gbkb/docs/` | Knowledge documents |
| `{bot}.gbdrive` | User files and media |

Knowledge is Drive-owned content: edit it in `/tmp`, push it with `oc`, and let the monitor reload it.

## Supported File Formats

The exact accepted extensions are defined by the extraction code, not by a marketing list. Text, PDF and Office documents are the common cases. Check the extraction module before documenting a new format.

## Step 1: Prepare Your Documents

### 1.1 Gather Your Files

Collect the files you want the bot to answer from. Keep each document about one subject.

### 1.2 Review Document Quality

Prefer selectable text over scans. Remove duplicate copies; conflicting sources produce conflicting answers.

### 1.3 Organize Files (Optional)

Use **New Folder** in Drive to group documents. Folder names do not change retrieval behaviour by themselves.

## Step 2: Upload Files to Knowledge Base

### 2.1 Open the Drive App

Choose **Drive** from the launcher. The shell loads it into a window; a direct URL to the HTML fragment is not a supported entry point.

### 2.2 Navigate to Your Bot's KB Folder

Target `{bucket}/{workspace}.gbai/{bot}.gbkb/docs/`. List it with `oc ls local/{bot}.gbai/{bot}.gbkb/docs/` before uploading.

### 2.3 Upload Your Documents

Use **Upload** in Drive, or copy the file from `/tmp` with `oc cp … local/{bot}.gbai/{bot}.gbkb/docs/`. Do not create files in the repository root.

### 2.4 Wait for Upload to Complete

Confirm the object appears in the bucket. The drive monitor reloads on change; it does not need an application restart.

## Step 3: Index the Knowledge Base

### 3.1 Automatic Indexing

The drive monitor observes the package and reloads changed knowledge content. Wait for that cycle before testing.

### 3.2 Manual Indexing (If Needed)

No manual indexing button is verified in the suite markup. If the document still does not answer, re-check the upload path and the monitor log rather than looking for a hidden control.

### 3.3 Check Indexing Status

Read the drive monitor lines in the botserver log. The monitoring app reports service health, not per-document indexing progress.

## Step 4: Test the Knowledge Base

### 4.1 Open Chat

Choose **Chat** from the launcher and open a new conversation.

### 4.2 Ask a Question from Your Documents

Use a question whose answer appears verbatim in the document. Avoid compound questions for the first check.

### 4.3 Verify the Response

The answer should be grounded in the uploaded text. Check that the bot does not fall back to a generic reply.

### 4.4 Test Different Questions

Try a second phrasing and a question the document cannot answer. Both cases should be handled without inventing facts.

## 🎉 Congratulations!

The document is now part of the bot's knowledge base. Continue with a dialog or a second document.

## Troubleshooting

### Problem: Bot doesn't find information from documents

Confirm the file is under `{bot}.gbkb/docs/` and that the drive monitor logged the change.

### Problem: Bot gives wrong information

Look for conflicting or duplicate documents and for a prompt that overrides retrieval.

### Problem: "No relevant information found"

The retrieval path found no match. Check the wording and ensure the document contains selectable text.

### Problem: Upload fails

Re-read Drive credentials from Vault and reconfigure `oc`. Never paste secrets into a document.

### Problem: PDF text not extracted

A scan without a text layer needs OCR on this machine. Re-export the PDF with selectable text.

## Best Practices

### Document Organization

One topic per document; keep related files together in a folder.

### Content Guidelines

Use headings and short paragraphs. State facts explicitly rather than relying on implication.

### Naming Conventions

Use stable, descriptive filenames; the Drive key is the identifier the monitor sees.

## Advanced: Using KB in Dialogs

A BASIC dialog can query knowledge through the KB keywords in the generated reference. Confirm a keyword exists in the registered keyword tree before using it.

### Multiple Knowledge Bases

Each bot owns its own `.gbkb` package. Keep documents in the bot whose answers should use them.

## Next Steps

- [Write Your First Dialog](./write-first-dialog.md)
- [Create Your First Bot](./create-first-bot.md)
- [How To... Tutorials](./README.md)
- [Knowledge Base](../../03-knowledge-ai/knowledge-base.md)

## Quick Reference

### Chat Commands

Ask in natural language; no special command prefix is required for retrieval.

### BASIC Keywords

Use the [generated BASIC reference](../../04-basic-scripting/generated/index.md) to check KB keyword names.

### File Size Limits

No single verified limit is published here. Check the upload and extraction configuration for your deployment.
