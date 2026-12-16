"use strict";

// #4112 — pure escalation episode model. No DOM, no network: the UI module
// (`tickets-escalation.js`) renders whatever this reducer returns, and the
// offline regression exercises the same functions with a fixed service clock.
//
// An episode is keyed by case, active obligation and policy revision. The
// states are idle → requested → accepted | expired | superseded, plus the
// resolution/reopen obligation swap. A repeated request/refresh is idempotent;
// a late or competing acknowledgment never replaces an accepted agent.
(function (window) {
  if (window.GBTicketsEscalationModel) return;

  var ACK_FALLBACK_MINUTES = 5;
  var MINUTE = 60000;

  function toMs(value) {
    if (value === null || value === undefined || value === "") return null;
    var parsed = typeof value === "number" ? value : Date.parse(value);
    return isFinite(parsed) ? parsed : null;
  }

  function episodeKey(caseId, obligation, revision) {
    return String(caseId) + "|" + String(obligation || "first_response") + "|" +
      String(revision || "default");
  }

  function clone(episode) {
    var copy = {};
    Object.keys(episode).forEach(function (name) { copy[name] = episode[name]; });
    copy.history = (episode.history || []).slice();
    return copy;
  }

  function push(episode, event, at, detail) {
    episode.history.push({ event: event, at: at, detail: detail || "" });
    return episode;
  }

  function createEpisode(input) {
    var data = input || {};
    var ackMinutes = Number(data.ackMinutes);
    if (!isFinite(ackMinutes) || ackMinutes <= 0) ackMinutes = ACK_FALLBACK_MINUTES;
    var requestedAt = toMs(data.requestedAt);
    var ackDueAt = toMs(data.ackDueAt);
    if (ackDueAt === null && requestedAt !== null) {
      ackDueAt = requestedAt + ackMinutes * MINUTE;
    }
    return {
      caseId: String(data.caseId || ""),
      obligation: data.obligation === "resolution" ? "resolution" : "first_response",
      policyRevision: String(data.policyRevision || "default"),
      trigger: data.trigger || "first_response_at_risk",
      owner: String(data.owner || ""),
      nextTeam: String(data.nextTeam || "tier-1"),
      fallbackTeam: String(data.fallbackTeam || "tier-2"),
      ackMinutes: ackMinutes,
      customerDeadline: toMs(data.customerDeadline),
      state: data.state || "idle",
      requestedAt: requestedAt,
      ackDueAt: ackDueAt,
      acceptedAt: toMs(data.acceptedAt),
      acceptedBy: String(data.acceptedBy || ""),
      expiredAt: toMs(data.expiredAt),
      resolvedAt: toMs(data.resolvedAt),
      reopenedAt: toMs(data.reopenedAt),
      reason: data.reason || "",
      previousOwner: data.previousOwner || "",
      history: Array.isArray(data.history) ? data.history.slice() : []
    };
  }

  function request(episode, at, owner) {
    if (episode.state === "accepted") return episode;
    if (episode.state === "requested" && (!owner || owner === episode.owner)) {
      return episode;
    }
    var next = clone(episode);
    if (owner) next.owner = String(owner);
    next.state = "requested";
    next.requestedAt = at;
    next.ackDueAt = at + episode.ackMinutes * MINUTE;
    next.acceptedAt = null;
    next.acceptedBy = "";
    next.expiredAt = null;
    next.reason = "";
    return push(next, "requested", at, next.owner);
  }

  function expire(episode, at) {
    if (episode.state !== "requested" || episode.ackDueAt === null) return episode;
    if (at < episode.ackDueAt) return episode;
    var next = clone(episode);
    next.previousOwner = episode.owner;
    next.state = "expired";
    next.expiredAt = at;
    next.owner = episode.fallbackTeam;
    next.reason = "ack_timeout";
    return push(next, "expired", at, episode.fallbackTeam);
  }

  function acknowledge(episode, at, actor) {
    if (episode.state !== "requested") return episode;
    if (episode.ackDueAt !== null && at >= episode.ackDueAt) return expire(episode, at);
    var who = actor || {};
    var owner = String(who.owner || who.name || "");
    // Ownership is revalidated before advancing: an agent who no longer owns
    // the case (and is not the next eligible team) cannot accept for it.
    if (owner && episode.owner && owner !== episode.owner && owner !== episode.nextTeam) {
      return episode;
    }
    var next = clone(episode);
    next.state = "accepted";
    next.acceptedAt = at;
    next.acceptedBy = owner || episode.owner || episode.nextTeam;
    next.owner = next.acceptedBy;
    return push(next, "accepted", at, next.acceptedBy);
  }

  function respond(episode, at, internal) {
    if (internal === true) return episode;
    if (episode.obligation !== "first_response") return episode;
    if (episode.state === "superseded" || episode.state === "resolved") return episode;
    if (episode.state === "expired") return episode;
    var next = clone(episode);
    next.state = "superseded";
    next.reason = "public_response";
    return push(next, "superseded", at, "public_response");
  }

  function resolveEpisode(episode, at) {
    var next = clone(episode);
    next.obligation = "resolution";
    next.state = "resolved";
    next.resolvedAt = at;
    next.reason = "resolved";
    return push(next, "resolved", at, "resolution");
  }

  function reopenEpisode(episode, at) {
    var next = clone(episode);
    next.obligation = "first_response";
    next.state = "idle";
    next.reopenedAt = at;
    next.requestedAt = null;
    next.ackDueAt = null;
    next.acceptedAt = null;
    next.acceptedBy = "";
    next.expiredAt = null;
    next.reason = "reopened";
    return push(next, "reopened", at, "first_response");
  }

  function reassign(episode, at, actor) {
    var owner = String((actor && (actor.owner || actor.name)) || "");
    if (!owner || owner === episode.owner) return episode;
    // An accepted transfer stays accepted; only a new episode may change it.
    if (episode.state === "accepted") return episode;
    var next = clone(episode);
    next.previousOwner = episode.owner;
    next.owner = owner;
    next.state = "superseded";
    next.reason = "reassignment";
    push(next, "superseded", at, "reassignment");
    return request(next, at, owner);
  }

  function supersede(episode, at, reason) {
    var next = clone(episode);
    next.state = "superseded";
    next.reason = String(reason || "superseded");
    return push(next, "superseded", at, next.reason);
  }

  function transition(episode, action, at, actor) {
    var type = typeof action === "string" ? action : (action && action.type);
    var when = toMs(at);
    if (when === null) when = Date.now();
    var who = actor || (action && action.actor) || {};
    switch (type) {
      case "request": return request(episode, when,
        episode.owner ? "" : (who.owner || who.name));
      case "acknowledge": return acknowledge(episode, when, who);
      case "expire": return expire(episode, when);
      case "refresh": return expire(episode, when);
      case "respond": return respond(episode, when, action && action.internal === true);
      case "note": return episode;
      case "resolve": return resolveEpisode(episode, when);
      case "reopen": return reopenEpisode(episode, when);
      case "reassign": return reassign(episode, when, who);
      case "supersede": return supersede(episode, when, action && action.reason);
      default: return episode;
    }
  }

  function messageKey(episode, overdue) {
    if (overdue) return "tickets-escalation-overdue";
    if (episode.state === "requested") return "tickets-escalation-pending";
    if (episode.state === "accepted") return "tickets-escalation-accepted";
    if (episode.state === "expired") return "tickets-escalation-expired";
    if (episode.state === "superseded") return "tickets-escalation-superseded";
    if (episode.state === "resolved") return "tickets-escalation-resolved";
    return "tickets-escalation-state-idle";
  }

  function messageFallback(episode, overdue) {
    if (overdue) return "Acknowledgment overdue";
    if (episode.state === "requested") return "Waiting for acknowledgment";
    if (episode.state === "accepted") return "Escalation accepted";
    if (episode.state === "expired") return "Acknowledgment expired";
    if (episode.state === "superseded") return "Escalation superseded";
    if (episode.state === "resolved") return "Obligation resolved";
    return "Ready to request";
  }

  function preview(episode, at) {
    var when = toMs(at);
    if (when === null) when = Date.now();
    var pending = episode.state === "requested";
    var overdue = pending && episode.ackDueAt !== null && when >= episode.ackDueAt;
    var accepted = episode.state === "accepted";
    return {
      caseId: episode.caseId,
      obligation: episode.obligation,
      policyRevision: episode.policyRevision,
      trigger: episode.trigger,
      state: episode.state,
      pending: pending,
      overdue: overdue,
      accepted: accepted,
      ownerUntilAcceptance: accepted ? episode.acceptedBy : episode.owner,
      nextOwner: accepted ? episode.acceptedBy
        : (overdue ? episode.fallbackTeam : episode.owner),
      nextTeam: episode.nextTeam,
      fallbackTeam: episode.fallbackTeam,
      ackDueAt: episode.ackDueAt,
      customerDeadline: episode.customerDeadline,
      history: episode.history.slice(),
      messageKey: messageKey(episode, overdue)
    };
  }

  window.GBTicketsEscalationModel = {
    createEpisode: createEpisode,
    transition: transition,
    preview: preview,
    episodeKey: episodeKey,
    toMs: toMs,
    messageKey: messageKey,
    messageFallback: messageFallback,
    ACK_FALLBACK_MINUTES: ACK_FALLBACK_MINUTES
  };
})(window);
