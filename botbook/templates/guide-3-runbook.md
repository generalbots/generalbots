# Runbook name

*Admin guide · Runbook*

## When to use

One paragraph naming the symptom or maintenance window that triggers this runbook.

## Prerequisites

- Access to the operator shell and the credentials store.
- A verified backup of the current state.

## Steps

```bash
# Copy-paste commands only; never inline secrets.
command --flag value
```

## Verify

```bash
command --verify
```

Expected result: one sentence describing the observable check.

## Rollback

Restore the saved state and re-run `## Verify`.

## Related

- [Install](./01-install.md)
