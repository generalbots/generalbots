"use strict";
(function () {
  var C = window.SheetReportingCore;
  var t = C.t;
  var FORMATS = ["PDF", "XLSX", "CSV"];
  var FREQUENCIES = ["daily", "weekly", "monthly"];
  var FREQ_KEYS = { daily: "sheet-rpt-freq-daily", weekly: "sheet-rpt-freq-weekly", monthly: "sheet-rpt-freq-monthly" };
  var DAYS = [1, 2, 3, 4, 5, 6, 0];
  var DAY_KEYS = { 1: "sheet-rpt-day-mon", 2: "sheet-rpt-day-tue", 3: "sheet-rpt-day-wed", 4: "sheet-rpt-day-thu", 5: "sheet-rpt-day-fri", 6: "sheet-rpt-day-sat", 0: "sheet-rpt-day-sun" };
  var DAY_FALLBACKS = { 1: "Monday", 2: "Tuesday", 3: "Wednesday", 4: "Thursday", 5: "Friday", 6: "Saturday", 0: "Sunday" };
  var PRINT_ENDPOINT = "/api/sheet/print-report";
  var server = window.SheetReportingScheduleServer || null;
  var loadedFor = "", loadingFor = "";
  function makeId(prefix) { return prefix + "-" + Date.now().toString(36) + "-" + Math.floor(Math.random() * 1e5).toString(36); }
  function recipients(value) {
    var seen = {};
    return String(value == null ? "" : value).split(",").map(function (item) { return item.trim(); })
      .filter(function (item) {
        if (item.length === 0) return false;
        var key = item.toLowerCase();
        if (seen[key]) return false;
        seen[key] = true;
        return true;
      });
  }
  function validatePolicy(policy) {
    var errors = [];
    var p = policy || {};
    if (!String(p.name || "").trim()) errors.push({ key: "sheet-rpt-policy-name-missing", fallback: "Enter a report name." });
    if (!C.parseRange(String(p.sourceRange || "").trim())) errors.push({ key: "sheet-rpt-invalid-range", fallback: "Enter a valid range such as A1:H60." });
    if (FORMATS.indexOf(p.format) < 0) errors.push({ key: "sheet-rpt-policy-format-invalid", fallback: "Choose PDF, XLSX or CSV." });
    if (FREQUENCIES.indexOf(p.frequency) < 0) errors.push({ key: "sheet-rpt-policy-frequency-invalid", fallback: "Choose daily, weekly or monthly." });
    if (!/^([01]\d|2[0-3]):[0-5]\d$/.test(String(p.timeOfDay || "09:00"))) errors.push({ key: "sheet-rpt-policy-time-invalid", fallback: "Enter a valid local time (HH:MM)." });
    var list = recipients(p.recipientList);
    if (!list.length || list.some(function (mail) { return !/^[^\s@,]+@[^\s@,]+\.[^\s@,]+$/.test(mail); })) {
      errors.push({ key: "sheet-rpt-policy-recipients-invalid", fallback: "Enter at least one valid email address." });
    }
    var rules = window.GBSheetReportRules;
    if (rules && typeof rules.validatePolicy === "function") {
      rules.validatePolicy({
        frequency: p.frequency, timeOfDay: p.timeOfDay, dayOfWeek: p.dayOfWeek,
        dayOfMonth: p.dayOfMonth, timezone: p.timezone, skippedPolicy: p.skippedPolicy,
        repeatedPolicy: p.repeatedPolicy,
      }).errors.forEach(function (code) {
        if (code !== "invalid-time") errors.push({ key: "sheet-rpt-sched-policy-invalid", fallback: "Report schedule time policy is invalid (" + code + ")." });
      });
    }
    return { ok: errors.length === 0, errors: errors };
  }
  function nextRun(policy, from) {
    var p = policy || {};
    var now = from instanceof Date ? from : new Date(from);
    var runTime = String(p.timeOfDay || "09:00").split(":");
    if (Number.isNaN(now.getTime()) || FREQUENCIES.indexOf(p.frequency) < 0
      || runTime.length !== 2 || !/^([01]\d|2[0-3])$/.test(runTime[0]) || !/^[0-5]\d$/.test(runTime[1])) return null;
    var date = new Date(now.getTime());
    date.setHours(Number(runTime[0]), Number(runTime[1]), 0, 0);
    if (p.frequency === "daily") {
      if (date.getTime() <= now.getTime()) date.setDate(date.getDate() + 1);
      return date;
    }
    if (p.frequency === "weekly") {
      var target = Number(p.dayOfWeek);
      if (!Number.isInteger(target) || target < 0 || target > 6) target = 1;
      var delta = (target - date.getDay() + 7) % 7;
      if (delta === 0 && date.getTime() <= now.getTime()) delta = 7;
      date.setDate(date.getDate() + delta);
      return date;
    }
    var dayOfMonth = Number(p.dayOfMonth);
    if (!Number.isInteger(dayOfMonth) || dayOfMonth < 1 || dayOfMonth > 28) dayOfMonth = 1;
    date.setDate(dayOfMonth);
    if (date.getTime() <= now.getTime()) {
      date.setMonth(date.getMonth() + 1);
      date.setDate(dayOfMonth);
    }
    return date;
  }
  function occurrenceKey(policy, when, scope) {
    var date = when instanceof Date ? when : new Date(when);
    if (!policy || !policy.id || Number.isNaN(date.getTime())) return "";
    var tenant = String(scope || C.sheetId() || "").trim();
    if (!tenant) return "";
    var bucket = Math.floor(date.getTime() / 60000) * 60000;
    return "sheet-report:" + tenant + ":" + String(policy.id).trim() + ":" + bucket;
  }
  function canRun(policy, actor) {
    if (!policy || !policy.enabled) return false;
    var actorId = String((actor && (actor.id || actor.user_id)) || "").trim();
    if (!actorId) return false;
    var owner = String(policy.ownerId || "").trim();
    if (!owner || owner === actorId) return true;
    var acl = policy.acl && typeof policy.acl === "object" ? policy.acl : {};
    var actorName = String((actor && (actor.name || actor.email || actor.displayName)) || "").trim();
    var role = String(acl[actorId] || (actorName ? acl[actorName] : "") || "").trim().toLowerCase();
    return ["edit", "editor", "write", "owner"].indexOf(role) >= 0;
  }
  function rangeParam(value) {
    var raw = String(value || "").trim().toUpperCase(), bang = raw.lastIndexOf("!");
    return bang >= 0 ? raw.slice(bang + 1) : raw;
  }
  function jobPayload(policy, when, actor, tenantId) {
    var valid = validatePolicy(policy || {});
    if (!valid.ok || !canRun(policy, actor)) return null;
    var date = when instanceof Date ? when : new Date(when);
    if (Number.isNaN(date.getTime())) return null;
    var scope = String(tenantId || C.sheetId() || "").trim();
    var key = occurrenceKey(policy, date, scope);
    if (!key) return null;
    var actorId = String((actor && (actor.id || actor.user_id)) || "").trim();
    var actorName = String((actor && (actor.name || actor.email || actor.displayName)) || "").trim();
    var owner = String(policy.ownerId || actorId).trim();
    return {
      kind: "sheet_report", tenant_id: scope, policy_id: policy.id, sheet_id: C.sheetId(),
      owner_id: owner, actor_id: actorId, actor_name: actorName,
      acl: policy.acl && typeof policy.acl === "object" ? policy.acl : {},
      range: String(policy.sourceRange || "").trim().toUpperCase(),
      format: String(policy.format || "").trim().toLowerCase(),
      recipients: recipients(policy.recipientList),
      timezone: String(policy.timezone || "UTC").trim() || "UTC",
      scheduled_for_ms: date.getTime(), occurrence_key: key, idempotency_key: key,
      enabled: Boolean(policy.enabled),
    };
  }
  function reportPayload(policy) {
    var setup = C.state().pageSetup || {};
    return {
      id: C.sheetId(), range: rangeParam(policy.sourceRange),
      orientation: setup.orientation, paper: setup.paper, scale_mode: setup.scaleMode,
      fit_to_width: setup.fitToWidth, percent: setup.percent, repeat_rows: setup.repeatRows,
      gridlines: Boolean(setup.gridlines), page_numbers: true, title: policy.name,
    };
  }
  function downloadReport(blob, filename) {
    var url = URL.createObjectURL(blob);
    var anchor = document.createElement("a");
    anchor.href = url;
    anchor.download = filename;
    anchor.rel = "noopener";
    anchor.style.display = "none";
    document.body.appendChild(anchor);
    anchor.click();
    setTimeout(function () {
      if (anchor.parentNode) anchor.parentNode.removeChild(anchor);
      URL.revokeObjectURL(url);
    }, 1500);
  }
  function runPolicy(policy, ctx) {
    if (!policy || policy.format !== "PDF" || !policy.enabled) return Promise.resolve(false);
    var session = window.GBSession;
    var security = window.GBSecurity;
    var transport = session && typeof session.fetchCookie === "function"
      ? session.fetchCookie.bind(session)
      : (security && typeof security.fetchCookie === "function" ? security.fetchCookie.bind(security) : null);
    if (!transport) return Promise.resolve(false);
    var filename = String(policy.name || "report").trim() + ".pdf";
    ctx.setStatus(t("sheet-rpt-export-progress", "Rendering the PDF on the server…"), false);
    return transport(PRINT_ENDPOINT, {
      method: "POST",
      headers: { "Content-Type": "application/json", Accept: "application/pdf" },
      body: JSON.stringify(reportPayload(policy)),
    }).then(function (response) {
      if (!response.ok) throw new Error("HTTP " + response.status);
      return response.blob();
    }).then(function (blob) {
      if (!blob || blob.size === 0) throw new Error(t("sheet-rpt-export-empty", "The server returned an empty PDF."));
      downloadReport(blob, filename);
      ctx.setStatus(t("sheet-rpt-export-done", "{ file } downloaded.", { file: filename }), false);
      return true;
    }).catch(function (error) {
      var reason = error && error.message ? error.message : "request failed";
      ctx.setStatus(t("sheet-rpt-export-failed", "PDF export failed ({ error }). Check the server and retry.", { error: reason }), true);
      return false;
    });
  }
  function sessionActor() {
    var session = window.GBSession;
    if (!session || !session.auth || typeof session.auth !== "object") return null;
    var id = String(session.auth.user_id || session.auth.id || "").trim();
    if (!id) return null;
    return { id: id, name: String(session.auth.user_name || session.auth.name || session.auth.email || "").trim() };
  }
  function addPolicy(fields) {
    var valid = validatePolicy(fields);
    if (!valid.ok) return valid;
    var name = String(fields.name).trim().slice(0, 80);
    var policy = {
      id: makeId("policy"), name: name,
      sourceRange: String(fields.sourceRange).trim().toUpperCase(),
      format: fields.format, frequency: fields.frequency,
      dayOfWeek: Number(fields.dayOfWeek), dayOfMonth: Number(fields.dayOfMonth),
      timeOfDay: String(fields.timeOfDay || "09:00").trim() || "09:00",
      timezone: String(fields.timezone || "UTC").trim() || "UTC",
      skippedPolicy: String(fields.skippedPolicy || "skip").trim() || "skip",
      repeatedPolicy: String(fields.repeatedPolicy || "first").trim() || "first",
      recipientList: recipients(fields.recipientList).join(", "),
      enabled: Boolean(fields.enabled),
      ownerId: String(fields.ownerId || "").trim().slice(0, 120),
      acl: fields.acl && typeof fields.acl === "object" ? fields.acl : {},
    };
    C.mutate(function (state) {
      if (!Array.isArray(state.schedules)) state.schedules = [];
      for (var index = 0; index < state.schedules.length; index++) {
        var existing = state.schedules[index];
        if (String(existing && existing.name || "").trim().toLowerCase() === name.toLowerCase()) {
          policy.id = existing.id || policy.id;
          state.schedules[index] = policy;
          return;
        }
      }
      state.schedules.push(policy);
    });
    return { ok: true, policy: policy, key: "sheet-rpt-sched-added", fallback: "Policy saved to the local preview." };
  }
  function removePolicy(id) {
    C.mutate(function (state) {
      state.schedules = state.schedules.filter(function (item) { return item.id !== id; });
    });
    return true;
  }
  function replacePolicy(policy) {
    C.mutate(function (state) {
      if (!Array.isArray(state.schedules)) state.schedules = [];
      var replaced = false;
      state.schedules = state.schedules.map(function (item) {
        if (item.id === policy.id || String(item.name || "").trim().toLowerCase() === String(policy.name || "").trim().toLowerCase()) {
          replaced = true;
          return policy;
        }
        return item;
      });
      if (!replaced) state.schedules.push(policy);
    });
  }
  function option(value, labelKey, labelFallback) {
    var item = C.element("option", "", t(labelKey, labelFallback));
    item.value = value;
    item.setAttribute("data-i18n", labelKey);
    return item;
  }
  function render(container, ctx) {
    container.textContent = "";
    if (server && typeof server.hasTransport === "function" && server.hasTransport()) {
      var sheetKey = typeof C.sheetId === "function" ? C.sheetId() : "current";
      if (loadedFor !== sheetKey && loadingFor !== sheetKey) {
        loadingFor = sheetKey;
        server.loadPolicies(sheetKey).then(function (list) {
          loadingFor = "";
          loadedFor = sheetKey;
          C.mutate(function (state) { state.schedules = list; state.localOnly = false; });
          ctx.rerender();
        }).catch(function () {
          loadingFor = "";
          loadedFor = sheetKey;
          ctx.setStatus(t("sheet-rpt-sched-load-failed", "Could not load report schedules from the server."), true);
        });
      }
    }
    var note = C.element("p", "ss-rpt-sched-note", t("sheet-rpt-sched-note",
      "Scheduled report policies use server PDF rendering with permission checks and duplicate protection; e-mail delivery is not implemented."));
    note.setAttribute("data-i18n", "sheet-rpt-sched-note"); container.appendChild(note);
    var form = C.element("div", "ss-rpt-form");
    var inputs = {};
    function text(key, fallback, type) {
      var input = C.element("input", "ss-rpt-input");
      input.type = type || "text";
      input.placeholder = t(key, fallback);
      input.setAttribute("data-i18n-placeholder", key);
      return input;
    }
    inputs.name = text("sheet-rpt-sched-name-ph", "Report name");
    inputs.sourceRange = text("sheet-rpt-sched-range-ph", "A1:H60");
    inputs.recipientList = text("sheet-rpt-sched-recipients-ph", "team@example.com, manager@example.com");
    inputs.format = C.element("select", "ss-rpt-input");
    FORMATS.forEach(function (value) { inputs.format.appendChild(option(value, "sheet-rpt-format-" + value.toLowerCase(), value)); });
    inputs.frequency = C.element("select", "ss-rpt-input");
    FREQUENCIES.forEach(function (value) { inputs.frequency.appendChild(option(value, "sheet-rpt-freq-" + value, value)); });
    inputs.timeOfDay = text("sheet-rpt-sched-time-ph", "09:00", "time");
    inputs.timeOfDay.value = "09:00";
    inputs.timezone = C.element("select", "ss-rpt-input");
    var zones = server && typeof server.timezoneList === "function" ? server.timezoneList() : ["UTC"];
    var defaultZone = server && typeof server.browserTimezone === "function" ? server.browserTimezone() : "UTC";
    if (zones.indexOf(defaultZone) < 0) zones = [defaultZone].concat(zones);
    zones.forEach(function (zone) {
      var zoneOption = C.element("option", "", zone);
      zoneOption.value = zone;
      inputs.timezone.appendChild(zoneOption);
    });
    inputs.timezone.value = defaultZone;
    inputs.skippedPolicy = C.element("select", "ss-rpt-input");
    inputs.skippedPolicy.appendChild(option("skip", "sheet-rpt-sched-skipped-skip", "Skip DST gap"));
    inputs.skippedPolicy.appendChild(option("next", "sheet-rpt-sched-skipped-next", "Run at next valid time"));
    inputs.skippedPolicy.value = "skip";
    inputs.repeatedPolicy = C.element("select", "ss-rpt-input");
    inputs.repeatedPolicy.appendChild(option("first", "sheet-rpt-sched-repeated-first", "Run once at first time"));
    inputs.repeatedPolicy.appendChild(option("second", "sheet-rpt-sched-repeated-second", "Use second repeated time"));
    inputs.repeatedPolicy.value = "first";
    inputs.dayOfWeek = C.element("select", "ss-rpt-input");
    DAYS.forEach(function (value) { inputs.dayOfWeek.appendChild(option(String(value), DAY_KEYS[value], DAY_FALLBACKS[value])); });
    inputs.dayOfWeek.value = "1";
    inputs.dayOfMonth = C.element("select", "ss-rpt-input");
    for (var day = 1; day <= 28; day++) {
      var dayOption = C.element("option", "", String(day));
      dayOption.value = String(day);
      inputs.dayOfMonth.appendChild(dayOption);
    }
    inputs.enabled = C.element("input", "ss-rpt-checkbox");
    inputs.enabled.type = "checkbox";
    inputs.enabled.checked = true;
    function row(key, fallback, control) {
      var label = C.element("label", "ss-rpt-field");
      label.appendChild(C.element("span", "ss-rpt-label", t(key, fallback)));
      label.appendChild(control);
      form.appendChild(label);
    }
    row("sheet-rpt-sched-name", "Report name", inputs.name);
    row("sheet-rpt-sched-range", "Source range", inputs.sourceRange);
    row("sheet-rpt-sched-format", "Format", inputs.format);
    row("sheet-rpt-sched-frequency", "Frequency", inputs.frequency);
    row("sheet-rpt-sched-time", "Run time", inputs.timeOfDay);
    row("sheet-rpt-sched-timezone", "Time zone", inputs.timezone);
    row("sheet-rpt-sched-skipped", "DST skipped time", inputs.skippedPolicy);
    row("sheet-rpt-sched-repeated", "DST repeated time", inputs.repeatedPolicy);
    row("sheet-rpt-sched-day", "Weekday", inputs.dayOfWeek);
    row("sheet-rpt-sched-dom", "Day of month", inputs.dayOfMonth);
    row("sheet-rpt-sched-recipients", "Recipients", inputs.recipientList);
    row("sheet-rpt-sched-enabled", "Enabled", inputs.enabled);
    var save = C.element("button", "ss-rpt-button", t("sheet-rpt-sched-add", "Save policy"));
    save.type = "button";
    save.setAttribute("data-i18n", "sheet-rpt-sched-add");
    save.addEventListener("click", function () {
      var actor = sessionActor();
      var result = addPolicy({
        name: inputs.name.value, sourceRange: inputs.sourceRange.value, format: inputs.format.value,
        frequency: inputs.frequency.value, timeOfDay: inputs.timeOfDay.value,
        timezone: inputs.timezone.value, skippedPolicy: inputs.skippedPolicy.value,
        repeatedPolicy: inputs.repeatedPolicy.value, dayOfWeek: inputs.dayOfWeek.value,
        dayOfMonth: inputs.dayOfMonth.value, recipientList: inputs.recipientList.value,
        enabled: inputs.enabled.checked, ownerId: actor ? actor.id : "",
      });
      var message = result.ok ? result : result.errors[0];
      ctx.setStatus(t(message.key, message.fallback), !result.ok);
      if (!result.ok) return;
      if (server && typeof server.hasTransport === "function" && server.hasTransport()) {
        ctx.setStatus(t("sheet-rpt-sched-save-progress", "Saving report schedule…"), false);
        server.savePolicy(result.policy).then(function (saved) {
          if (!saved.ok) {
            ctx.setStatus(t("sheet-rpt-sched-save-failed", "Could not save the report schedule: {error}", { error: saved.error }), true);
            return;
          }
          replacePolicy(saved.policy);
          ctx.setStatus(t("sheet-rpt-sched-added", "Report schedule saved."), false);
          ctx.rerender();
        });
      } else {
        ctx.rerender();
      }
    });
    form.appendChild(save);
    container.appendChild(form);
    var preview = C.element("p", "ss-rpt-status", "");
    preview.setAttribute("role", "status"); preview.setAttribute("aria-live", "polite");
    function updatePreview() {
      if (server && typeof server.ensureReportClient === "function") server.ensureReportClient();
      inputs.dayOfWeek.disabled = inputs.frequency.value !== "weekly";
      inputs.dayOfMonth.disabled = inputs.frequency.value !== "monthly";
      if (!inputs.enabled.checked) { preview.textContent = ""; return; }
      var policyPreview = {
        frequency: inputs.frequency.value, timeOfDay: inputs.timeOfDay.value,
        dayOfWeek: inputs.dayOfWeek.value, dayOfMonth: inputs.dayOfMonth.value,
        timezone: inputs.timezone.value, skippedPolicy: inputs.skippedPolicy.value,
        repeatedPolicy: inputs.repeatedPolicy.value,
      };
      var rules = window.GBSheetReportRules;
      if (rules && typeof rules.previewOccurrence === "function") {
        var occurrence = rules.previewOccurrence(policyPreview, Date.now());
        if (!occurrence || !occurrence.ok) { preview.textContent = ""; return; }
        var zone = occurrence.timezone || inputs.timezone.value;
        preview.textContent = t("sheet-rpt-sched-next", "Next run ({ timezone }): { when }", {
          timezone: zone, when: occurrence.next_local + " (" + zone + ")",
        });
        return;
      }
      var when = nextRun(policyPreview, new Date());
      if (!when) { preview.textContent = ""; return; }
      var local = typeof window.gbFormatDateTime === "function" ? window.gbFormatDateTime(when) : when.toLocaleString();
      preview.textContent = t("sheet-rpt-sched-next", "Next run (local preview): { when }", { when: local });
    }
    [inputs.frequency, inputs.timeOfDay, inputs.timezone, inputs.skippedPolicy,
      inputs.repeatedPolicy, inputs.dayOfWeek, inputs.dayOfMonth, inputs.enabled].forEach(function (control) {
      control.addEventListener("change", updatePreview);
    });
    updatePreview();
    container.appendChild(preview);
    var list = C.element("ul", "ss-rpt-list");
    var policies = C.state().schedules || [];
    if (!policies.length) list.appendChild(C.element("li", "ss-rpt-empty", t("sheet-rpt-sched-empty", "No scheduled report policies yet.")));
    policies.forEach(function (policy) {
      var item = C.element("li", "ss-rpt-list-item");
      var stateKey = policy.enabled ? "sheet-rpt-state-enabled" : "sheet-rpt-state-disabled";
      item.appendChild(C.element("span", "ss-rpt-item-label", t("sheet-rpt-sched-list-item",
        "{name} - {frequency} - {format} - {state}", {
          name: policy.name,
          frequency: t(FREQ_KEYS[policy.frequency] || policy.frequency, policy.frequency),
          format: policy.format,
          state: t(stateKey, policy.enabled ? "Enabled" : "Disabled"),
        })));
      if (policy.format === "PDF") {
        var run = C.element("button", "ss-rpt-button-small", t("sheet-rpt-export-pdf", "Export PDF"));
        run.type = "button";
        run.disabled = !policy.enabled;
        run.setAttribute("data-i18n", "sheet-rpt-export-pdf");
        run.addEventListener("click", function () { runPolicy(policy, ctx); });
        item.appendChild(run);
      }
      var remove = C.element("button", "ss-rpt-button-small", t("sheet-rpt-sched-remove", "Remove policy"));
      remove.type = "button";
      remove.setAttribute("data-i18n", "sheet-rpt-sched-remove");
      remove.addEventListener("click", function () {
        var finish = function () {
          removePolicy(policy.id);
          ctx.setStatus(t("sheet-rpt-sched-removed", "Report schedule removed."), false);
          ctx.rerender();
        };
        if (server && typeof server.hasTransport === "function" && server.hasTransport()) {
          server.deletePolicy(policy.id).then(function (deleted) {
            if (!deleted.ok) {
              ctx.setStatus(t("sheet-rpt-sched-remove-failed", "Could not remove the report schedule: {error}", { error: deleted.error }), true);
              return;
            }
            finish();
          });
        } else {
          finish();
        }
      });
      item.appendChild(remove);
      list.appendChild(item);
    });
    container.appendChild(list);
  }
  window.SheetReportingSchedule = {
    render: render, FORMATS: FORMATS, FREQUENCIES: FREQUENCIES, validatePolicy: validatePolicy,
    nextRun: nextRun, addPolicy: addPolicy, removePolicy: removePolicy, canRun: canRun,
    occurrenceKey: occurrenceKey, jobPayload: jobPayload, reportPayload: reportPayload, runPolicy: runPolicy,
    previewOccurrence: function (policy, nowMs) {
      return server && typeof server.previewOccurrence === "function" ? server.previewOccurrence(policy, nowMs) : null;
    },
  };
})();
