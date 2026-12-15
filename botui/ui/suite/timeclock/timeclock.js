if (window.GBAppLifecycle) GBAppLifecycle.begin("timeclock");
"use strict";

(function() {
    function getTabs() {
        return Array.prototype.slice.call(document.querySelectorAll('.tc-tabs [data-tab-trigger]'));
    }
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
    var overtimeDialog = 0;
    var overtimeRevision = 0;
    var overtimeUnconfirmed = null;

    function openOtModal() {
        var m = document.getElementById("tc-ot-modal");
        if (m) {
            overtimeDialog++;
            m.hidden = false;
            updateOvertimeControls();
            setStatus(overtimePending ? overtimePendingMessage() : "", false, "tc-ot-status");
            var first = m.querySelector("input, textarea, button");
            if (first) first.focus();
        }
    }
    function closeOtModal() {
        var m = document.getElementById("tc-ot-modal");
        if (m) {
            overtimeDialog++;
            m.hidden = true;
            if (openBtn && openBtn.isConnected) openBtn.focus();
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
    async function fillEmployeeSelect(selectId, manualId, statusId, focusManual) {
        var select = document.getElementById(selectId);
        var manual = document.getElementById(manualId);
        if (!select) return false;
        var message = t("timeclock-employees-failed", "Could not load employees. Enter an employee id instead.");
        try {
            var resp = await fetch("/api/hr/employees", { credentials: "same-origin" });
            if (!resp.ok) throw new Error("HTTP " + resp.status);
            var data = await resp.json();
            var list = Array.isArray(data) ? data : (data.items || data.employees || []);
            var current = select.value;
            while (select.options.length > 1) select.remove(1);
            list.forEach(function (emp) {
                if (!emp || !emp.id) return;
                var option = document.createElement("option");
                option.value = emp.id;
                option.textContent = emp.name || emp.full_name || emp.email || emp.id;
                select.appendChild(option);
            });
            if (!list.length) {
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
            if (current) select.value = current;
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
    function dispatchPunchChanged() {
        if (!document.body || typeof CustomEvent === "undefined") return;
        document.body.dispatchEvent(new CustomEvent("tc-punch-changed"));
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
    if (openBtn) openBtn.addEventListener("click", function () {
        if (!overtimePending) loadEmployees();
        openOtModal();
    });
    if (cancelBtn) cancelBtn.addEventListener("click", closeOtModal);

    var punchSelect = document.getElementById("tc-punch-employee");
    var punchManual = document.getElementById("tc-punch-employee-manual");
    if (punchSelect) {
        punchSelect.addEventListener("change", dispatchPunchChanged);
        loadPunchEmployees();
    }
    if (punchManual) punchManual.addEventListener("change", dispatchPunchChanged);

    function updateOvertimeControls() {
        if (!otForm) return;
        var submit = otForm.querySelector('button[type="submit"]');
        if (submit) submit.setAttribute("aria-disabled", String(!!overtimePending));
        otForm.setAttribute("aria-busy", String(!!overtimePending && overtimePending.dialog === overtimeDialog));
    }

    function overtimePendingMessage() {
        return t("timeclock-overtime-sending", "Sending the overtime request. Closing this dialog leaves it pending.");
    }

    function overtimeFields(form) {
        var data = {};
        Array.prototype.forEach.call(form.elements, function(el) {
            if (el.name && !el.disabled) data[el.name] = el.value;
        });
        return data;
    }

    function submitOtForm(event) {
        event.preventDefault();
        var form = event.currentTarget || event.target;
        if (overtimePending || !form.reportValidity()) return;
        var data = overtimeFields(form);
        var key = JSON.stringify(data);
        if (key === overtimeUnconfirmed) {
            setStatus(t("timeclock-overtime-unconfirmed", "Delivery could not be confirmed. Check Overtime before sending again."), true, "tc-ot-status");
            return;
        }
        var employee = form.querySelector("#tc-employee");
        var option = employee && !employee.disabled && employee.selectedOptions && employee.selectedOptions[0];
        var sent = {
            dialog: overtimeDialog,
            revision: overtimeRevision,
            employee: option ? option.textContent : data.employee_id,
            date: data.date
        };
        overtimePending = sent;
        updateOvertimeControls();
        setStatus(overtimePendingMessage(), false, "tc-ot-status");
        try {
            data.client_timezone = Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC";
        } catch (error) {
            data.client_timezone = "UTC";
        }
        data.client_offset_minutes = -new Date().getTimezoneOffset();

        function sameDraft() {
            return form.isConnected && sent.dialog === overtimeDialog &&
                sent.revision === overtimeRevision && key === JSON.stringify(overtimeFields(form));
        }

        function contextMessage(messageKey, fallback) {
            return t(messageKey, fallback, { employee: sent.employee, date: sent.date });
        }

        function showOutcome(message, error, current) {
            if (!form.isConnected) return;
            setStatus(message, error, current ? "tc-ot-status" : "tc-status");
            var status = form.querySelector("#tc-ot-status");
            if (!current && status && status.textContent === overtimePendingMessage()) {
                setStatus("", false, "tc-ot-status");
            }
        }

        fetch("/api/timeclock/forms/overtime", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify(data)
        }).then(async function (response) {
            var result = await response.json().catch(function () { return null; });
            var current = sameDraft();
            if (response.ok && result && result.ok === true) {
                var message = contextMessage("timeclock-overtime-sent-context", "Overtime request sent for {employee} on {date}.");
                if (current) {
                    closeOtModal();
                    form.reset();
                }
                showOutcome(message, false, false);
                if (form.isConnected && window.htmx) htmx.trigger("#tc-content", "load");
                return;
            }
            if (response.status >= 400 && response.status < 500 && response.status !== 408) {
                var rejection = current
                    ? t("timeclock-send-failed", "Could not send the request.") + " " + ((result && (result.error || result.detail)) || "")
                    : contextMessage("timeclock-overtime-refused-context", "The overtime request for {employee} on {date} was refused.");
                showOutcome(rejection, true, current);
                return;
            }
            throw new Error("overtime delivery unconfirmed");
        }).catch(function () {
            overtimeUnconfirmed = key;
            showOutcome(contextMessage("timeclock-overtime-unconfirmed-context",
                "Delivery for {employee} on {date} could not be confirmed. Check Overtime before sending again."), true, sameDraft());
        }).finally(function () {
            if (overtimePending === sent) overtimePending = null;
            if (form.isConnected) updateOvertimeControls();
        });
    }

    if (otForm) {
        otForm.addEventListener("submit", submitOtForm);
        otForm.addEventListener("input", function () { overtimeRevision++; });
        otForm.addEventListener("change", function () { overtimeRevision++; });
    }
})();
