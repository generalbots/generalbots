// #3375 — the pure outcome rules of the AutoTask review.
//
// The server owns the ledger and the persistence; this module keeps the client
// from inventing an outcome: only a finished `succeeded` checkpoint with a
// measured value can be proposed, an applied marker is never proposed twice, and
// a run with no number adds nothing.
(function (app) {
  "use strict";

  function isMeasured(checkpoint) {
    return !!checkpoint &&
      checkpoint.outcome === "succeeded" &&
      !!checkpoint.finished_at &&
      checkpoint.value !== null &&
      checkpoint.value !== undefined &&
      Number.isFinite(Number(checkpoint.value));
  }

  function marker(runId, slot) {
    return "goal-run:" + String(runId || "") + ":" + String(slot);
  }

  function isApplied(notes, runId, slot) {
    const wanted = marker(runId, slot);
    return (Array.isArray(notes) ? notes : []).some((note) => {
      if (typeof note !== "string") return false;
      return note.trim().split(/\s+/)[0] === wanted;
    });
  }

  function selectProposal(checkpoints, runId, notes) {
    if (!Array.isArray(checkpoints)) return null;
    return checkpoints.find((checkpoint) =>
      isMeasured(checkpoint) &&
      checkpoint.checkin_source === null &&
      !isApplied(notes, runId, checkpoint.slot)) || null;
  }

  Object.assign(app, {
    autotaskIsMeasured: isMeasured,
    autotaskOutcomeMarker: marker,
    autotaskOutcomeApplied: isApplied,
    autotaskSelectProposal: selectProposal,
  });
})(window.__gbGoals = window.__gbGoals || {});
