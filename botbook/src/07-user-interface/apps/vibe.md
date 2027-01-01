# Vibe

## Retrying a repository import

If a checkout times out, keep the existing project. The failure details include the deadline, elapsed time and partial checkout size. Retry the same project so Vibe can reuse the temporary clone when its origin matches. During a full clone, the connection can stop before Git records which branches to fetch. Retry restores that mapping before checking out the default branch.

The default clone deadline is 1,800 seconds. To reduce the initial transfer when you only need recent history, set the project payload field `shallow_clone` to `true` or specify `clone_depth` from 1 to 1,000.

## When deletion is pending

Vibe retains the project when it cannot confirm VM removal. The message identifies the failed step. Retry after the provider recovers. If the ownership check fails, ask the operator to verify the provider’s VM identifier against the cleanup record. A matching display name alone is insufficient, including for older VMs without an ownership marker.

## Previewing a static Website

Select the Website and wait for the branch to load. Choose **Browser** to open
its workspace `index.html` in an isolated preview. The preview can run scripts
but cannot read Suite storage or submit forms. Use **Run** to test the
development runtime. Apps and Websites without a root index still need that
runtime to open in Browser. If an App fails to start, Browser reports the preview failure even when the project includes an `index.html` file.

Imported and GitHub Website projects Run and Deploy from the committed HEAD of their checkout, including after the import is pushed to internal Git. Uncommitted workspace edits are not published.

## When a development run fails

Vibe and Browser report the failing phase and keep the project selected for retry. A failed HTTP response or a missing preview URL is never treated as a successful Run, and Browser does not open an empty tab. Failed startup cleanup stops only the managed application service, removes the attempted revision and any preview proxy created by that attempt, and preserves the workspace and unrelated services. A readiness failure records a bounded, sanitized tail of the service journal in the server log.

## Navigating a VM preview

After a development run opens in Browser, follow a link inside the preview. The address bar and tab history follow pages on the same project and port. **Back** returns to the previous page. **Refresh** reloads the current page with its query intact.

## Stopping an agent

Choose **Stop agent** on the selected run. The request includes the project selected in Vibe, even while a reopened run is loading. Wait for the final state in Run Logger. If the run finished before the request arrived, its original result remains in history. Stopping an agent leaves existing files in place.

## Checking an MCP server

Open **MCP** in Vibe and confirm the bot shown for your project. Choose **Add server**, enter the connection settings and save. A saved server starts with an unknown tool count. Select **Check** to discover tools or **Check all** to check enabled servers. A disabled server receives no probe.

If a check fails after an earlier success, the panel labels the previous discovery **Stale**. Those tools remain unavailable until a new check succeeds. Check the connection settings and credentials, then retry.

Hover over **MCP** in the project toolbar to see the verified tool count. Chat shows the same count in its status bar when its active bot matches the project’s bot. Switching Chat to another bot hides the project’s tool count.

## Reviewing a run in Chat

Check the project and instruction on the permission card. If you switch projects before Chat receives your decision, Chat stops the request. Select the intended project and ask again.

If Chat cannot confirm your decision within 15 seconds, it closes the card and ignores late replies. The server may have recorded the decision. Check Run Logger before retrying.

## Checking a failed run

Read the failure reason in Run Dock. If verification recorded a last check, that check takes precedence over an earlier tool result. When only a tool name is available, it identifies the last operation. It does not confirm that the app started or that tests passed.

## Reading an active run

Run Logger counts executed commands separately from skipped requests and model tokens. When the server reports token usage, the card, toolbar and selected history row show it beside the command count. A stale label means a status check failed. The next successful poll refreshes the count. If a run fails after writing a file, review the failure reason and last check before retrying.

If verification fails and the next write leaves the reviewed files unchanged, Vibe stops before requesting the same review again. The files remain in the workspace. Check the reported failure and revise the affected file before retrying.

When you ask about a change from Review, wait for Chat to show the project, branch, and file before sending. Leave **Include code snippet** off to share only that context. If you switch projects or branches, reopen the change and check the new context.

For a delete request in Chat, review the affected items and choose **Confirm** or **Cancel**. Confirmation applies only to that request.

Rust workspaces can use recursive Cargo member patterns such as `crates/**/server`. If several runnable packages match, choose the package directory in project settings.
