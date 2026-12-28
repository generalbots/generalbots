# Handoff

Open **Handoff Queue** to see waiting and active conversations in the current
workspace. Select **Claim** on a waiting conversation, then open its thread.
A reply is saved in the linked chat history. Refresh the queue and reopen the
thread to check it. A stored reply does not confirm delivery on an external
channel.

Use **Transfer** to choose an available agent. After transfer the previous
owner can read the conversation. Refreshing the queue updates the controls
for the new owner. The server checks ownership again before storing a reply.

**Transcripts** shows completed conversations. **Analytics** summarizes
stored transcripts, and **CSAT** shows customer ratings. A failed queue
request displays an error or sign-in prompt. Retry after restoring access.

## Data scope and sample workspace

The console uses the signed-in workspace branch. A suite session can identify
the workspace through its organization. If that organization has no active
branch, Handoff does not switch to another membership.

The dedicated sample branch uses its demo bot and demo user for linked chats.
The fixture includes waiting and active cases, agents, a transfer event,
completed transcripts and ratings. Sample workspace administrators can use
**Load sample data** to restore missing fixture rows. Existing records retain
their IDs and changes. The fixture makes no external deliveries.
