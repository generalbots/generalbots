# Vibe

## Retrying a repository import

If a checkout times out, keep the existing project. The failure details include the deadline, elapsed time and partial checkout size. Retry the same project so Vibe can reuse the temporary clone when its origin matches. During a full clone, the connection can stop before Git records which branches to fetch. Retry restores that mapping before checking out the default branch.

The default clone deadline is 1,800 seconds. To reduce the initial transfer when you only need recent history, set the project payload field `shallow_clone` to `true` or specify `clone_depth` from 1 to 1,000.
