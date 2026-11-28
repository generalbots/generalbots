# Enterprise Agent Governance 🟡 BETA

Verify the gates that decide when an agent may act in its VM, and that a refusal is recorded rather than silently bypassed.

*Admin guide · agent governance runbook*

| When to use | Before you start | Steps | Verify | Roll back |
|---|---|---|---|---|
| Enabling subscription agents, reviewing consent | Agent container ready, account linked | Inspect the consent gate and VM ticket, run one action | Only ticketed exec succeeds | Revoke the grant and disable the agent |

## When to use

Use this runbook before allowing an agent to run commands on a user's behalf, and whenever an action appears to have run without an explicit decision.

## Before you start

- One gate owns VM decisions: `pipeline/vm_consent` exposes `ask(identity, VmAction) -> VmDecision`. VM exec functions require the ticket that gate issues (`agent_vm_hook/ticketed.rs`).
- Grants are stored as `app_permissions` entries of the form `vm:<agent>:<thread>` with a conversation scope. A blanket allowance is VM-only and never covers protected paths such as agent credentials.
- Accounts live in `user_llm_accounts`; a subscription turn rechecks the linked VM before refusing (`relink_from_vm`). Incus calls have deadlines and a stuck call is killed with its process tree (`botagent/src/vm/incus_run.rs`).
- Agent credentials live inside the user's container. Other containers belong to other people: never exec into them.

## Steps

```bash
# 1. Confirm the gate and the ticket checker exist and are consumed.
grep -RIn "pipeline/vm_consent\|ticketed" botserver/src botserver/crates --include='*.rs' | head -20

# 2. Confirm the linked account belongs to the acting user.
psql -h localhost -U postgres -d botserver -c \
  "SELECT user_id, provider, status FROM user_llm_accounts WHERE status = 'linked';"

# 3. Inspect the Incus container used by this agent only.
sudo incus list --format csv | grep -i agent
sudo incus exec <agent-container> -- pgrep -a <agent-cli>

# 4. Trigger one action in the assistant and read the consent card before
#    anything executes. Refuse a card you did not expect.
```

## Verify

| Check | Surface | Pass condition |
|---|---|---|
| Gate | `pipeline/vm_consent` source | every VM action asks for a decision |
| Ticket | `agent_vm_hook/ticketed.rs` | unticketed exec is impossible |
| Scope | `app_permissions` row | grant names one agent and one thread |
| Protected paths | refusal test | credential path is never granted |
| Identity | `user_llm_accounts` | linked account matches the acting user |
| Deadline | `incus_run.rs` | a stuck call is terminated |

## Roll back

🔴 Revoke the `vm:<agent>:<thread>` grant and disable the agent switch, then re-run the table. A turn that ran without consent is an incident: follow [incident response](./incident-response.md) with the handshake evidence from the server log.

## Related

- [User authentication](./user-auth.md)
- [Role-based tool access](./role-based-tools.md)
- [Multi-tenant isolation](./multi-tenant-isolation.md)
- [Input guardrails](./input-guardrails.md)
- [Security policy](./security-policy.md)
