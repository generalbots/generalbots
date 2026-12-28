if (window.GBAppLifecycle) GBAppLifecycle.begin("timeclock");
"use strict";

(function() {
    function getTabs() {
        return Array.prototype.slice.call(document.querySelectorAll('.tc-tabs [data-tab-trigger]'));
    }
    function refreshActiveTab() {
        // Each tab owns its HTMX endpoint and any employee fields to include.
        var active = document.querySelector('.tc-tabs [data-tab-trigger].active');
        if (active) active.click();
    }
    var refreshBtn = document.getElementById("tc-refresh");
    if (refreshBtn) refreshBtn.addEventListener("click", refreshActiveTab);
    function activateTab(btn, focus) {
        var tabs = getTabs();
        tabs.forEach(function(b) {
            var isActive = b === btn;
            b.classList.toggle("active", isActive);
            b.setAttribute("aria-selected", isActive ? "true" : "false");
            b.tabIndex = isActive ? 0 : -1;
        });
        var panel = document.getElementById("tc-content");
        if (panel && btn && btn.id) panel.setAttribute("aria-labelledby", btn.id);
        if (focus && btn) btn.focus();
    }
    document.body.addEventListener("click", function(e) {
        var t = e.target.closest(".tc-tabs [data-tab-trigger]");
        if (t) activateTab(t, false);
    });
    document.body.addEventListener("keydown", function(e) {
        var current = e.target.closest(".tc-tabs [data-tab-trigger]");
        if (!current) return;
        var tabs = getTabs();
        var idx = tabs.indexOf(current);
        if (idx === -1) return;
        var next = null;
        if (e.key === "ArrowRight") next = tabs[(idx + 1) % tabs.length];
        else if (e.key === "ArrowLeft") next = tabs[(idx - 1 + tabs.length) % tabs.length];
        else if (e.key === "Home") next = tabs[0];
        else if (e.key === "End") next = tabs[tabs.length - 1];
        if (next) {
            e.preventDefault();
            next.click();
            activateTab(next, true);
        }
    });

    function tick() {
        var c = document.getElementById("tc-clock");
        var d = document.getElementById("tc-date");
        var z = document.getElementById("tc-zone");
        var now = new Date();
        if (c) {
            if (typeof window.GBDateTime !== "undefined" && window.GBDateTime.formatClock) {
                c.textContent = window.GBDateTime.formatClock(now);
            } else {
                var h = String(now.getHours()).padStart(2, "0");
                var m = String(now.getMinutes()).padStart(2, "0");
                var s = String(now.getSeconds()).padStart(2, "0");
                c.textContent = h + ":" + m + ":" + s;
            }
        }
        if (d) {
            try {
                d.textContent =
                    typeof window.GBDateTime !== "undefined" && window.GBDateTime.formatDateLong
                        ? window.GBDateTime.formatDateLong(now)
                        : gbFormatDate(now, { weekday: "long", year: "numeric", month: "long", day: "numeric" });
            } catch (e) {
                d.textContent = now.toDateString();
            }
        }
        if (z) {
            // Refresh every tick: the offset changes at a DST transition.
            var tz = "UTC";
            var offsetMin = -now.getTimezoneOffset();
            try { tz = Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC"; } catch (e) { tz = "UTC"; }
            var sign = offsetMin < 0 ? "-" : "+";
            var abs = Math.abs(offsetMin);
            z.textContent = tz + " (UTC" + sign + String(Math.floor(abs / 60)).padStart(2, "0") + ":" + String(abs % 60).padStart(2, "0") + ")";
        }
    }
    tick();
    if (window.GBAppLifecycle && GBAppLifecycle.interval) {
        GBAppLifecycle.interval("timeclock", tick, 1000);
    } else {
        setInterval(tick, 1000);
    }

    var overtimePending = null;
    var overtimeUnconfirmed = null;
    // #4039 — a submission owns the dialog session and form revision it was
    // created from. An answer may only close/reset that same, unchanged draft.
    var overtimeSession = 0;
    var overtimeRevision = 0;

    function overtimePendingMessage() {
        return t("timeclock-overtime-sending", "Sending the overtime request. Closing this dialog leaves it pending.");
    }
    function overtimeUnconfirmedMessage() {
        return t("timeclock-overtime-unconfirmed", "Delivery could not be confirmed. Check Overtime before sending again.");
    }
    function updateOvertimeControls() {
        if (!otForm) return;
        var submit = otForm.querySelector('button[type="submit"]');
        if (submit) submit.setAttribute("aria-disabled", String(!!overtimePending));
        otForm.setAttribute("aria-busy", String(!!overtimePending));
    }

    function openOtModal() {
        var m = document.getElementById("tc-ot-modal");
        if (m) {
            overtimeSession++;
            m.hidden = false;
            updateOvertimeControls();
            setStatus(overtimePending ? overtimePendingMessage() : "", false, "tc-ot-status");
            var first = m.querySelector("input, textarea, button");
            if (first) first.focus();
        }
    }
    function closeOtModal() {
        var m = document.getElementById("tc-ot-modal");
        if (!m) return;
        overtimeSession++;
        m.hidden = true;
        if (overtimePending) {
            setStatus(t("timeclock-overtime-close-pending",
                "An overtime request is still being sent. Closing only hid the form."), false);
        }
    }
    function t(key, fallback, params) {
        return window.gbT ? window.gbT(key, fallback, params) : fallback;
    }
    function setStatus(message, isError, statusId) {
        var el = document.getElementById(statusId || "tc-status");
        if (!el) return;
        el.textContent = message || "";
        el.classList.toggle("tc-status-error", !!isError);
    }
    document.body.addEventListener("click", function(e) {
        var backdrop = e.target.closest(".tc-modal");
        if (backdrop && e.target === backdrop && backdrop.id === "tc-ot-modal") closeOtModal();
    });
    document.addEventListener("keydown", function(e) {
        if (e.key !== "Escape") return;
        var m = document.getElementById("tc-ot-modal");
        if (m && !m.hidden) closeOtModal();
    });
    function useManualSelect(select, manual, message, statusId, focusManual) {
        select.hidden = true;
        select.disabled = true;
        select.removeAttribute("name");
        if (manual) {
            manual.hidden = false;
            manual.disabled = false;
            manual.focus && focusManual && manual.focus();
        }
        setStatus(message, true, statusId);
        if (manual) manual.setAttribute("aria-describedby", statusId || "tc-status");
    }
    function employeeEntries(data) {
        if (Array.isArray(data)) return data;
        if (!data || typeof data !== "object") return [];
        if (Array.isArray(data.items)) return data.items;
        return Array.isArray(data.employees) ? data.employees : [];
    }
    async function fillEmployeeSelect(selectId, manualId, statusId, focusManual) {
        var select = document.getElementById(selectId);
        var manual = document.getElementById(manualId);
        if (!select) return false;
        var message = t("timeclock-employees-failed", "Could not load employees. Enter an employee id instead.");
        try {
            var resp = await fetch("/api/hr/employees", { credentials: "same-origin" });
            var list;
            if (resp.status === 403) {
                // A worker can use their own verified link without HR directory access.
                var own = await fetch("/api/timeclock/workday", { credentials: "same-origin" });
                if (!own.ok) throw new Error("HTTP " + own.status);
                var day = await own.json();
                if (!day.employee_id || !day.can_allocate) {
                    if (day.allocation_message_key) {
                        message = t(day.allocation_message_key, day.allocation_message || message);
                    }
                    useManualSelect(select, manual, message, statusId, focusManual);
                    return false;
                }
                list = [{ id: day.employee_id, name: t("timeclock-employee", "Employee") }];
            } else {
                if (!resp.ok) throw new Error("HTTP " + resp.status);
                list = employeeEntries(await resp.json());
            }
            var current = select.value;
            var validEmployees = 0;
            while (select.options.length > 1) select.remove(1);
            list.forEach(function (emp) {
                if (!emp || !emp.id) return;
                var option = document.createElement("option");
                option.value = emp.id;
                option.textContent = emp.name || emp.full_name || emp.email || emp.id;
                select.appendChild(option);
                validEmployees += 1;
            });
            if (!validEmployees) {
                useManualSelect(select, manual, message, statusId, focusManual);
                return false;
            }
            select.hidden = false;
            select.disabled = false;
            select.name = "employee_id";
            if (manual) {
                manual.hidden = true;
                manual.disabled = true;
            }
            // Pick a real employee when the placeholder is still selected. A
            // fresh sample tenant should show the next valid punch without
            // requiring an extra, unexplained selection step. Preserve an
            // existing selection only when it is still present in the list.
            var hasCurrent = false;
            if (current) {
                for (var optionIndex = 1; optionIndex < select.options.length; optionIndex++) {
                    if (select.options[optionIndex].value === current) {
                        hasCurrent = true;
                        break;
                    }
                }
            }
            select.value = hasCurrent ? current : select.options[1].value;
            setStatus("", false, statusId);
            return true;
        } catch (err) {
            useManualSelect(select, manual, message, statusId, focusManual);
            return false;
        }
    }
    function loadEmployees() {
        return fillEmployeeSelect("tc-employee", "tc-employee-manual", "tc-status", true);
    }
    function currentPunchEmployee() {
        var manual = document.getElementById("tc-punch-employee-manual");
        if (manual && !manual.hidden && !manual.disabled) return (manual.value || "").trim();
        var select = document.getElementById("tc-punch-employee");
        if (select && !select.hidden && !select.disabled) return (select.value || "").trim();
        return "";
    }
    function refreshPunchDashboard() {
        var employee = currentPunchEmployee();
        var content = document.getElementById("tc-content");
        var tab = currentTabTrigger();
        if (tab && tab.getAttribute("data-tab-trigger") !== "dashboard") return;
        if (!employee || !content) return;
        // The dashboard fragment replaces only the panel contents, so retain
        // the employee key on the panel itself. This lets a second employee
        // selection reload the dashboard while avoiding duplicate requests
        // for the same employee during the punch-change event.
        if (content.getAttribute("data-timeclock-employee") === employee && content.querySelector(".tc-dashboard")) return;
        content.setAttribute("data-timeclock-employee", employee);
        if (window.htmx && typeof window.htmx.ajax === "function") {
            window.htmx.ajax("GET", "/suite/timeclock/fragments/dashboard", {
                target: "#tc-content",
                swap: "innerHTML",
                values: { employee_id: employee }
            });
        }
    }
    function dispatchPunchChanged() {
        // The first selection happens while #tc-content still shows the empty
        // prompt, so no inner dashboard listener exists yet. Load it directly.
        refreshPunchDashboard();
        if (!document.body || typeof CustomEvent === "undefined") return;
        document.body.dispatchEvent(new CustomEvent("tc-punch-changed"));
        return true;
    }
    function currentTabTrigger() {
        return document.querySelector(".tc-tabs [data-tab-trigger].active");
    }
    function reloadActiveTab() {
        if (!window.htmx) return;
        if (typeof window.htmx.ajax === "function") {
            var tab = currentTabTrigger();
            var url = tab ? tab.getAttribute("hx-get") : "";
            if (url) {
                var values = {};
                var employee = currentPunchEmployee();
                if (employee) values.employee_id = employee;
                window.htmx.ajax("GET", url, { target: "#tc-content", swap: "innerHTML", values: values });
                return;
            }
        }
        window.htmx.trigger("#tc-content", "load");
    }
    function currentPeriod() {
        var now = new Date();
        return String(now.getFullYear()) + "-" + String(now.getMonth() + 1).padStart(2, "0");
    }
    function loadPunchEmployees() {
        return fillEmployeeSelect("tc-punch-employee", "tc-punch-employee-manual", "tc-punch-status", false)
            .then(function (loaded) {
                var select = document.getElementById("tc-punch-employee");
                if (loaded && select && select.value) dispatchPunchChanged();
                return loaded;
            });
    }

    var openBtn = document.getElementById("tc-ot-open");
    var cancelBtn = document.getElementById("tc-ot-cancel");
    var otForm = document.getElementById("tc-ot-form");
    if (openBtn) openBtn.addEventListener("click", function () { loadEmployees(); openOtModal(); });
    if (cancelBtn) cancelBtn.addEventListener("click", closeOtModal);

    var punchSelect = document.getElementById("tc-punch-employee");
    var punchManual = document.getElementById("tc-punch-employee-manual");
    if (punchSelect) {
        punchSelect.addEventListener("change", dispatchPunchChanged);
        loadPunchEmployees();
    }
    if (punchManual) punchManual.addEventListener("change", dispatchPunchChanged);

    function overtimeFields(form) {
        var data = {};
        Array.prototype.forEach.call(form.elements, function(el) {
            if (el.name && !el.disabled) data[el.name] = el.value;
        });
        return data;
    }

    function overtimeEmployeeLabel(form, data) {
        var select = form && form.querySelector ? form.querySelector("#tc-employee") : null;
        var option = select && !select.disabled && select.selectedOptions && select.selectedOptions[0];
        return (option && option.textContent) || (data && data.employee_id) || "";
    }
    function overtimeContextMessage(key, fallback, sent) {
        return t(key, fallback, { employee: sent.employee, date: sent.date });
    }
    function overtimeFormOwns(form, sent) {
        if (!form || form.isConnected === false) return false;
        if (sent.session !== overtimeSession || sent.revision !== overtimeRevision) return false;
        return sent.snapshot === JSON.stringify(overtimeFields(form));
    }
    function setDraftOvertimeStatus(message, isError) {
        if (document.getElementById("tc-ot-status")) setStatus(message, isError, "tc-ot-status");
        else setStatus(message, isError);
    }
    function overtimeBackgroundStatus(message, isError) {
        var modal = document.getElementById("tc-ot-modal");
        var region = document.getElementById("tc-ot-background");
        if (modal && !modal.hidden && region) setStatus(message, isError, "tc-ot-background");
        else setStatus(message, isError);
    }
    function clearStaleOvertimePendingStatus() {
        var status = document.getElementById("tc-ot-status");
        if (status && status.textContent === overtimePendingMessage()) setStatus("", false, "tc-ot-status");
    }

    function submitOtForm(event) {
        if (event) event.preventDefault();
        var form = (event && (event.currentTarget || event.target)) || otForm;
        if (!form || !form.elements) return false;
        // One in-flight request per submission: a second click, Enter or a
        // repeated submit event reuses the pending snapshot instead of
        // posting the same overtime request again.
        if (overtimePending) {
            setStatus(overtimePendingMessage(), false, "tc-ot-status");
            return false;
        }
        if (typeof form.reportValidity === "function" && !form.reportValidity()) return false;
        var data = overtimeFields(form);
        var snapshot = JSON.stringify(data);
        if (snapshot === overtimeUnconfirmed) {
            setStatus(overtimeUnconfirmedMessage(), true, "tc-ot-status");
            return false;
        }
        var sent = {
            session: overtimeSession,
            revision: overtimeRevision,
            snapshot: snapshot,
            employee: overtimeEmployeeLabel(form, data),
            date: data.date || ""
        };
        data.client_timezone = (function() {
            try { return Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC"; } catch (e) { return "UTC"; }
        })();
        data.client_offset_minutes = -new Date().getTimezoneOffset();
        overtimePending = snapshot;
        updateOvertimeControls();
        setStatus(overtimePendingMessage(), false, "tc-ot-status");
        fetch("/api/timeclock/forms/overtime", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify(data)
        })
            .then(function(response) {
                return response.json().catch(function() { return {}; }).then(function(body) {
                    if (response.ok && (!body || body.ok !== false)) return body;
                    var error = new Error((body && (body.error || body.detail)) || ("HTTP " + response.status));
                    // A 4xx (except 408) is a definite refusal; anything else
                    // may still have created the record, so it stays unknown.
                    error.definitive = response.ok || (response.status >= 400 && response.status < 500 && response.status !== 408);
                    throw error;
                });
            })
            .then(function() {
                overtimeUnconfirmed = null;
                var current = overtimeFormOwns(form, sent);
                if (current) {
                    var modal = form.closest && form.closest(".tc-modal");
                    if (modal) modal.hidden = true;
                    overtimeSession++;
                    if (typeof form.reset === "function") form.reset();
                    setStatus(t("timeclock-requested", "Overtime request sent."), false);
                    setStatus("", false, "tc-ot-status");
                } else {
                    overtimeBackgroundStatus(overtimeContextMessage("timeclock-overtime-sent-for",
                        "Overtime request sent for {employee} on {date}.", sent), false);
                    clearStaleOvertimePendingStatus();
                }
                reloadActiveTab();
            })
            .catch(function(err) {
                var current = overtimeFormOwns(form, sent);
                if (err && err.definitive) {
                    if (current) {
                        setDraftOvertimeStatus(t("timeclock-request-failed", "Could not send the request: {error}",
                            { error: err.message || "" }), true);
                    } else {
                        overtimeBackgroundStatus(overtimeContextMessage("timeclock-overtime-refused-for",
                            "The overtime request for {employee} on {date} was refused.", sent), true);
                        clearStaleOvertimePendingStatus();
                    }
                    return;
                }
                overtimeUnconfirmed = snapshot;
                if (current) {
                    setDraftOvertimeStatus(overtimeUnconfirmedMessage(), true);
                } else {
                    overtimeBackgroundStatus(overtimeContextMessage("timeclock-overtime-unconfirmed-for",
                        "Delivery for {employee} on {date} could not be confirmed. Check Overtime.", sent), true);
                    clearStaleOvertimePendingStatus();
                }
            })
            .finally(function() {
                if (overtimePending === snapshot) overtimePending = null;
                updateOvertimeControls();
            });
        return false;
    }
    if (otForm) {
        otForm.addEventListener("submit", submitOtForm);
        otForm.addEventListener("input", function () { overtimeRevision++; });
        otForm.addEventListener("change", function () { overtimeRevision++; });
    }

    var reportBtn = document.getElementById("tc-report-generate");
    var reportPending = false;
    function updateReportControls() {
        if (!reportBtn) return;
        reportBtn.disabled = reportPending;
        reportBtn.setAttribute("aria-busy", String(reportPending));
    }
    function generateReport() {
        if (reportPending) return false;
        var period = currentPeriod();
        reportPending = true;
        updateReportControls();
        setStatus(t("timeclock-report-sending", "Generating report…"), false, "tc-report-status");
        fetch("/api/timeclock/reports", {
            method: "POST",
            credentials: "same-origin",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ period: period })
        })
            .then(function(response) {
                return response.json().catch(function() { return {}; }).then(function(body) {
                    if (response.ok) return body;
                    var error = new Error((body && (body.error || body.detail)) || ("HTTP " + response.status));
                    throw error;
                });
            })
            .then(function() {
                setStatus(t("timeclock-report-generated", "Report generated for {period}.",
                    { period: period }), false, "tc-report-status");
                var tab = currentTabTrigger();
                if (tab && tab.getAttribute("data-tab-trigger") === "reports") reloadActiveTab();
            })
            .catch(function(err) {
                setStatus(t("timeclock-report-failed", "Could not generate the report: {error}",
                    { error: err && err.message ? err.message : "" }), true, "tc-report-status");
            })
            .finally(function() {
                reportPending = false;
                updateReportControls();
            });
        return false;
    }
    if (reportBtn) reportBtn.addEventListener("click", generateReport);
})();
