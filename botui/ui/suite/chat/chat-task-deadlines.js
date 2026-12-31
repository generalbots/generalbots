// #4302 — deterministic, typed Tasks deadline turns in Chat.
// Read-only status questions call GET deadline lists only and never send,
// write or start AutoTask. Follow-up previews stay reviewable, cancellation
// does not write, and a repeated approval is bound to one request id.
(function (window, document) {
  "use strict";
  var pending = null, BUSY = false;
  function T(key, fallback, params) {
    var text = fallback == null ? key : fallback;
    if (typeof window.gbT === "function") { try { text = window.gbT(key, text, params || {}); } catch (error) { /* fallback */ } }
    return String(text).replace(/\{\s*\$?\s*([^{}\s]+)\s*\}/g, function (token, name) { return params && params[name] != null ? String(params[name]) : token; });
  }
  function esc(value) {
    return String(value == null ? "" : value).replace(/&/g, "&amp;").replace(/</g, "&lt;")
      .replace(/>/g, "&gt;").replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }
  function headers(extra) {
    var base = Object.assign({ Accept: "application/json" }, extra || {});
    if (window.GBSecurity && typeof window.GBSecurity.buildAuthHeaders === "function") {
      try { base = window.GBSecurity.buildAuthHeaders(base); } catch (error) { /* base */ }
    }
    if (typeof window.authHeaders === "function") {
      try { base = window.authHeaders(base); } catch (error) { /* base */ }
    }
    var hasCsrf = Object.keys(base).some(function (key) { return key.toLowerCase() === "x-csrf-token"; });
    if (!hasCsrf) {
      var match = String(document.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
      if (match) base["X-CSRF-Token"] = decodeURIComponent(match[1]);
    }
    return base;
  }
  function requestJson(url, options) {
    var init = Object.assign({ credentials: "same-origin", headers: headers() }, options || {});
    if (init.body && typeof init.body !== "string") {
      init.headers = headers({ "Content-Type": "application/json", Accept: "application/json" });
      init.body = JSON.stringify(init.body);
    }
    return window.fetch(url, init).then(function (response) {
      return response.text().then(function (text) {
        var body = null;
        try { body = text ? JSON.parse(text) : null; } catch (error) { body = null; }
        if (!response.ok) {
          var error = new Error((body && (body.message || body.error)) || ("HTTP " + response.status));
          error.status = response.status; error.body = body; throw error;
        }
        return body || {};
      });
    });
  }
  function selectedTaskId() {
    try {
      if (window.TasksState && window.TasksState.selectedTaskId) return String(window.TasksState.selectedTaskId);
      var saved = JSON.parse(window.sessionStorage.getItem("gb-tasks-selection") || "null");
      if (saved && saved.taskId) return String(saved.taskId);
    } catch (error) { /* no selection */ }
    return "";
  }
  function projectScope(text, extra) {
    if (extra && extra.project_context && extra.project_context.project_id)
      return { id: String(extra.project_context.project_id), name: String(extra.project_context.project_name || "") };
    if (extra && extra.project_id) return { id: String(extra.project_id), name: String(extra.project_name || "") };
    try {
      var mentions = (window.ChatState && Array.isArray(window.ChatState.selectedMentions)) ? window.ChatState.selectedMentions : [];
      var mention = mentions.find(function (item) { return item && item.kind === "project" && item.id; });
      if (mention) return { id: String(mention.id), name: String(mention.name || "") };
    } catch (error) { /* ignore */ }
    if (window.currentProjectId) return { id: String(window.currentProjectId), name: String(window.currentProject || "") };
    var catalog = (window.ChatState && Array.isArray(window.ChatState.projectCatalog)) ? window.ChatState.projectCatalog : [];
    var query = String(text || "").toLowerCase();
    var matches = catalog.filter(function (project) {
      var name = String(project.name || "").trim().toLowerCase();
      return name && query.indexOf(name) !== -1;
    });
    if (matches.length > 1) return { ambiguous: true, names: matches.map(function (p) { return p.name; }) };
    if (matches.length === 1) return { id: String(matches[0].id || matches[0].project_id), name: String(matches[0].name || "") };
    var uuid = String(text || "").match(/[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/i);
    return uuid ? { id: uuid[0], name: "" } : null;
  }
  function formatDate(value, timeZone) {
    if (!value) return T("tasks-chat-no-date", "No deadline");
    var date = new Date(value);
    if (isNaN(date.getTime())) return String(value);
    try { return new Intl.DateTimeFormat(undefined, { timeZone: timeZone || undefined, dateStyle: "medium", timeStyle: "short" }).format(date) + (timeZone ? " (" + timeZone + ")" : ""); }
    catch (error) { return date.toISOString(); }
  }
  function isReadOnlyQuery(text) {
    var t = text.toLowerCase();
    var status = /\b(atrasad[ao]s?|vencid[ao]s?|venceram|venceu|vencem|vence hoje|overdue|due soon|due today|atraso|late|deadlines?|prazos?)\b/.test(t);
    var question = /\b(quais|qual|which|minhas|meus|my|liste|listar|list|mostre|show|status|quantas|quantos|how many|what are)\b/.test(t);
    return status && question;
  }
  function isFollowUpRequest(text) {
    return /\b(cobre|cobrar|follow[\s-]?up|lembrete|remind|acompanhe|cobre so|cobre só)\b/.test(text.toLowerCase()) && !/\b(redistribu|redistribua|mover|transfer|transferir)\b/.test(text.toLowerCase());
  }
  function isRedistributeRequest(text) {
    return /\b(redistribu\w*|redistribute|transfer\w*|mover tarefa|move task|reassign|reatribu\w*)\b/i.test(text);
  }
  function isApproveWord(text) {
    return /^\s*(aprovar|aprove|approve|aprovado|confirmar|confirm|sim,? aprovar)\s*[.!]?\s*$/i.test(text);
  }
  function isCancelWord(text) {
    return /^\s*(cancelar|cancele|cancel|descartar|discard)\s*[.!]?\s*$/i.test(text);
  }
  function isPauseWord(text) {
    return /^\s*(pausar|pause|suspender|suspenda)\s*[.!]?\s*$/i.test(text);
  }
  function existingTasksMatching(text) {
    // Ambiguous or duplicate titles must ask for clarification instead of guessing.
    var t = String(text || "").toLowerCase();
    var catalog = Array.isArray(window.__gbTaskCatalog) ? window.__gbTaskCatalog : null;
    return catalog ? catalog.filter(function (task) {
      return task && task.title && t.indexOf(String(task.title).toLowerCase()) !== -1;
    }) : null;
  }
  function reply(text) { if (typeof window.addMessage === "function") window.addMessage("bot", text); }
  function finishBusy() { BUSY = false; if (typeof window.setChatStatus === "function") window.setChatStatus(""); }
  function readOnlyLine() { return T("tasks-chat-read-only", "Read-only: 0 sends, 0 writes, 0 AutoTask executions."); }
  function statusReply(label, data, timeZone) {
    var tasks = Array.isArray(data.tasks) ? data.tasks : [];
    var lines = [T("tasks-chat-status-title", "Overdue tasks ({count}) — {scope}", { count: String(data.total != null ? data.total : tasks.length), scope: label })];
    if (!tasks.length) lines.push(T("tasks-chat-status-empty", "No matching tasks."));
    tasks.slice(0, 50).forEach(function (task) {
      lines.push("- **" + esc(task.title) + "** — `" + esc(task.id) + "` — " +
        esc(formatDate(task.due_date || task.due_date_only, task.due_timezone || timeZone)) +
        " — [" + T("tasks-chat-open-task", "Open task") + "](app://tasks?task_id=" + encodeURIComponent(task.id) + ")");
    });
    if (data.has_more) lines.push(T("tasks-chat-has-more", "More tasks exist; narrow the scope to see the rest."));
    lines.push(readOnlyLine());
    return lines.join("\n");
  }
  async function handleStatusQuery(text, extra) {
    var lower = text.toLowerCase();
    var mine = /\b(minhas?|meus?)\s+(tarefas?|prazos?|atrasad\w*|vencid\w*)/.test(lower) ||
      /\b(my\s+(overdue\s+|due\s+soon\s+)?tasks?|assigned to me|para mim)\b/.test(lower);
    var scope = projectScope(text, extra);
    if (scope && scope.ambiguous) {
      reply(T("tasks-chat-ambiguous-project", "More than one project matches ({names}). Which project should I use? No change was made.", { names: scope.names.join(", ") }));
      return;
    }
    if (!mine && !scope) {
      reply(T("tasks-chat-scope-required", "Select a task, project or owner before listing deadlines. I will not default to the whole branch. No change was made."));
      return;
    }
    var params = mine ? ["mine=true"] : [];
    if (scope && scope.id) params.push("project_id=" + encodeURIComponent(scope.id));
    var dueSoon = /\b(due soon|vencem|vence hoje|due today|hoje|em breve)\b/.test(lower) && !/\b(overdue|atrasad|vencid)\b/.test(lower);
    var endpoint = dueSoon ? "/api/tasks/deadlines/due-soon?" : "/api/tasks/deadlines/overdue?";
    var data = await requestJson(endpoint + params.join("&"));
    var label = mine ? T("tasks-chat-scope-mine", "my tasks") : (scope && scope.name ? scope.name : T("tasks-chat-scope-project", "project tasks"));
    reply(statusReply(label, data, "UTC"));
  }
  function stripAccents(value) { return String(value || "").normalize("NFD").replace(/[\u0300-\u036f]/g, "").replace(/\s+/g, " ").trim().toLowerCase(); }
  function zoneParts(ms, timeZone) {
    try {
      var parts = new Intl.DateTimeFormat("en-US", {
        timeZone: timeZone || "UTC", year: "numeric", month: "2-digit", day: "2-digit",
        hour: "2-digit", minute: "2-digit", second: "2-digit", hourCycle: "h23",
      }).formatToParts(new Date(ms));
      var map = {};
      parts.forEach(function (part) { map[part.type] = part.value; });
      return { year: +map.year, month: +map.month, day: +map.day, hour: (+map.hour) % 24, minute: +map.minute, second: +map.second };
    } catch (error) {
      var date = new Date(ms);
      return { year: date.getUTCFullYear(), month: date.getUTCMonth() + 1, day: date.getUTCDate(), hour: date.getUTCHours(), minute: date.getUTCMinutes(), second: date.getUTCSeconds() };
    }
  }
  function zoneOffsetMs(ms, timeZone) {
    var p = zoneParts(ms, timeZone);
    return Date.UTC(p.year, p.month - 1, p.day, p.hour, p.minute, p.second) - Math.floor(ms / 1000) * 1000;
  }
  function zonedTimeToUtc(year, month, day, hour, minute, timeZone) {
    var guess = Date.UTC(year, month - 1, day, hour, minute, 0), offset = zoneOffsetMs(guess, timeZone), target = guess - offset;
    var settled = zoneOffsetMs(target, timeZone);
    return settled === offset ? target : guess - settled;
  }
  function shiftDay(parts, delta) {
    var date = new Date(Date.UTC(parts.year, parts.month - 1, parts.day + delta, 12));
    return { year: date.getUTCFullYear(), month: date.getUTCMonth() + 1, day: date.getUTCDate() };
  }
  function validCalendarDate(year, month, day) {
    var date = new Date(Date.UTC(year, month - 1, day));
    return date.getUTCFullYear() === year && date.getUTCMonth() === month - 1 && date.getUTCDate() === day;
  }
  function ambiguousTime() { return { ok: false, reason: "ambiguous" }; }
  function parseRequestedFollowUp(text, timeZone, nowMs) {
    var t = stripAccents(text), tz = timeZone || "UTC", now = typeof nowMs === "number" ? nowMs : Date.now();
    var relative = t.match(/\b(?:em|in|daqui\s+a|dentro\s+de)\s+(\d{1,3})\s*(horas?|hours?|hrs?|h|minutos?|minutes?|mins?|min|dias?|days?)\b/);
    if (relative) {
      var amount = parseInt(relative[1], 10), unit = relative[2];
      if (!(amount > 0)) return ambiguousTime();
      var minutes = /^(h|hr)/.test(unit) ? 60 : /^(d|dia|day)/.test(unit) ? 1440 : 1;
      return { ok: true, explicit: true, targetMs: now + amount * minutes * 60000, timeZone: tz };
    }
    var nowParts = zoneParts(now, tz), dateParts = null;
    var iso = t.match(/\b(\d{4})-(\d{1,2})-(\d{1,2})\b/);
    var br = iso ? null : t.match(/\b(\d{1,2})\/(\d{1,2})(?:\/(\d{2,4}))?\b/);
    if (iso || br) {
      var year = iso ? parseInt(iso[1], 10) : (br[3] ? parseInt(br[3], 10) : nowParts.year);
      if (year < 100) year += 2000;
      var month = parseInt(iso ? iso[2] : br[2], 10), day = parseInt(iso ? iso[3] : br[1], 10);
      if (!validCalendarDate(year, month, day)) return ambiguousTime();
      dateParts = { year: year, month: month, day: day };
    } else {
      var shift = /\b(depois de amanha|day after tomorrow|after tomorrow)\b/.test(t) ? 2
        : /\b(amanha|tomorrow)\b/.test(t) ? 1 : /\b(hoje|today)\b/.test(t) ? 0 : null;
      if (shift != null) dateParts = shiftDay(nowParts, shift);
    }
    var hour = null, minute = 0, suffix = "", bare = false;
    var tm = t.match(/(?:^|[^\d])(\d{1,2})\s*(?:h(?:s)?|:)\s*(\d{2})(?:\s*(a\.?m\.?|p\.?m\.?))?(?![0-9])/);
    if (tm) { hour = parseInt(tm[1], 10); minute = parseInt(tm[2], 10); suffix = tm[3] || ""; }
    else if ((tm = t.match(/(?:^|[^\d])(\d{1,2})\s*h(?:s)?(?![a-z0-9])/))) { hour = parseInt(tm[1], 10); }
    else if ((tm = t.match(/(?:^|[^\d])(\d{1,2})\s*(a\.?m\.?|p\.?m\.?)(?![a-z])/))) { hour = parseInt(tm[1], 10); suffix = tm[2] || ""; }
    else if ((tm = t.match(/\b(?:at|as|a)\s+(\d{1,2})(?![0-9h:])/))) { hour = parseInt(tm[1], 10); bare = true; }
    if (hour == null) return { ok: true, explicit: false };
    if (!dateParts) return ambiguousTime();
    suffix = suffix.replace(/\./g, "").toLowerCase();
    if (suffix) {
      if (hour < 1 || hour > 12) return ambiguousTime();
      if (suffix === "pm") hour = hour === 12 ? 12 : hour + 12;
      else if (suffix === "am") hour = hour === 12 ? 0 : hour;
      else return ambiguousTime();
    } else if (bare && hour >= 1 && hour <= 12) return ambiguousTime();
    if (hour < 0 || hour > 23 || minute < 0 || minute > 59) return ambiguousTime();
    var targetMs = zonedTimeToUtc(dateParts.year, dateParts.month, dateParts.day, hour, minute, tz);
    if (!isFinite(targetMs)) return ambiguousTime();
    if (targetMs <= now) return { ok: false, reason: "past" };
    return { ok: true, explicit: true, targetMs: targetMs, timeZone: tz, hour: hour, minute: minute };
  }
  function buildFollowUpPayload(task, text, nowMs) {
    var timeZone = task.due_timezone || "UTC";
    var parsed = parseRequestedFollowUp(text, timeZone, nowMs);
    if (!parsed.ok) return { error: parsed };
    var dueMs = task.due_date ? Date.parse(task.due_date) : NaN;
    var payload = {
      action: "preview", mode: "follow_up_only", advance_minutes: 60, grace_minutes: 30, max_attempts: 1, retry_backoff_seconds: 300,
      timezone: timeZone, workday_start_minute: 540, workday_end_minute: 1020, expected_updated_at: task.updated_at || null,
      request_id: "chat-followup:" + task.id + ":" + (task.updated_at || "rev"),
    };
    if (parsed.explicit) {
      if (isNaN(dueMs)) return { error: { ok: false, reason: "no-deadline" } };
      var offset = Math.round((dueMs - parsed.targetMs) / 60000);
      if (Math.abs(offset) > 10080) return { error: { ok: false, reason: "range" } };
      if (offset >= 0) { payload.advance_minutes = offset; payload.grace_minutes = 0; }
      else { payload.advance_minutes = 0; payload.grace_minutes = -offset; }
    }
    return { payload: payload, requestedMs: parsed.explicit ? parsed.targetMs : null, timeZone: timeZone };
  }
  function followUpTimeErrorReply(reason) {
    if (reason === "past") return T("tasks-chat-deadline-past", "That follow-up time is already in the past. Choose a future time; no policy was created and no message was sent.");
    if (reason === "range") return T("tasks-chat-deadline-range", "That follow-up time is more than 7 days from the task deadline. Choose a closer time; no policy was created and no message was sent.");
    if (reason === "no-deadline") return T("tasks-chat-deadline-none", "Set a task deadline before scheduling a follow-up. No policy was created and no message was sent.");
    return T("tasks-chat-deadline-ambiguous", "I could not resolve a single future time from that request. Give the day and an explicit time, for example \"amanhã às 9h\" or \"tomorrow at 9am\"; no policy was created and no message was sent.");
  }
  async function resolveTaskForAction(text) {
    var id = selectedTaskId();
    if (id) return { id: id };
    var matches = existingTasksMatching(text);
    if (matches && matches.length > 1) {
      reply(T("tasks-chat-ambiguous-task",
        "Several tasks match that title ({count}). Select or name the task by ID; nothing was changed.", {
          count: matches.length,
        }));
      return null;
    }
    if (!matches || !matches.length) {
      reply(T("tasks-chat-select-task",
        "Select a task first (or include its task ID). No follow-up policy or transfer was created."));
      return null;
    }
    return { id: String(matches[0].id) };
  }
  function policyTimeline(preview, timeZone) {
    var policy = preview.policy || {}, next = preview.next_action || {};
    var stages = Array.isArray(next.stages) ? next.stages : [];
    var lines = [
      T("tasks-chat-preview-title", "Follow-up preview — no message sent yet"),
      T("tasks-chat-preview-owner", "Affected owner: {owner}", { owner: preview.owner_id || T("tasks-chat-unassigned", "unassigned") }),
      T("tasks-chat-preview-mode", "Mode: {mode} (no transfer)", { mode: policy.mode || "follow_up_only" }),
      T("tasks-chat-preview-timezone", "Time zone: {timezone}", { timezone: policy.timezone || timeZone || "UTC" }),
      T("tasks-chat-preview-grace", "Grace period: {minutes} minutes", { minutes: policy.grace_minutes != null ? policy.grace_minutes : 30 }),
      T("tasks-chat-preview-escalation", "Escalation path: {path}", {
        path: policy.escalation_lead_id ? policy.escalation_lead_id : T("tasks-chat-preview-no-escalation", "owner, then lead review"),
      }),
      T("tasks-chat-preview-stop", "Stop date: {stop}", {
        stop: policy.expires_at ? formatDate(policy.expires_at, policy.timezone || timeZone) : T("tasks-chat-preview-no-expiry", "until paused or cancelled"),
      }),
    ];
    stages.forEach(function (stage) {
      lines.push("- " + esc(stage.stage) + ": " + esc(formatDate(stage.scheduled_for, policy.timezone || timeZone)));
    });
    if (!stages.length && next.next_at) lines.push("- next: " + esc(formatDate(next.next_at, policy.timezone || timeZone)));
    lines.push(T("tasks-chat-preview-stats", "Preview writes: {writes}; sends: {sends}", {
      writes: preview.writes == null ? 0 : preview.writes, sends: preview.sends == null ? 0 : preview.sends,
    }));
    lines.push(T("tasks-chat-preview-actions",
      "Reply \"aprovar\" to approve this preview, \"cancelar\" to discard it, or \"pausar\" to pause later. Approval schedules at most one follow-up for this preview."));
    return lines.join("\n");
  }
  async function handleFollowUp(text) {
    var target = await resolveTaskForAction(text);
    if (!target) return;
    var detail = await requestJson("/api/tasks/" + encodeURIComponent(target.id) + "/deadline");
    var task = Object.assign({}, detail.task || {}, { id: target.id });
    var deadline = detail.deadline || {};
    var timeZone = task.due_timezone || deadline.due_timezone || "UTC";
    if (!task.due_timezone) task.due_timezone = timeZone;
    var built = buildFollowUpPayload(task, text, Date.now());
    if (built.error) { reply(followUpTimeErrorReply(built.error.reason)); return; }
    var payload = built.payload;
    var preview = await requestJson("/api/tasks/" + encodeURIComponent(target.id) + "/deadline/policy", { method: "POST", body: payload });
    pending = {
      kind: "followup", taskId: target.id, payload: payload, preview: preview,
      approved: false, title: task.title || target.id, updatedAt: task.updated_at || null,
    };
    reply(policyTimeline(preview, timeZone) + "\n[" +
      T("tasks-chat-open-task", "Open task") + "](app://tasks?task_id=" + encodeURIComponent(target.id) + ")");
  }
  async function handleRedistribute() {
    var targetId = selectedTaskId();
    if (!targetId) {
      var matches = existingTasksMatching("redistribua");
      if (matches && matches.length > 1) {
        reply(T("tasks-chat-ambiguous-task", "Several tasks match that title ({count}). Select or name the task by ID; nothing was changed.", { count: matches.length }));
        return;
      }
      if (matches && matches.length === 1) targetId = String(matches[0].id);
    }
    var target = targetId ? { id: targetId } : null;
    var lines = [
      T("tasks-chat-redistribute-title", "Redistribution preview — nothing transferred"),
      T("tasks-chat-redistribute-questions",
        "Unresolved conditions: which task/scope, the backup candidate, and whether a transfer is allowed. Default rule: follow up the current owner first; no automatic transfer without explicit approval."),
    ];
    if (!target) lines.push(T("tasks-chat-select-task", "Select a task first (or include its task ID). No follow-up policy or transfer was created."));
    if (target) {
      var result = await requestJson("/api/tasks/" + encodeURIComponent(target.id) + "/redistribution-preview", {
        method: "POST",
        body: { policy: { mode: "propose", active: false, trigger: "overdue", grace_business_days: 1 }, expected_updated_at: null },
      });
      var evaluation = result.evaluation || result;
      var eligible = Array.isArray(evaluation.eligible) ? evaluation.eligible : [];
      var triggerReason = String(evaluation.trigger_reason || evaluation.trigger || "").toLowerCase();
      var triggerLabel = triggerReason.indexOf("unanswered") >= 0 ? "unanswered" : "overdue";
      lines.push(T("tasks-chat-redistribute-rule", "Proposed rule: trigger {trigger}; grace {grace} business day(s); transfer mode {mode}.", {
        trigger: triggerLabel,
        grace: evaluation.grace_business_days != null ? evaluation.grace_business_days : 1,
        mode: "propose / follow-up only",
      }));
      lines.push(T("tasks-chat-redistribute-result", "Proposed owner: {owner}; eligible backups: {count}; requires approval: {approval}; capacity before → after: {before} → {after}; writes: {writes}; transfers: {transfers}", {
        owner: evaluation.proposed_assignee_id || T("tasks-chat-none", "none"),
        count: eligible.length,
        approval: evaluation.requires_approval ? T("tasks-chat-yes", "yes") : T("tasks-chat-no", "no"),
        before: evaluation.capacity_before != null ? evaluation.capacity_before : "—",
        after: evaluation.capacity_after != null ? evaluation.capacity_after : "—",
        writes: result.writes == null ? 0 : result.writes,
        transfers: result.transfers == null ? 0 : result.transfers,
      }));
      lines.push("[" + T("tasks-chat-open-task", "Open task") + "](app://tasks?task_id=" + encodeURIComponent(target.id) + ")");
    }
    reply(lines.join("\n"));
  }
  async function handlePause() {
    var taskId = pending && pending.taskId ? pending.taskId : selectedTaskId();
    if (!taskId) {
      reply(T("tasks-chat-select-task", "Select a task first (or include its task ID). No follow-up policy or transfer was created."));
      return;
    }
    var detail = await requestJson("/api/tasks/" + encodeURIComponent(taskId) + "/deadline");
    var task = detail.task || {};
    var updated = task.updated_at || (pending && pending.updatedAt) || null;
    await requestJson("/api/tasks/" + encodeURIComponent(taskId) + "/deadline/policy", {
      method: "POST",
      body: { action: "pause", expected_updated_at: updated, request_id: "chat-pause:" + taskId + ":" + (updated || Date.now()) },
    });
    if (pending && pending.taskId === taskId) pending.approved = true;
    reply(T("tasks-chat-paused", "Follow-up paused. Pending sends are suppressed and the pause is visible in Tasks. No transfer was executed.") +
      "\n[" + T("tasks-chat-open-task", "Open task") + "](app://tasks?task_id=" + encodeURIComponent(taskId) + ")");
  }
  async function handleApprove() {
    if (!pending) {
      reply(T("tasks-chat-no-preview", "No follow-up preview is waiting for approval. No change was made."));
      return;
    }
    if (pending.approved) {
      reply(T("tasks-chat-already-approved", "This preview is already approved with the same request ID; no duplicate follow-up was scheduled."));
      return;
    }
    pending.approved = true;
    var body = Object.assign({}, pending.payload, {
      action: "approve", expected_updated_at: pending.updatedAt, approval: true, request_id: pending.payload.request_id,
    });
    delete body.preview;
    var result = await requestJson("/api/tasks/" + encodeURIComponent(pending.taskId) + "/deadline/policy", { method: "POST", body: body });
    var policy = result.policy || {};
    reply(T("tasks-chat-approved",
      "Follow-up policy approved (status: {status}, mode: {mode}). Only this one follow-up rule is bound to request {request}. Confirmed by the service; no transfer was executed.", {
        status: policy.status || "active", mode: policy.mode || "follow_up_only", request: pending.payload.request_id,
      }) + "\n[" + T("tasks-chat-open-task", "Open task") + "](app://tasks?task_id=" + encodeURIComponent(pending.taskId) + ")");
  }
  async function execute(text, extra) {
    try {
      if (pending && isCancelWord(text)) {
        pending = null;
        reply(T("tasks-chat-cancelled-preview", "Preview cancelled. No policy was approved, no message was sent and no transfer was made."));
        return;
      }
      if (pending && isApproveWord(text)) { await handleApprove(); return; }
      if (isPauseWord(text)) { await handlePause(); return; }
      if (isRedistributeRequest(text)) { await handleRedistribute(text); return; }
      if (isFollowUpRequest(text)) { await handleFollowUp(text); return; }
      if (isReadOnlyQuery(text)) { await handleStatusQuery(text, extra); return; }
      reply(T("tasks-chat-not-handled", "I can list overdue/due-soon tasks read-only, preview a follow-up, or preview redistribution. No change was made."));
    } catch (error) {
      reply(T("tasks-chat-failed", "The task service did not confirm the operation ({detail}). No success is claimed and nothing was changed.", {
        detail: error && error.message ? error.message : "service unavailable",
      }));
    }
  }
  function intercept(text, extra) {
    if (BUSY || !text) return false;
    var wants = (pending && (isApproveWord(text) || isCancelWord(text) || isPauseWord(text))) ||
      isReadOnlyQuery(text) || isFollowUpRequest(text) || isRedistributeRequest(text) || isPauseWord(text);
    if (!wants) return false;
    BUSY = true;
    if (typeof window.addMessage === "function") window.addMessage("user", text);
    var input = document.getElementById("messageInput");
    if (input) { input.value = ""; if (input.style) input.style.height = ""; }
    if (typeof window.setChatStatus === "function") window.setChatStatus(T("tasks-chat-working", "Checking Tasks…"));
    execute(text, extra).then(finishBusy, finishBusy);
    return true;
  }
  function install() {
    if (window.__gbChatTaskDeadlinesInstalled) return;
    window.__gbChatTaskDeadlinesInstalled = true;
    var original = window.sendMessage;
    window.sendMessage = function (messageContent, extra) {
      var input = document.getElementById("messageInput");
      var text = String(messageContent || (input && input.value) || "").trim();
      var fileInput = document.getElementById("messageFile");
      var hasFiles = !!(extra && extra.__preparedAttachments && extra.__preparedAttachments.length) || !!(fileInput && fileInput.files && fileInput.files.length);
      if (!hasFiles && intercept(text, extra)) return;
      return typeof original === "function" ? original.apply(this, arguments) : undefined;
    };
    window.GBTasksChatDeadlines = {
      intercept: intercept, pending: function () { return pending; }, reset: function () { pending = null; BUSY = false; },
      isReadOnlyQuery: isReadOnlyQuery, isFollowUpRequest: isFollowUpRequest, isRedistributeRequest: isRedistributeRequest, projectScope: projectScope,
      parseRequestedFollowUp: parseRequestedFollowUp, parseFollowUpTime: parseRequestedFollowUp, buildFollowUpPayload: buildFollowUpPayload,
    };
  }
  install();
})(window, document);
