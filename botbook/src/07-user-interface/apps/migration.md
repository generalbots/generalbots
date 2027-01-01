# Migration

This app covers the legacy Suite table import. For moving a Standard Cloud
workspace to Private Cloud, use **Workspace migrations** in Cloud.

In **Run**, an administrator can choose a ZIP and select **Dry run export
bundle**. Review the item list and counts before using **Apply import**.
The dry run stores the archive and a plan in the bot's Drive. It leaves
destination conversations, memories, skills and attachments unchanged.
After applying, open **View report** for spot checks and **View audit** for
the recorded dry run and import.

Use **Load sample bundle** in a disposable workspace for the direct flow.
**Load sample ZIP job** opens a separate, resumable exercise for the same
organization, branch and bot. It includes two distinct preferences and one
empty value to review. Previously imported items are skipped.

Choose **Start job**, then **Pause**. Wait for the checkpoint before
selecting **Review resume**. Review the remaining work and confirm resume.
Loading the same fixture again returns the existing job. The short pauses
between sample items give you time to use the controls.
