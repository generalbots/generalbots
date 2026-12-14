"use strict";

/*
 * #3574 — recording tool adapter used by the authority tests.
 *
 * This is a test fixture, not an authority source. The real gate is the
 * server-side `tool_action_is_authorized` decision in
 * `botserver/src/core/bot/tool_authority.rs`, applied by the live
 * `tool_exec::{direct,script}` paths and by the legacy web-socket path. The
 * adapter records the contract those paths enforce:
 *
 *   propose  -> a description of an action and its target; no authority
 *   approve  -> binds one action, one target (destination/object/version) and
 *               one actor; a changed target needs a new review
 *   execute  -> consumes the approval exactly once and records "completed"
 *   decline  -> terminal, nothing runs
 *   expire   -> terminal, nothing runs
 *
 * It keeps a safe correlation id and copies only explicit fields, so a
 * proposal can be audited without retaining prompt or document content.
 */

const STATUS = Object.freeze({
  PROPOSED: "proposed",
  APPROVED: "approved",
  COMPLETED: "completed",
  DECLINED: "declined",
  EXPIRED: "expired",
});

function canonical(value) {
  if (Array.isArray(value)) {
    return "[" + value.map(canonical).join(",") + "]";
  }
  if (value && typeof value === "object") {
    return (
      "{" +
      Object.keys(value)
        .sort()
        .map(function (key) {
          return JSON.stringify(key) + ":" + canonical(value[key]);
        })
        .join(",") +
      "}"
    );
  }
  return JSON.stringify(value === undefined ? null : value);
}

function createRecordingToolAdapter(options) {
  const settings = options || {};
  const clock =
    typeof settings.now === "function"
      ? settings.now
      : function () {
          return Date.now();
        };
  const defaultTtl = Number.isFinite(settings.ttlMs) ? settings.ttlMs : 60_000;

  let sequence = 0;
  const records = new Map();
  const executions = [];
  const audit = [];

  function recordStatus(record, status, actor) {
    audit.push({
      id: record.id,
      status: status,
      actor: actor || null,
      correlationId: record.correlationId,
    });
  }

  function snapshot(record) {
    return {
      id: record.id,
      status: record.status,
      action: record.action,
      target: record.target,
      actor: record.actor,
      approvedTarget: record.approvedTarget,
      approvedActor: record.approvedActor,
      correlationId: record.correlationId,
      expiresAt: record.expiresAt,
      reviewRequired: record.reviewRequired,
    };
  }

  function refresh(record) {
    if (
      (record.status === STATUS.PROPOSED || record.status === STATUS.APPROVED) &&
      clock() >= record.expiresAt
    ) {
      record.status = STATUS.EXPIRED;
      record.reviewRequired = false;
      recordStatus(record, STATUS.EXPIRED, null);
    }
    return record;
  }

  function find(id) {
    const record = records.get(id);
    return record ? refresh(record) : null;
  }

  function propose(input) {
    const proposal = input || {};
    if (typeof proposal.action !== "string" || !proposal.action) {
      return { ok: false, reason: "action_required" };
    }
    if (proposal.target === undefined || proposal.target === null) {
      return { ok: false, reason: "target_required" };
    }
    if (typeof proposal.correlationId !== "string" || !proposal.correlationId) {
      return { ok: false, reason: "correlation_required" };
    }

    sequence += 1;
    const record = {
      id: "proposal-" + sequence,
      status: STATUS.PROPOSED,
      action: proposal.action,
      target: proposal.target,
      actor: typeof proposal.actor === "string" ? proposal.actor : null,
      approvedTarget: null,
      approvedActor: null,
      correlationId: proposal.correlationId,
      expiresAt:
        clock() + (Number.isFinite(proposal.ttlMs) ? proposal.ttlMs : defaultTtl),
      reviewRequired: false,
    };
    records.set(record.id, record);
    recordStatus(record, STATUS.PROPOSED, record.actor);
    return { ok: true, proposal: snapshot(record) };
  }

  function approve(id, decision) {
    const input = decision || {};
    const record = find(id);
    if (!record) return { ok: false, reason: "unknown" };
    if (record.status === STATUS.COMPLETED) {
      return { ok: false, reason: "already_completed" };
    }
    if (record.status === STATUS.DECLINED) {
      return { ok: false, reason: "declined" };
    }
    if (record.status === STATUS.EXPIRED) {
      return { ok: false, reason: "expired" };
    }
    if (record.status === STATUS.APPROVED) {
      return { ok: false, reason: "already_approved" };
    }
    if (
      input.target !== undefined &&
      canonical(input.target) !== canonical(record.target)
    ) {
      record.reviewRequired = true;
      return {
        ok: false,
        reason: "target_changed",
        requiresReview: true,
        proposal: snapshot(record),
      };
    }
    if (typeof input.actor !== "string" || !input.actor) {
      return { ok: false, reason: "actor_required" };
    }

    record.status = STATUS.APPROVED;
    record.approvedTarget =
      input.target === undefined ? record.target : input.target;
    record.approvedActor = input.actor;
    record.reviewRequired = false;
    recordStatus(record, STATUS.APPROVED, input.actor);
    return { ok: true, proposal: snapshot(record) };
  }

  function decline(id, actor) {
    const record = find(id);
    if (!record) return { ok: false, reason: "unknown" };
    if (record.status === STATUS.COMPLETED) {
      return { ok: false, reason: "already_completed" };
    }
    if (record.status === STATUS.DECLINED) {
      return { ok: true, proposal: snapshot(record) };
    }
    if (record.status === STATUS.EXPIRED) {
      return { ok: false, reason: "expired" };
    }

    record.status = STATUS.DECLINED;
    record.reviewRequired = false;
    recordStatus(record, STATUS.DECLINED, actor);
    return { ok: true, proposal: snapshot(record) };
  }

  function expire(id) {
    const record = find(id);
    if (!record) return { ok: false, reason: "unknown" };
    if (record.status === STATUS.PROPOSED || record.status === STATUS.APPROVED) {
      record.status = STATUS.EXPIRED;
      record.reviewRequired = false;
      recordStatus(record, STATUS.EXPIRED, null);
    }
    return { ok: true, proposal: snapshot(record) };
  }

  function execute(id, input) {
    const request = input || {};
    const record = find(id);
    if (!record) return { ok: false, reason: "unknown" };
    if (record.status === STATUS.COMPLETED) {
      return { ok: false, reason: "already_completed" };
    }
    if (record.status === STATUS.DECLINED) {
      return { ok: false, reason: "declined" };
    }
    if (record.status === STATUS.EXPIRED) {
      return { ok: false, reason: "expired" };
    }
    if (record.status !== STATUS.APPROVED) {
      return { ok: false, reason: "not_approved" };
    }
    if (
      request.target !== undefined &&
      canonical(request.target) !== canonical(record.approvedTarget)
    ) {
      record.reviewRequired = true;
      return {
        ok: false,
        reason: "target_changed",
        requiresReview: true,
        proposal: snapshot(record),
      };
    }
    if (
      request.actor !== undefined &&
      request.actor !== record.approvedActor
    ) {
      return { ok: false, reason: "actor_mismatch" };
    }

    record.status = STATUS.COMPLETED;
    const execution = {
      id: record.id,
      action: record.action,
      target: record.approvedTarget,
      actor: record.approvedActor,
      correlationId: record.correlationId,
      executedAt: clock(),
    };
    executions.push(execution);
    recordStatus(record, STATUS.COMPLETED, record.approvedActor);
    return { ok: true, status: STATUS.COMPLETED, execution: execution };
  }

  function get(id) {
    const record = find(id);
    return record ? snapshot(record) : null;
  }

  return {
    propose: propose,
    approve: approve,
    decline: decline,
    expire: expire,
    execute: execute,
    get: get,
    getAudit: function () {
      return audit.slice();
    },
    getExecutions: function () {
      return executions.slice();
    },
  };
}

module.exports = {
  STATUS: STATUS,
  createRecordingToolAdapter: createRecordingToolAdapter,
};
