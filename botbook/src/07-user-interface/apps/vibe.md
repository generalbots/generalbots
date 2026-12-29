# Vibe

## Retrying a repository import

If a checkout times out, keep the existing project. The failure details include the deadline, elapsed time and partial checkout size. Retry the same project so Vibe can reuse the temporary clone when its origin matches. During a full clone, the connection can stop before Git records which branches to fetch. Retry restores that mapping before checking out the default branch.

The default clone deadline is 1,800 seconds. To reduce the initial transfer when you only need recent history, set the project payload field `shallow_clone` to `true` or specify `clone_depth` from 1 to 1,000.

## When deletion is pending

Vibe retains the project when it cannot confirm VM removal. The message identifies the failed step. Retry after the provider recovers. If the ownership check fails, ask the operator to verify the provider’s VM identifier against the cleanup record. A matching display name alone is insufficient, including for older VMs without an ownership marker.

## Navigating a VM preview

After a development run opens in Browser, follow a link inside the preview. The address bar and tab history follow pages on the same project and port. **Back** returns to the previous page. **Refresh** reloads the current page with its query intact.

## Stopping an agent

Choose **Stop agent** on the selected run. The request includes the project selected in Vibe, even while a reopened run is loading. Wait for the final state in Run Logger. If the run finished before the request arrived, its original result remains in history. Stopping an agent leaves existing files in place.
