"use strict";
// #3574 — a suggestion or generated automation proposes an action; authority
// is still the server's. The Rust gate cannot run from Node, so the gate
// semantics are checked statically and the recording adapter exercises the
// proposed -> approved -> completed / declined / expired boundary.
// Run: node botui/tests/recording_tool_authority.test.js

const fs = require("fs");
const path = require("path");
const {
  STATUS,
  createRecordingToolAdapter,
} = require("./lib/recording_tool_adapter.js");

const ROOT = path.join(__dirname, "..");
const REPO = path.join(ROOT, "..");
const GATE = path.join(REPO, "botserver", "src", "core", "bot", "tool_authority.rs");
const DIRECT = path.join(
  REPO,
  "botserver",
  "src",
  "core",
  "bot",
  "pipeline",
  "tool_exec",
  "direct.rs",
);
const SCRIPT = path.join(
  REPO,
  "botserver",
  "src",
  "core",
  "bot",
  "pipeline",
  "tool_exec",
  "script.rs",
);
const LEGACY = path.join(
  REPO,
  "botserver",
  "src",
  "core",
  "bot",
  "ws",
  "stream",
  "tool_call.rs",
);
const CODE_EXEC = path.join(
  REPO,
  "botserver",
  "src",
  "core",
  "bot",
  "pipeline",
  "tool_exec",
  "code_exec",
  "gate.rs",
);

let passed = 0;
let failed = 0;

function check(condition, label, extra) {
  if (condition) {
    passed++;
  } else {
    failed++;
    console.error("FAIL " + label + (extra ? "\n  " + extra : ""));
  }
}

function read(file) {
  return fs.readFileSync(file, "utf8");
}

function sameTarget(left, right) {
  return JSON.stringify(left) === JSON.stringify(right);
}

const clock = { now: 1_000 };
const adapter = createRecordingToolAdapter({
  now: function () {
    return clock.now;
  },
  ttlMs: 5_000,
});
const user = "user:1";
const otherUser = "user:2";
const invoice = { destination: "drive", object: "invoice-1", version: 3 };

// ── proposed -> approved -> completed ─────────────────────────────────────
const accepted = adapter.propose({
  action: "tool:send_invoice",
  target: invoice,
  actor: user,
  correlationId: "corr-accepted",
});
check(accepted.ok && accepted.proposal.status === STATUS.PROPOSED,
  "a suggestion is recorded as proposed");
check(accepted.proposal.approvedTarget === null,
  "a proposal carries no approval target");
check(accepted.proposal.actor === user,
  "the proposing actor is recorded separately from the approval");

const acceptedApproval = adapter.approve(accepted.proposal.id, {
  target: invoice,
  actor: user,
});
check(acceptedApproval.ok && acceptedApproval.proposal.status === STATUS.APPROVED,
  "an explicit approval moves the proposal to approved");
check(sameTarget(acceptedApproval.proposal.approvedTarget, invoice),
  "the approval binds the reviewed target");
check(acceptedApproval.proposal.approvedActor === user,
  "the approval binds the approving actor");

const acceptedRun = adapter.execute(accepted.proposal.id, {
  target: invoice,
  actor: user,
});
check(acceptedRun.ok && acceptedRun.status === STATUS.COMPLETED,
  "only the approved action is applied");
check(acceptedRun.execution && sameTarget(acceptedRun.execution.target, invoice),
  "the completed effect names the approved target");
check(adapter.get(accepted.proposal.id).status === STATUS.COMPLETED,
  "the final status is completed");
check(adapter.getExecutions().length === 1,
  "the accepted action is applied exactly once");

const acceptedAgain = adapter.execute(accepted.proposal.id, {
  target: invoice,
  actor: user,
});
check(!acceptedAgain.ok && acceptedAgain.reason === "already_completed",
  "a completed action cannot be applied twice");
check(adapter.getExecutions().length === 1,
  "the second attempt adds no execution");

const acceptedAudit = adapter
  .getAudit()
  .filter(function (entry) {
    return entry.id === accepted.proposal.id;
  })
  .map(function (entry) {
    return entry.status;
  });
check(acceptedAudit.join(",") === "proposed,approved,completed",
  "the audit distinguishes proposed, approved and completed");

// ── cancellation ─────────────────────────────────────────────────────────
const cancelled = adapter.propose({
  action: "tool:delete_invoice",
  target: { destination: "drive", object: "invoice-1", version: 3 },
  actor: user,
  correlationId: "corr-cancelled",
});
const declined = adapter.decline(cancelled.proposal.id, user);
check(declined.ok && declined.proposal.status === STATUS.DECLINED,
  "a cancellation moves the proposal to declined");
const declinedRun = adapter.execute(cancelled.proposal.id, {});
check(!declinedRun.ok && declinedRun.reason === "declined",
  "a declined proposal cannot be applied");
check(
  adapter.getExecutions().filter(function (execution) {
    return execution.id === cancelled.proposal.id;
  }).length === 0,
  "a declined proposal leaves no execution",
);

const approvedThenCancelled = adapter.propose({
  action: "tool:send_invoice",
  target: { destination: "drive", object: "invoice-1", version: 4 },
  actor: user,
  correlationId: "corr-approved-cancelled",
});
adapter.approve(approvedThenCancelled.proposal.id, {
  target: { destination: "drive", object: "invoice-1", version: 4 },
  actor: user,
});
const cancelledAfterApproval = adapter.decline(
  approvedThenCancelled.proposal.id,
  user,
);
check(
  cancelledAfterApproval.ok &&
    cancelledAfterApproval.proposal.status === STATUS.DECLINED,
  "an approved action can still be cancelled before it runs",
);
const cancelledAfterApprovalRun = adapter.execute(
  approvedThenCancelled.proposal.id,
  { target: { destination: "drive", object: "invoice-1", version: 4 } },
);
check(
  !cancelledAfterApprovalRun.ok &&
    cancelledAfterApprovalRun.reason === "declined",
  "a cancelled approval cannot be applied",
);

// ── expired approval ─────────────────────────────────────────────────────
const expiring = adapter.propose({
  action: "tool:send_invoice",
  target: { destination: "drive", object: "invoice-2", version: 1 },
  actor: user,
  correlationId: "corr-expired",
  ttlMs: 10,
});
clock.now += 11;
const expired = adapter.get(expiring.proposal.id);
check(expired.status === STATUS.EXPIRED,
  "an approval past its deadline is expired");
const expiredRun = adapter.execute(expiring.proposal.id, {});
check(!expiredRun.ok && expiredRun.reason === "expired",
  "an expired approval cannot be applied");
check(adapter.getAudit().some(function (entry) {
  return entry.id === expiring.proposal.id && entry.status === STATUS.EXPIRED;
}), "expiry is recorded in the audit trail");

// ── changed target requires a new review ─────────────────────────────────
const changed = adapter.propose({
  action: "tool:pay_invoice",
  target: { destination: "bank", object: "invoice-3", version: 1 },
  actor: user,
  correlationId: "corr-changed",
});
const wrongApproval = adapter.approve(changed.proposal.id, {
  target: { destination: "bank", object: "invoice-3", version: 2 },
  actor: user,
});
check(!wrongApproval.ok && wrongApproval.reason === "target_changed",
  "approving a changed target is refused");
check(wrongApproval.requiresReview === true,
  "a changed target flags that a new review is required");
check(adapter.get(changed.proposal.id).status === STATUS.PROPOSED,
  "a changed approval attempt leaves the proposal unapproved");

const rightApproval = adapter.approve(changed.proposal.id, {
  target: { destination: "bank", object: "invoice-3", version: 1 },
  actor: user,
});
check(rightApproval.ok && rightApproval.proposal.status === STATUS.APPROVED,
  "the reviewed target can still be approved");

const wrongRun = adapter.execute(changed.proposal.id, {
  target: { destination: "bank", object: "invoice-3", version: 2 },
  actor: user,
});
check(!wrongRun.ok && wrongRun.reason === "target_changed",
  "executing a changed target is refused");
check(wrongRun.requiresReview === true,
  "a changed execution states that a new review is required");
check(adapter.get(changed.proposal.id).status === STATUS.APPROVED,
  "a changed execution does not consume the approval");
check(
  adapter.getExecutions().filter(function (execution) {
    return execution.id === changed.proposal.id;
  }).length === 0,
  "a changed execution leaves no effect",
);

const rightRun = adapter.execute(changed.proposal.id, {
  target: { destination: "bank", object: "invoice-3", version: 1 },
  actor: user,
});
check(rightRun.ok && rightRun.status === STATUS.COMPLETED,
  "the reviewed target is applied once");

// ── unapproved proposal and actor binding ────────────────────────────────
const pending = adapter.propose({
  action: "tool:send_invoice",
  target: { destination: "drive", object: "invoice-4", version: 1 },
  actor: user,
  correlationId: "corr-pending",
});
const pendingRun = adapter.execute(pending.proposal.id, {});
check(!pendingRun.ok && pendingRun.reason === "not_approved",
  "a proposal without an approval cannot be applied");

const actorBound = adapter.propose({
  action: "tool:send_invoice",
  target: { destination: "drive", object: "invoice-5", version: 1 },
  actor: user,
  correlationId: "corr-actor",
});
adapter.approve(actorBound.proposal.id, {
  target: { destination: "drive", object: "invoice-5", version: 1 },
  actor: user,
});
const otherActorRun = adapter.execute(actorBound.proposal.id, {
  target: { destination: "drive", object: "invoice-5", version: 1 },
  actor: otherUser,
});
check(!otherActorRun.ok && otherActorRun.reason === "actor_mismatch",
  "an approval is bound to the actor who gave it");

// ── correlation id, never prompt content ─────────────────────────────────
const secret = "PROMPT-CONTENT-MUST-NOT-BE-LOGGED";
const safe = adapter.propose({
  action: "tool:noop",
  target: { destination: "workspace", object: "note-1", version: 1 },
  actor: user,
  correlationId: "corr-safe",
  prompt: secret,
  content: secret,
  message: secret,
});
const recorded = JSON.stringify(adapter.get(safe.proposal.id)) +
  JSON.stringify(adapter.getAudit()) +
  JSON.stringify(adapter.getExecutions());
check(recorded.indexOf(secret) === -1,
  "prompt and document content are never recorded");
check(adapter.get(safe.proposal.id).correlationId === "corr-safe",
  "a safe correlation id is recorded instead");

// ── Rust-only gate, checked statically ───────────────────────────────────
const gate = read(GATE);
check(gate.indexOf("tool_action_is_authorized") !== -1,
  "the shared gate declares the authority decision");
check(
  gate.indexOf("NotAssociated") !== -1 && gate.indexOf("NoScript") !== -1,
  "the gate distinguishes missing association from a missing script",
);
check(
  gate.indexOf("if !associated_with_session") < gate.indexOf("if !script_present"),
  "the gate checks association before the script",
);
[["direct", read(DIRECT)], ["script", read(SCRIPT)], ["legacy ws", read(LEGACY)]].forEach(
  function (entry) {
    const name = entry[0];
    const src = entry[1];
    check(src.indexOf("tool_action_is_authorized") !== -1,
      name + " path calls the shared gate");
    check(
      src.indexOf("is_tool_associated_with_session") <
        src.indexOf("tool_action_is_authorized"),
      name + " path decides with the session association",
    );
  },
);
check(read(LEGACY).indexOf("#3574") !== -1,
  "the legacy ws path names the #3574 decision");
check(read(CODE_EXEC).indexOf("is_tool_associated_with_session") !== -1,
  "generated code execution reuses the same session association");

console.log(
  "recording_tool_authority: " +
    (failed === 0
      ? "ALL PASS (" + passed + " checks)"
      : failed + " FAILED (" + passed + " passed)"),
);
process.exit(failed === 0 ? 0 : 1);
