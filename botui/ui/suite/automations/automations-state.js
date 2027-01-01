"use strict";

const AutoState = {
    schedules: [],
    runs: {},
    conversationJobs: [],
    conversationJobsError: null,
    expandedRun: null,
    eventSources: {},
    editingId: null,
    pollTimer: null,
    saveInFlight: false,
    toggleInFlight: {}
};

function autoCsrfToken() {
    try {
        if (window.GBSecurity && typeof window.GBSecurity.getCsrfToken === "function") {
            const token = window.GBSecurity.getCsrfToken();
            if (token) return String(token);
        }
    } catch (error) { /* fall back to cookie */ }
    const match = String(document.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
    return match ? decodeURIComponent(match[1]) : "";
}

async function autoApi(endpoint, options = {}) {
    const raw = Object.assign({ "Content-Type": "application/json" }, options.headers || {});
    const headers = window.GBSecurity && typeof window.GBSecurity.buildAuthHeaders === "function"
        ? window.GBSecurity.buildAuthHeaders(raw)
        : raw;
    const method = String(options.method || "GET").toUpperCase();
    if (method !== "GET" && method !== "HEAD" &&
        !Object.keys(headers).some(function (key) { return key.toLowerCase() === "x-csrf-token"; })) {
        const token = autoCsrfToken();
        if (token) headers["X-CSRF-Token"] = token;
    }
    const send = window.GBSession && typeof window.GBSession.fetch === "function" ? window.GBSession.fetch.bind(window.GBSession) : fetch;
    const response = await send(endpoint, Object.assign({}, options, { headers }));
    if (!response.ok) {
        const body = await response.json().catch(() => ({}));
        const error = new Error(body.error || autoT("ann-api-failed", "Request failed ({status})", { status: response.status }));
        error.status = response.status;
        throw error;
    }
    return response.json();
}

function autoErrorText(error, key, fallback, params) {
    const status = error && error.status;
    if (status === 401 || status === 403) {
        return autoT("automations-permission-denied", "You do not have permission to view or change automations.");
    }
    if (status === 404) {
        return autoT("automations-not-found", "This automation item is no longer available.");
    }
    return autoT(key, fallback, Object.assign({
        error: error && error.message ? error.message : ""
    }, params || {}));
}

function autoInterpolate(text, params) {
    if (!params) return text;
    return Object.keys(params).reduce(function (value, name) {
        var escaped = name.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
        return value.replace(new RegExp("\\{\\s*\\$?" + escaped + "\\s*\\}", "g"), String(params[name]));
    }, text);
}

function autoT(key, fallback, params) {
    var text = fallback == null ? key : String(fallback);
    try {
        if (typeof window.gbT === "function") {
            var translated = window.gbT(key, fallback, params);
            if (translated != null && translated !== "") text = String(translated);
        }
    } catch (error) { /* keep bundled copy */ }
    return autoInterpolate(String(text), params);
}

function autoLocale() {
    return document.documentElement.lang || undefined;
}

function autoWeekdayName(day) {
    const date = new Date(Date.UTC(2024, 0, 1 + ((day + 6) % 7)));
    return date.toLocaleDateString(autoLocale(), { weekday: "long", timeZone: "UTC" });
}

function autoMonthName(month) {
    const date = new Date(Date.UTC(2024, Math.max(0, month - 1), 1));
    return date.toLocaleDateString(autoLocale(), { month: "long", timeZone: "UTC" });
}

function autoEsc(value) {
    const div = document.createElement("div");
    div.textContent = value == null ? "" : String(value);
    return div.innerHTML;
}

function autoSetState(message, isError) {
    const el = document.getElementById("auto-state");
    if (!el) return;
    el.textContent = message || "";
    el.classList.toggle("error", !!isError);
}

function autoUpdateDeliveryPreview() {
    const email = document.getElementById("auto-f-email");
    const sms = document.getElementById("auto-f-sms");
    const preview = document.getElementById("auto-delivery-preview");
    if (!email || !sms || !preview) return;
    const channels = [];
    if (email.checked) channels.push(autoT("ann-channel-email", "email"));
    if (sms.checked) channels.push(autoT("ann-channel-sms", "SMS"));
    preview.textContent = autoT("automations-delivery-preview",
        "Selected channels: {channels}. Runs require matching providers configured for the bot.", {
            channels: channels.length ? channels.join(", ") : autoT("automations-delivery-none", "none")
        });
}

function autoWireDeliveryPreview() {
    ["auto-f-email", "auto-f-sms"].forEach(function (id) {
        const field = document.getElementById(id);
        if (!field || field.dataset.deliveryPreviewBound === "1") return;
        field.dataset.deliveryPreviewBound = "1";
        field.addEventListener("change", autoUpdateDeliveryPreview);
    });
}

const AUTO_TIMEZONES = [
    "UTC", "America/Sao_Paulo", "America/New_York", "America/Chicago",
    "America/Los_Angeles", "Europe/London", "Europe/Lisbon", "Europe/Berlin",
    "Europe/Madrid", "Africa/Lagos", "Asia/Dubai", "Asia/Kolkata",
    "Asia/Tokyo", "Asia/Singapore", "Australia/Sydney"
];



function autoParseField(field, domain) {
    const values = new Set();
    for (const part of field.split(",")) {
        let expr = part.trim();
        let step = 1;
        const slash = expr.indexOf("/");
        if (slash !== -1) {
            step = parseInt(expr.slice(slash + 1), 10);
            if (!Number.isFinite(step) || step < 1) return null;
            expr = expr.slice(0, slash);
        }
        let lo = 0;
        let hi = domain - 1;
        if (expr !== "*" && expr !== "") {
            const dash = expr.indexOf("-");
            if (dash !== -1) {
                lo = parseInt(expr.slice(0, dash), 10);
                hi = parseInt(expr.slice(dash + 1), 10);
            } else {
                lo = parseInt(expr, 10);
                hi = step === 1 ? lo : domain - 1;
            }
            if (!Number.isFinite(lo) || !Number.isFinite(hi) || lo < 0 || hi < lo) return null;
        }
        for (let v = lo; v <= hi; v += step) values.add(v % domain);
    }
    return values;
}

function autoCronValues(expr) {
    const fields = String(expr || "").trim().split(/\s+/);
    if (fields.length !== 5) return null;
    const domains = [60, 24, 31, 12, 7];
    const parsed = [];
    for (let i = 0; i < 5; i++) {
        const set = autoParseField(fields[i], domains[i]);
        if (!set || set.size === 0) return null;
        parsed.push([...set].sort((a, b) => a - b));
    }
    return parsed;
}

function autoIsFull(values, size) {
    return values.length === size && values[0] === 0 && values[values.length - 1] === size - 1;
}

function autoStepSize(values, fullSize) {
    if (autoIsFull(values, fullSize)) return 0;
    if (values.length < 2 || values[0] !== 0) return -1;
    const step = values[1] - values[0];
    if (step <= 0) return -1;
    for (let i = 1; i < values.length; i++) {
        if (values[i] !== i * step) return -1;
    }
    return step;
}

function autoPad2(n) { return String(n).padStart(2, "0"); }

function autoDescribeCron(expr) {
    const parts = autoCronValues(expr);
    if (!parts) return "";
    const [mins, hours, doms, months, dows] = parts.map((v, i) => {
        if (i === 4) return v.map(d => (d === 0 ? 7 : d)).sort((a, b) => a - b);
        return v;
    });
    const dowNames = [...new Set(dows)].map(autoWeekdayName).join(", ");
    const timeText = hours.length === 1 && mins.length === 1
        ? autoT("ann-at-time", "at {time}", { time: autoPad2(hours[0]) + ":" + autoPad2(mins[0]) })
        : autoT("ann-at-minute-hour", "at minute {minutes} past hour {hours}", {
            minutes: mins.join(", "), hours: hours.join(", "),
        });
    const minStep = autoStepSize(mins, 60);
    if (hours.length === 24 && minStep > 0) {
        return autoT("ann-every-minutes-summary", "Every {step} minutes", { step: minStep });
    }
    if (hours.length === 24 && mins.length === 1) {
        return autoT("ann-hourly-summary", "Hourly at :{minute}", { minute: autoPad2(mins[0]) });
    }
    if (autoIsFull(doms, 31) && autoIsFull(months, 12) && autoIsFull(dows, 7)) {
        return autoT("ann-daily-summary", "Every day {time}", { time: timeText });
    }
    if (autoIsFull(doms, 31) && autoIsFull(months, 12)) {
        return autoT("ann-weekly-summary", "Weekly on {days} {time}", { days: dowNames, time: timeText });
    }
    if (autoIsFull(months, 12) && dows.length === 7) {
        const dayLabel = autoIsFull(doms, 31)
            ? autoT("ann-every-day", "every day")
            : autoT("ann-on-day-of-month", "on day {days} of the month", { days: doms.join(", ") });
        return autoT("ann-monthly-summary", "Monthly — {day} {time}", { day: dayLabel, time: timeText });
    }
    if (doms.length === 1 && months.length === 1 && dows.length === 7) {
        return autoT("ann-yearly-summary", "Yearly on {month} {day} {time}", {
            month: autoMonthName(months[0]), day: doms[0], time: timeText,
        });
    }
    return autoT("ann-runs-summary", "Runs {time}{days}", {
        time: timeText,
        days: dows.length < 7 ? autoT("ann-on-days", " on {days}", { days: dowNames }) : "",
    });
}

function autoTwo(n) { return String(n).padStart(2, "0"); }

function autoPresetForCron(expr) {
    const f = String(expr || "").trim().split(/\s+/);
    if (f.length !== 5) return { preset: "custom" };
    const [mi, h, dom, mon, dow] = f;
    const num = (value) => /^\d+$/.test(value);
    const step = mi.match(/^\*\/(\d+)$/);
    if (step && h === "*" && dom === "*" && mon === "*" && dow === "*") {
        return { preset: "minutes", every: parseInt(step[1], 10) };
    }
    if (num(mi) && h === "*" && dom === "*" && mon === "*" && dow === "*") {
        return { preset: "hourly", minute: parseInt(mi, 10) };
    }
    if (num(mi) && num(h)) {
        const time = autoTwo(parseInt(h, 10)) + ":" + autoTwo(parseInt(mi, 10));
        if (dom === "*" && mon === "*" && dow === "*") return { preset: "daily", time };
        if (dom === "*" && mon === "*" && dow === "1-5") return { preset: "weekdays", time };
        if (dom === "*" && mon === "*" && num(dow)) {
            return { preset: "weekly", time, weekday: parseInt(dow, 10) };
        }
        if (num(dom) && mon === "*" && dow === "*") {
            return { preset: "monthly", time, monthday: parseInt(dom, 10) };
        }
        if (num(dom) && num(mon) && dow === "*") {
            return { preset: "yearly", time, monthday: parseInt(dom, 10), month: parseInt(mon, 10) };
        }
    }
    return { preset: "custom" };
}

function autoTimeParts() {
    const value = document.getElementById("auto-f-time").value || "09:00";
    const [h, m] = value.split(":");
    return [parseInt(m || "0", 10), parseInt(h || "0", 10)];
}

function autoBuildCron() {
    const preset = document.getElementById("auto-f-preset").value;
    if (preset === "custom") {
        return document.getElementById("auto-f-cron").value.trim();
    }
    const [minute, hour] = autoTimeParts();
    switch (preset) {
        case "minutes": {
            const every = parseInt(document.getElementById("auto-f-every").value, 10);
            return every >= 1 && every <= 59 ? "*/" + every + " * * * *" : "";
        }
        case "hourly": {
            const m = parseInt(document.getElementById("auto-f-minute").value, 10);
            return m >= 0 && m <= 59 ? m + " * * * *" : "";
        }
        case "daily":
            return minute + " " + hour + " * * *";
        case "weekdays":
            return minute + " " + hour + " * * 1-5";
        case "weekly": {
            const weekday = document.getElementById("auto-f-weekday").value;
            return minute + " " + hour + " * * " + weekday;
        }
        case "monthly": {
            const day = parseInt(document.getElementById("auto-f-monthday").value, 10);
            return day >= 1 && day <= 31 ? minute + " " + hour + " " + day + " * *" : "";
        }
        case "yearly": {
            const day = parseInt(document.getElementById("auto-f-monthday").value, 10);
            const month = document.getElementById("auto-f-month").value;
            return day >= 1 && day <= 31 ? minute + " " + hour + " " + day + " " + month + " *" : "";
        }
        default:
            return "";
    }
}

const AUTO_FIELD_RANGES = [
    [0, 59, "ann-field-minute", "Minute"],
    [0, 23, "ann-field-hour", "Hour"],
    [1, 31, "ann-field-day", "Day"],
    [1, 12, "ann-field-month", "Month"],
    [0, 7, "ann-field-weekday", "Weekday"],
];

function autoCronRangeError(expr) {
    const fields = String(expr || "").trim().split(/\s+/);
    if (fields.length !== 5) return autoT("ann-cron-five-fields", "A cron expression needs exactly 5 fields.");
    for (let i = 0; i < 5; i++) {
        const [min, max, key, fallback] = AUTO_FIELD_RANGES[i];
        const label = autoT(key, fallback);
        for (const raw of fields[i].split(",")) {
            let part = raw;
            const slash = part.indexOf("/");
            if (slash !== -1) {
                const step = parseInt(part.slice(slash + 1), 10);
                if (!Number.isFinite(step) || step < 1) {
                    return autoT("ann-cron-step", "{field} step must be 1 or greater.", { field: label });
                }
                part = part.slice(0, slash);
            }
            if (part === "*") continue;
            const dash = part.indexOf("-");
            const lo = parseInt(dash === -1 ? part : part.slice(0, dash), 10);
            const hi = parseInt(dash === -1 ? part : part.slice(dash + 1), 10);
            if (!Number.isFinite(lo) || !Number.isFinite(hi)) {
                return autoT("ann-cron-number", "{field} must be a number.", { field: label });
            }
            if (lo < min || hi > max || lo > hi) {
                return autoT("ann-cron-range", "{field} must be {min}–{max}.", { field: label, min: min, max: max });
            }
        }
    }
    return "";
}

function autoValidationMessage(preset, cron) {
    if (!cron) {
        if (preset === "minutes") return autoT("ann-error-minutes", "Every N minutes needs a value between 1 and 59.");
        if (preset === "monthly" || preset === "yearly") return autoT("ann-error-day", "Day must be between 1 and 31.");
        return autoT("ann-error-choose", "Choose a repeat option.");
    }
    const rangeError = autoCronRangeError(cron);
    if (rangeError) return rangeError;
    if (!autoCronValues(cron)) {
        return autoT("ann-error-invalid", "The schedule is invalid.");
    }
    return "";
}

function autoSyncCron() {
    const preset = document.getElementById("auto-f-preset").value;
    document.querySelectorAll("#auto-preset-fields [data-preset]").forEach(function (field) {
        field.classList.toggle("hidden", !field.dataset.preset.split(" ").includes(preset));
    });
    document.getElementById("auto-cron-field").classList.toggle("hidden", preset !== "custom");
    const cron = autoBuildCron();
    document.getElementById("auto-f-cron").value = cron;
    updateCronPreview();
}

let autoPreviewTimer = null;
let autoPreviewSeq = 0;

function invalidateCronPreview() {
    if (autoPreviewTimer !== null) clearTimeout(autoPreviewTimer);
    autoPreviewTimer = null;
    autoPreviewSeq += 1;
    return autoPreviewSeq;
}

function autoTimezoneLabel(timezone) {
    return autoT("ann-next-runs-tz", "Timezone: {tz}", { tz: timezone || "UTC" });
}

function updateCronPreview() {
    const preset = document.getElementById("auto-f-preset").value;
    const cron = autoBuildCron();
    const preview = document.getElementById("auto-cron-preview");
    const error = document.getElementById("auto-cron-error");
    const next = document.getElementById("auto-next-runs");
    const tzLabel = document.getElementById("auto-next-runs-tz");
    const tzSelect = document.getElementById("auto-f-tz");
    const timezone = (tzSelect && tzSelect.value) || "UTC";
    const draftKey = AutoState.editingId || "new";
    const message = autoValidationMessage(preset, cron);
    const seq = invalidateCronPreview();
    const save = document.getElementById("auto-save");
    if (save) save.disabled = Boolean(message) || !document.getElementById("auto-f-title").value.trim() || !document.getElementById("auto-f-goal").value.trim();
    if (message) {
        preview.textContent = "";
        error.textContent = message;
        if (next) next.innerHTML = "";
        if (tzLabel) tzLabel.textContent = "";
        return;
    }
    error.textContent = "";
    preview.textContent = autoDescribeCron(cron);
    if (tzLabel) tzLabel.textContent = autoTimezoneLabel(timezone);
    autoPreviewTimer = setTimeout(function () {
        autoPreviewTimer = null;
        if (seq !== autoPreviewSeq || (AutoState.editingId || "new") !== draftKey) return;
        if (autoBuildCron() !== cron) return;
        autoApi("/api/automations/preview", {
            method: "POST",
            body: JSON.stringify({ cron_expr: cron, count: 3 }),
        }).then(function (data) {
            if (seq !== autoPreviewSeq || (AutoState.editingId || "new") !== draftKey || !next) return;
            next.innerHTML = "";
            if (tzLabel) tzLabel.textContent = autoTimezoneLabel(timezone);
            const runs = data && Array.isArray(data.next_runs) ? data.next_runs : [];
            runs.forEach(function (iso) {
                const item = document.createElement("li");
                try {
                    item.textContent = new Intl.DateTimeFormat(undefined, {
                        dateStyle: "medium", timeStyle: "short", timeZone: timezone,
                    }).format(new Date(iso));
                } catch (e) {
                    item.textContent = iso;
                }
                next.appendChild(item);
            });
        }).catch(function (err) {
            if (seq !== autoPreviewSeq || (AutoState.editingId || "new") !== draftKey || !error) return;
            error.textContent = err.message || autoT("ann-preview-failed", "Could not preview the schedule.");
        });
    }, 250);
}

function autoFillTimezones() {
    const select = document.getElementById("auto-f-tz");
    if (!select || select.options.length) return;
    for (const tz of AUTO_TIMEZONES) {
        const option = document.createElement("option");
        option.value = tz;
        option.textContent = tz;
        select.appendChild(option);
    }
}

function openScheduleModal(scheduleId) {
    AutoState.editingId = scheduleId || null;
    autoWirePresetControls();
    autoFillTimezones();
    const modal = document.getElementById("auto-modal");
    const form = document.getElementById("auto-form");
    if (!modal || !form) return;
    invalidateCronPreview();
    form.reset();
    document.getElementById("auto-cron-preview").textContent = "";
    document.getElementById("auto-cron-error").textContent = "";
    document.getElementById("auto-next-runs").innerHTML = "";
    const nextRunsTz = document.getElementById("auto-next-runs-tz");
    if (nextRunsTz) nextRunsTz.textContent = "";
    const schedule = scheduleId ? AutoState.schedules.find(s => s.id === scheduleId) : null;
    const presetSelect = document.getElementById("auto-f-preset");
    if (schedule) {
        document.getElementById("auto-modal-title").textContent = autoT("ann-edit-schedule", "Edit Schedule");
        document.getElementById("auto-f-title").value = schedule.title || "";
        document.getElementById("auto-f-goal").value = schedule.goal || "";
        const parsed = autoPresetForCron(schedule.cron_expr);
        presetSelect.value = parsed.preset;
        if (parsed.preset === "custom") {
            document.getElementById("auto-f-cron").value = schedule.cron_expr || "";
        }
        if (parsed.every) document.getElementById("auto-f-every").value = parsed.every;
        if (parsed.minute != null) document.getElementById("auto-f-minute").value = parsed.minute;
        if (parsed.time) document.getElementById("auto-f-time").value = parsed.time;
        if (parsed.weekday != null) document.getElementById("auto-f-weekday").value = parsed.weekday;
        if (parsed.monthday != null) document.getElementById("auto-f-monthday").value = parsed.monthday;
        if (parsed.month != null) document.getElementById("auto-f-month").value = parsed.month;
        const tz = document.getElementById("auto-f-tz");
        if ([...tz.options].some(o => o.value === schedule.timezone)) tz.value = schedule.timezone;
        const runtime = String(schedule.max_runtime_secs || 900);
        const runtimeSelect = document.getElementById("auto-f-runtime-preset");
        if ([...runtimeSelect.options].some(o => o.value === runtime)) {
            runtimeSelect.value = runtime;
            document.getElementById("auto-f-runtime").classList.add("hidden");
        } else {
            runtimeSelect.value = "custom";
            document.getElementById("auto-f-runtime").value = runtime;
            document.getElementById("auto-f-runtime").classList.remove("hidden");
        }
        const delivery = schedule.delivery || {};
        document.getElementById("auto-f-email").checked = delivery.email !== false;
        document.getElementById("auto-f-sms").checked = !!delivery.sms;
        document.getElementById("auto-delete").classList.remove("hidden");
    } else {
        document.getElementById("auto-modal-title").textContent = autoT("ann-new-schedule-title", "New Schedule");
        document.getElementById("auto-delete").classList.add("hidden");
        presetSelect.value = "daily";
        const localTz = Intl.DateTimeFormat().resolvedOptions().timeZone;
        document.getElementById("auto-f-tz").value = AUTO_TIMEZONES.includes(localTz) ? localTz : "UTC";
    }
    autoSyncCron();
    autoUpdateDeliveryPreview();
    modal.classList.add("open");
    document.getElementById("auto-f-title").focus();
}

function closeScheduleModal() {
    invalidateCronPreview();
    const preview = document.getElementById("auto-cron-preview");
    if (preview) preview.textContent = "";
    const error = document.getElementById("auto-cron-error");
    if (error) error.textContent = "";
    const next = document.getElementById("auto-next-runs");
    if (next) next.innerHTML = "";
    const nextRunsTz = document.getElementById("auto-next-runs-tz");
    if (nextRunsTz) nextRunsTz.textContent = "";
    const modal = document.getElementById("auto-modal");
    if (modal) modal.classList.remove("open");
    AutoState.editingId = null;
}



async function saveSchedule(event) {
    event.preventDefault();
    const saveBtn = document.getElementById("auto-save");
    if (AutoState.saveInFlight || (saveBtn && saveBtn.disabled)) return;
    const preset = document.getElementById("auto-f-preset").value;
    const cron = autoBuildCron();
    const runtimeSelect = document.getElementById("auto-f-runtime-preset").value;
    const runtime = runtimeSelect === "custom"
        ? parseInt(document.getElementById("auto-f-runtime").value, 10)
        : parseInt(runtimeSelect, 10);
    const existing = AutoState.editingId
        ? AutoState.schedules.find(s => s.id === AutoState.editingId)
        : null;
    const payload = {
        title: document.getElementById("auto-f-title").value.trim(),
        goal: document.getElementById("auto-f-goal").value.trim(),
        cron_expr: cron,
        timezone: document.getElementById("auto-f-tz").value || "UTC",
        max_runtime_secs: runtime || 900,
        delivery: {
            email: document.getElementById("auto-f-email").checked,
            sms: document.getElementById("auto-f-sms").checked
        },
        enabled: existing ? existing.enabled !== false : true
    };
    const message = autoValidationMessage(preset, cron);
    document.getElementById("auto-cron-error").textContent = message;
    if (!payload.title || !payload.goal || message) {
        autoSetState(autoT("ann-error-fix", "Fix the highlighted fields before saving."), true);
        return;
    }
    AutoState.saveInFlight = true;
    if (saveBtn) saveBtn.disabled = true;
    try {
        if (AutoState.editingId) {
            await autoApi("/api/automations/schedules/" + encodeURIComponent(AutoState.editingId), {
                method: "PUT",
                body: JSON.stringify(payload)
            });
        } else {
            let createUrl = "/api/automations/schedules";
            const botId = (window.__GB_SESSION__ || {}).bot_id || window.gbBotId;
            if (botId) createUrl += "?bot_id=" + encodeURIComponent(botId);
            await autoApi(createUrl, { method: "POST", body: JSON.stringify(payload) });
        }
        closeScheduleModal();
        await loadSchedulesAndRender();
    } catch (err) {
        const message = autoErrorText(err, "ann-save-failed", "Save failed");
        document.getElementById("auto-cron-error").textContent = message;
        autoSetState(autoErrorText(err, "ann-save-failed-detail", "Save failed: {error}"), true);
    } finally {
        AutoState.saveInFlight = false;
        if (saveBtn) saveBtn.disabled = false;
    }
}

async function deleteSelectedSchedule() {
    if (!AutoState.editingId) return;
    const id = AutoState.editingId;
    if (!await (window.GBModal||{confirm:confirm}).confirm(autoT("ann-delete-confirm", "Delete this schedule? Its run history will be kept."))) return;
    try {
        await autoApi("/api/automations/schedules/" + encodeURIComponent(id), { method: "DELETE" });
        closeScheduleModal();
        await loadSchedulesAndRender();
    } catch (err) {
        autoSetState(autoErrorText(err, "ann-delete-failed", "Delete failed: {error}"), true);
    }
}


function autoFillCalendarNames() {
    const weekday = document.getElementById("auto-f-weekday");
    const month = document.getElementById("auto-f-month");
    const locale = document.documentElement.lang || undefined;
    if (weekday && !weekday.options.length) {
        for (let i = 0; i < 7; i++) {
            const date = new Date(Date.UTC(2024, 0, 1 + i));
            const option = document.createElement("option");
            option.value = String(i === 6 ? 0 : i + 1);
            option.textContent = date.toLocaleDateString(locale, { weekday: "long", timeZone: "UTC" });
            weekday.appendChild(option);
        }
    }
    if (month && !month.options.length) {
        for (let i = 0; i < 12; i++) {
            const date = new Date(Date.UTC(2024, i, 1));
            const option = document.createElement("option");
            option.value = String(i + 1);
            option.textContent = date.toLocaleDateString(locale, { month: "long", timeZone: "UTC" });
            month.appendChild(option);
        }
    }
}

function autoWirePresetControls() {
    autoFillCalendarNames();
    autoWireDeliveryPreview();
    const preset = document.getElementById("auto-f-preset");
    if (!preset || window.__autoPresetControlsWired) return;
    window.__autoPresetControlsWired = true;
    preset.addEventListener("change", autoSyncCron);
    document.querySelectorAll("#auto-preset-fields input, #auto-preset-fields select").forEach(function (field) {
        field.addEventListener("input", function () {
            if (preset.value !== "custom") autoSyncCron();
        });
        field.addEventListener("change", function () {
            if (preset.value !== "custom") autoSyncCron();
        });
    });
    const cron = document.getElementById("auto-f-cron");
    if (cron) {
        cron.addEventListener("input", function () {
            if (preset.value === "custom") updateCronPreview();
        });
    }
    const tz = document.getElementById("auto-f-tz");
    if (tz) tz.addEventListener("change", updateCronPreview);
    ["auto-f-title", "auto-f-goal"].forEach(function (id) {
        const field = document.getElementById(id);
        if (field) field.addEventListener("input", updateCronPreview);
    });
    const runtime = document.getElementById("auto-f-runtime-preset");
    if (runtime) {
        runtime.addEventListener("change", function () {
            document.getElementById("auto-f-runtime").classList.toggle("hidden", runtime.value !== "custom");
        });
    }
}

if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", autoWirePresetControls);
} else {
    autoWirePresetControls();
}
