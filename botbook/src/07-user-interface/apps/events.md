# Event stream (Admin)

Open **Events** as an administrator to inspect deliveries in your current organization and branch. Use the **Event stream inspector** to select a recent event and review its type, time and correlation reference. **Pause** holds new entries in the view. Resume to see them and use **Filter** to narrow the timeline.

## Replay a failed delivery

The sample workspace and branches with the common sample pack enabled start with one failed delivery. An ordinary branch can start with an empty queue.

In **Dead-letter replay**, check the event and subscription on the first row. Choose **Replay dead letter** to retry that row. A successful replay removes the entry from the queue. Replaying the same delivery key again returns the previous receipt without delivering it twice.

If the list cannot refresh after a replay, retry the read before taking another action. An empty queue means there are no outstanding deliveries. A permission error means you need administrator access.

## Check a native subscription

Under **Native automation**, choose **Export sheet** to publish a sample export event. Compare the event ID in the publish confirmation with the ID in the subscription log. The wire type is `sheets.exported`. A publish confirmation tells you the server accepted the event. The matching log entry confirms the native subscription handled it.

The demonstration uses synthetic metadata and an in-memory delivery transport. It sends no external webhook. Queue entries and replay receipts survive a browser reload and reset when the event service restarts.
