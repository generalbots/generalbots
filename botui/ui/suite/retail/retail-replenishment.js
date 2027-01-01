/* #4104 — Retail replenishment panel. It renders the pure model in
 * retail-replenishment-model.js and never writes a purchase or a stock change.
 * The panel is created lazily so the stock and alert views stay untouched. */
(function (global) {
    "use strict";

    var model = global.GBRetailReplenishmentModel;
    var DASH = model ? model.DASH : "—";

    function label(key, fallback, params) {
        try {
            var text = global.gbT ? (global.gbT(key, fallback, params) || fallback) : fallback;
            if (!params) return text;
            return Object.keys(params).reduce(function (value, name) {
                var escaped = name.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
                return value.replace(new RegExp("\\{\\s*\\$?" + escaped + "\\s*\\}", "g"), String(params[name]));
            }, text);
        } catch (error) {
            return fallback;
        }
    }

    function esc(value) {
        return String(value === null || value === undefined ? "" : value)
            .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
            .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
    }

    function qty(value) {
        return model ? model.quantityText(value) : DASH;
    }

    function confidenceLabel(confidence) {
        var key = "retail-replenish-conf-" + confidence;
        var fallback = {
            high: "High", medium: "Medium", low: "Low",
            none: "None", confirmed: "Confirmed", manual: "Manual"
        }[confidence] || "None";
        return label(key, fallback);
    }

    function basisText(plan) {
        var demand = plan.demand || {};
        var text;
        if (demand.state === "zero") text = label("retail-replenish-demand-zero", "Confirmed zero demand");
        else if (demand.state === "unmeasured") text = label("retail-replenish-demand-unmeasured", "Unmeasured period");
        else if (demand.state === "manual") text = label("retail-replenish-demand-manual", "Manual estimate: {value}/day", { value: qty(demand.demandPerDay) });
        else if (demand.state === "insufficient") text = label("retail-replenish-demand-insufficient", "Insufficient history: {days} of {required} selling days", { days: demand.measuredDays, required: plan.minHistoryDays });
        else text = label("retail-replenish-demand-measured", "Measured from {days} selling days", { days: demand.measuredDays });
        if (demand.missingDays) text += " · " + label("retail-replenish-missing-days", "{count} missing days", { count: demand.missingDays });
        if (demand.stockoutDays) text += " · " + label("retail-replenish-stockout-days", "{count} stockout days", { count: demand.stockoutDays });
        if (demand.spikes && demand.spikes.length) {
            text += " · " + label("retail-replenish-spike", "Promotional spike excluded: {date}", {
                date: demand.spikes[0].day === null ? DASH : model.isoDay(demand.spikes[0].day)
            });
        }
        return text + " · " + label("retail-replenish-confidence", "Confidence: {level}", { level: confidenceLabel(demand.confidence) });
    }

    function formulaText(plan) {
        var demand = plan.demandPerDay;
        if (plan.unlimited) return label("retail-replenish-unlimited", "Unlimited stock: no purchase is proposed.");
        if (plan.supplyState === "unavailable" || plan.supplyState === "missing") {
            return label("retail-replenish-supply-unavailable", "Stock supply is unavailable, so no purchase is proposed.");
        }
        if (demand === null) return label("retail-replenish-formula-unmeasured", "No demand estimate, so no target or purchase is proposed.");
        return qty(demand) + " × (" + qty(plan.leadDays) + " + " + qty(plan.reviewDays) + ") + " +
            qty(plan.safety) + " = " + qty(plan.target) + " · " +
            qty(plan.available) + " + " + qty(plan.dueInbound) + " = " + qty(plan.usableSupply) +
            " · max(0, " + qty(plan.target) + " − " + qty(plan.usableSupply) + ") = " + qty(plan.shortfall);
    }

    function arrivalText(list, emptyFallback) {
        if (!list.length) return label("retail-replenish-no-inbound", emptyFallback);
        return list.map(function (entry) {
            var reason = entry.reason ? " (" + label("retail-replenish-" + entry.reason, entry.reason) + ")" : "";
            return (entry.date || DASH) + " +" + qty(entry.quantity) + reason;
        }).join("; ");
    }

    function rowHtml(plan) {
        var subject = plan.product || plan.sku;
        if (plan.product && plan.sku) subject += " (" + plan.sku + ")";
        if (plan.variant) subject += " · " + plan.variant;
        if (plan.unit) subject += " / " + plan.unit;
        return "<tr>" +
            '<td data-replenish-plan="' + esc(model.planKey(plan)) + '">' + esc(subject) +
                '<span class="retail-row-branch" aria-hidden="true">' + esc(plan.branchName) + "</span></td>" +
            "<td>" + esc(plan.branchName) + "</td>" +
            "<td>" + esc(qty(plan.target)) + "</td>" +
            "<td>" + esc(qty(plan.usableSupply)) + "</td>" +
            "<td>" + esc(qty(plan.shortfall)) + "</td>" +
            "<td><strong>" + esc(qty(plan.suggested)) + "</strong></td>" +
            "<td>" + esc(plan.stockoutDate || DASH) + "</td>" +
            '<td class="retail-replenish-basis">' + esc(basisText(plan)) + "</td>" +
            "</tr>";
    }

    function detailHtml(plan) {
        var subject = plan.product || plan.sku;
        if (plan.sku) subject += " (" + plan.sku + ") · " + plan.branchName;
        var notes = [formulaText(plan)];
        notes.push(label("retail-replenish-arrivals-counted", "Counted arrivals: {list}", {
            list: arrivalText(plan.countedArrivals, "No confirmed arrival inside the horizon")
        }));
        if (plan.excludedArrivals.length) {
            notes.push(label("retail-replenish-arrivals-excluded", "Excluded arrivals: {list}", {
                list: arrivalText(plan.excludedArrivals, "None")
            }));
        }
        if (plan.interimShortage) notes.push(label("retail-replenish-interim", "Shortage before the horizon ends."));
        return "<li><strong>" + esc(subject) + "</strong><span>" + esc(notes.join(" · ")) + "</span></li>";
    }

    function readNumber(id) {
        var input = global.document && global.document.getElementById(id);
        return input ? model.finite(input.value) : null;
    }

    function stateList(state, names) {
        for (var i = 0; i < names.length; i += 1) {
            var value = state[names[i]];
            if (Array.isArray(value) && value.length) return value;
        }
        return [];
    }

    function collectOptions() {
        var state = (global._retail && global._retail.state) || {};
        var manual = readNumber("retail-replenish-demand");
        return {
            now: state.replenishmentNow || state.stockSnapshotAt || new Date(),
            assumptions: {
                leadDays: readNumber("retail-replenish-lead"),
                reviewDays: readNumber("retail-replenish-review"),
                safety: readNumber("retail-replenish-safety"),
                caseSize: readNumber("retail-replenish-case")
            },
            manualDemand: manual !== null, demandPerDay: manual,
            stock: state.stock || [],
            arrivals: stateList(state, ["arrivals", "inbound", "stockArrivals"]),
            sales: stateList(state, ["sales", "salesHistory"]),
            branch: state.currentBranch || "all"
        };
    }

    function render() {
        var document = global.document;
        if (!document || !model) return [];
        var body = document.getElementById("retail-replenish-tbody");
        var details = document.getElementById("retail-replenish-details");
        var note = document.getElementById("retail-replenish-note");
        if (!body) return [];
        var appState = (global._retail && global._retail.state) || {};
        if (appState.stockError || appState.stockDenied) {
            body.innerHTML = '<tr><td colspan="8" class="retail-empty">' +
                esc(label("retail-replenish-stock-unavailable", "Stock data is unavailable right now, so replenishment cannot be planned.")) + "</td></tr>";
            if (details) details.innerHTML = "";
            if (note) note.textContent = label("retail-replenish-readonly", "Planning only. No purchase, supplier contact or stock change.") +
                " · " + label("retail-replenish-stock-unavailable", "Stock data is unavailable right now, so replenishment cannot be planned.");
            return [];
        }
        var options = collectOptions();
        var plans = model.planAll(options);
        body.innerHTML = plans.length ? plans.map(rowHtml).join("")
            : '<tr><td colspan="8" class="retail-empty">' +
              esc(label("retail-replenish-empty", "No stock rows for this branch yet.")) + "</td></tr>";
        if (details) details.innerHTML = plans.map(detailHtml).join("");
        if (note) {
            note.textContent = label("retail-replenish-readonly", "Planning only. No purchase, supplier contact or stock change.") +
                " · " + label("retail-replenish-snapshot", "Source snapshot {time} · {count} stock rows", {
                    time: model.isoDay(model.dayValue(options.now)),
                    count: (options.stock || []).length
                });
        }
        return plans;
    }

    function fieldHtml(id, text, value, min, step) {
        return '<label><span>' + esc(text) + '</span><input type="number" min="' +
            min + '" step="' + step + '" id="' + id + '" value="' + value + '"></label>';
    }

    function watchStock() {
        var document = global.document;
        if (typeof global.MutationObserver !== "function" || !document) return;
        var tbody = document.getElementById("stock-tbody");
        if (!tbody || tbody.__replenishWatched) return;
        tbody.__replenishWatched = true;
        new global.MutationObserver(function () {
            var panel = document.getElementById("panel-replenishment");
            if (panel && panel.hidden === false) render();
        }).observe(tbody, { childList: true, subtree: true });
    }

    function ensureSurface() {
        var document = global.document;
        if (!document || !model || document.getElementById("retail-tab-replenishment")) return false;
        var tabs = document.querySelector(".retail-tabs");
        var content = document.querySelector(".retail-content");
        if (!tabs || !content) return false;
        var tab = document.createElement("button");
        tab.type = "button"; tab.id = "retail-tab-replenishment"; tab.className = "retail-tab";
        tab.setAttribute("role", "tab"); tab.setAttribute("aria-selected", "false");
        tab.setAttribute("aria-controls", "panel-replenishment"); tab.setAttribute("tabindex", "-1");
        tab.setAttribute("data-tab", "replenishment");
        tab.textContent = label("retail-replenish-tab", "Replenishment");
        tab.addEventListener("click", render);
        tabs.appendChild(tab);
        var panel = document.createElement("div");
        panel.id = "panel-replenishment"; panel.className = "retail-panel";
        panel.setAttribute("role", "tabpanel"); panel.setAttribute("aria-labelledby", "retail-tab-replenishment");
        panel.hidden = true;
        panel.innerHTML =
            '<div class="retail-replenish-controls">' +
            fieldHtml("retail-replenish-lead", label("retail-replenish-lead", "Supplier lead time (days)"), model.DEFAULTS.leadDays, 0, 1) +
            fieldHtml("retail-replenish-review", label("retail-replenish-review", "Days between reviews"), model.DEFAULTS.reviewDays, 0, 1) +
            fieldHtml("retail-replenish-safety", label("retail-replenish-safety", "Safety stock"), model.DEFAULTS.safety, 0, 1) +
            fieldHtml("retail-replenish-case", label("retail-replenish-case", "Case size"), model.DEFAULTS.caseSize, 1, 1) +
            fieldHtml("retail-replenish-demand", label("retail-replenish-manual-demand", "Manual demand per day"), "", 0, 0.1) +
            '<button type="button" class="retail-btn retail-btn-primary" id="retail-replenish-apply">' +
            esc(label("retail-replenish-apply", "Recalculate")) + "</button></div>" +
            '<p class="retail-scope-note" id="retail-replenish-note" role="status" aria-live="polite"></p>' +
            '<div class="retail-table-wrapper"><div class="retail-table-scroll" role="region" tabindex="0" aria-label="' +
            esc(label("retail-table-region-replenishment", "Replenishment table")) + '">' +
            '<table class="retail-table retail-replenish-table"><thead><tr>' +
            '<th scope="col">' + esc(label("retail-replenish-sku", "SKU")) + "</th>" +
            '<th scope="col">' + esc(label("retail-replenish-branch", "Branch")) + "</th>" +
            '<th scope="col">' + esc(label("retail-replenish-target", "Target cover")) + "</th>" +
            '<th scope="col">' + esc(label("retail-replenish-usable", "Usable supply")) + "</th>" +
            '<th scope="col">' + esc(label("retail-replenish-shortfall", "Shortfall")) + "</th>" +
            '<th scope="col">' + esc(label("retail-replenish-suggested", "Proposed purchase")) + "</th>" +
            '<th scope="col">' + esc(label("retail-replenish-stockout", "Projected stockout")) + "</th>" +
            '<th scope="col">' + esc(label("retail-replenish-basis", "Demand basis")) + "</th>" +
            '</tr></thead><tbody id="retail-replenish-tbody"></tbody></table></div></div>' +
            '<ul class="retail-replenish-details" id="retail-replenish-details"></ul>';
        content.appendChild(panel);
        var apply = document.getElementById("retail-replenish-apply");
        if (apply) apply.addEventListener("click", render);
        watchStock();
        return true;
    }

    global.GBRetailReplenishment = {
        DEFAULTS: model ? model.DEFAULTS : {},
        calculate: model ? model.calculate : function () { return null; },
        planAll: model ? model.planAll : function () { return []; },
        planKey: model ? model.planKey : function () { return ""; },
        render: render,
        ensureSurface: ensureSurface
    };

    if (ensureSurface()) render();
    else if (global.document && typeof global.document.addEventListener === "function") {
        global.document.addEventListener("DOMContentLoaded", function () {
            if (ensureSurface()) render();
        });
    }
})(typeof window !== "undefined" ? window : this);
