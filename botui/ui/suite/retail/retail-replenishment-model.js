/* #4104 — pure replenishment model, shared by the Retail panel and the offline
 * regression. It reads a stock snapshot, a dated inbound list and a sales
 * sample, then returns the target cover, usable supply, shortfall and a
 * pack-rounded proposal. Nothing is written: the planner is read-only. */
(function (global) {
    "use strict";

    var DASH = "—";
    var DAY_MS = 86400000;
    var DEFAULTS = {
        leadDays: 5, reviewDays: 2, safety: 4, caseSize: 1,
        minHistoryDays: 7, windowDays: 7, spikeFactor: 1.75
    };

    function finite(value) {
        if (value === null || value === undefined || value === "") return null;
        var number = Number(value);
        return Number.isFinite(number) ? number : null;
    }

    function pick(row, names) {
        if (!row) return null;
        for (var i = 0; i < names.length; i += 1) {
            if (row[names[i]] !== undefined && row[names[i]] !== null && row[names[i]] !== "") return row[names[i]];
        }
        return null;
    }

    function dayValue(value) {
        if (value instanceof Date && !isNaN(value.getTime())) {
            return Math.floor(Date.UTC(value.getFullYear(), value.getMonth(), value.getDate()) / DAY_MS);
        }
        var match = /^(\d{4})-(\d{2})-(\d{2})/.exec(String(value || "").trim().slice(0, 10));
        if (!match) return null;
        var day = Math.floor(Date.UTC(Number(match[1]), Number(match[2]) - 1, Number(match[3])) / DAY_MS);
        return isNaN(day) ? null : day;
    }

    function isoDay(day) {
        if (day === null || day === undefined || !Number.isFinite(Number(day))) return null;
        return new Date(Number(day) * DAY_MS).toISOString().slice(0, 10);
    }

    function today() {
        var now = new Date();
        return Math.floor(Date.UTC(now.getFullYear(), now.getMonth(), now.getDate()) / DAY_MS);
    }

    function quantityText(value) {
        var number = finite(value);
        if (number === null) return DASH;
        return String(Math.round(number * 100) / 100);
    }

    function median(values) {
        if (!values.length) return null;
        var sorted = values.slice().sort(function (a, b) { return a - b; });
        var middle = Math.floor(sorted.length / 2);
        return sorted.length % 2 ? sorted[middle] : (sorted[middle - 1] + sorted[middle]) / 2;
    }

    function assumption(input, row, names, fallback) {
        var fromInput = input && input.assumptions ? pick(input.assumptions, names) : null;
        var value = finite(fromInput);
        if (value === null) value = finite(pick(row, names));
        return value === null || value < 0 ? fallback : value;
    }

    function entryBelongsTo(entry, sku) {
        var identity = pick(entry, ["sku", "product_id"]);
        if (identity === null || !sku) return true;
        return String(identity) === String(sku);
    }

    function isVoidedSale(entry) {
        var statuses = [entry.status, entry.state, entry.payment_status, entry.paymentStatus, entry.paymentState,
            entry.sale_status, entry.order_status].map(function (value) {
            return String(value == null ? "" : value).trim().toLowerCase();
        });
        if (entry.refunded === true || entry.is_refunded === true || entry.voided === true ||
            entry.cancelled === true || entry.canceled === true) return true;
        return statuses.some(function (status) {
            return ["failed", "declined", "refunded",
                "void", "voided", "reversed", "cancelled", "canceled"].indexOf(status) !== -1;
        });
    }

    /* Sales basis: separates a measured sample from a missing one, marks
     * stockout days and promotional spikes, and never invents a demand rate
     * when there is no measurement and no manual estimate. */
    function demandBasis(input, row, minHistoryDays, sku) {
        var source = Array.isArray(input.sales) ? input.sales
            : Array.isArray(row && row.sales) ? row.sales : [];
        var measured = [];
        var stockoutDays = 0;
        var missingDays = 0;
        source.forEach(function (entry) {
            if (!entry || !entryBelongsTo(entry, sku) || isVoidedSale(entry)) return;
            var units = finite(pick(entry, ["units", "quantity", "sold", "demand"]));
            var day = dayValue(pick(entry, ["date", "day", "sold_on"]));
            if (entry.stockout === true || entry.stockout_day === true) stockoutDays += 1;
            if (units === null) { missingDays += 1; return; }
            measured.push({ day: day, units: units });
        });
        var windowDays = finite(input.windowDays);
        if (windowDays === null) windowDays = finite(input.assumptions && input.assumptions.windowDays);
        if (windowDays === null) windowDays = DEFAULTS.windowDays;
        if (windowDays !== null && windowDays > measured.length) {
            missingDays = Math.max(missingDays, windowDays - measured.length);
        }
        var values = measured.map(function (entry) { return entry.units; });
        var nonzero = values.filter(function (value) { return value > 0; });
        var center = median(nonzero);
        var spikes = [];
        var factor = finite(input.spikeFactor) || DEFAULTS.spikeFactor;
        if (measured.length >= 3 && center !== null && center > 0) {
            measured.forEach(function (entry) {
                if (entry.units > center * factor) spikes.push(entry);
            });
        }
        var usable = measured.length >= 3 ? measured.filter(function (entry) { return spikes.indexOf(entry) === -1; }) : measured;
        var sampleAverage = values.length ? values.reduce(function (sum, value) { return sum + value; }, 0) / values.length : null;
        var adjustedAverage = usable.length
            ? usable.reduce(function (sum, entry) { return sum + entry.units; }, 0) / usable.length
            : sampleAverage;
        var manual = finite(pick(input, ["demandPerDay", "demand_per_day"]));
        var basis = {
            measuredDays: measured.length, missingDays: missingDays, stockoutDays: stockoutDays,
            sampleAverage: sampleAverage, demandPerDay: adjustedAverage, spikes: spikes,
            source: "sample", confidence: "none", state: "unmeasured"
        };
        if (manual !== null && manual >= 0 && input.manualDemand === true) {
            basis.source = "manual"; basis.demandPerDay = manual; basis.state = "manual";
            basis.confidence = "manual";
            return basis;
        }
        if (manual !== null && manual >= 0) {
            basis.source = "provided"; basis.demandPerDay = manual; basis.state = "measured";
            basis.confidence = "medium";
        }
        if (!measured.length) return basis;
        if (values.every(function (value) { return value === 0; }) &&
            missingDays === 0 && measured.length >= minHistoryDays) {
            basis.state = "zero"; basis.confidence = "confirmed"; basis.demandPerDay = 0;
        } else if (measured.length < minHistoryDays || missingDays > 0) {
            basis.state = "insufficient";
            basis.confidence = basis.source === "provided" ? "medium" : "low";
        } else {
            basis.state = "measured";
            basis.confidence = (spikes.length || missingDays > 0) ? "medium" : "high";
        }
        return basis;
    }

    function isConfirmed(entry) {
        if (!entry) return false;
        if (entry.confirmed === true || entry.is_confirmed === true) return true;
        var status = String(pick(entry, ["status", "state"]) || "").toLowerCase();
        return status === "confirmed" || status === "approved" || status === "scheduled";
    }

    function arrivalState(entry) {
        var status = String(pick(entry, ["status", "state"]) || "").toLowerCase();
        if (entry.cancelled === true || status === "cancelled" || status === "canceled") return "cancelled";
        if (entry.confirmed === false || status === "pending" || status === "planned" || status === "tentative") return "unconfirmed";
        return isConfirmed(entry) ? "confirmed" : "unconfirmed";
    }

    /* Only a useful arrival counts: confirmed, positive, not past and not
     * after the cover horizon. Everything else is reported with its reason. */
    function splitArrivals(input, nowDay, horizonEnd, sku) {
        var rows = Array.isArray(input.arrivals) ? input.arrivals
            : Array.isArray(input.inbound) ? input.inbound : [];
        var counted = [];
        var excluded = [];
        rows.forEach(function (entry) {
            if (!entry || !entryBelongsTo(entry, sku)) return;
            var day = dayValue(pick(entry, ["date", "eta", "expected_date", "expected_at", "due"]));
            var quantity = finite(pick(entry, ["quantity", "qty", "units"]));
            var state = arrivalState(entry);
            if (quantity === null || quantity <= 0) {
                excluded.push({ date: isoDay(day), quantity: quantity, reason: "invalid" });
                return;
            }
            if (state === "cancelled" || state === "unconfirmed") {
                excluded.push({ date: isoDay(day), quantity: quantity, reason: state });
                return;
            }
            if (day === null) {
                excluded.push({ date: null, quantity: quantity, reason: "undated" });
                return;
            }
            if (day < nowDay) {
                excluded.push({ date: isoDay(day), quantity: quantity, reason: "past" });
                return;
            }
            if (horizonEnd !== null && day > horizonEnd) {
                excluded.push({ date: isoDay(day), quantity: quantity, reason: "late" });
                return;
            }
            counted.push({ date: isoDay(day), day: day, quantity: quantity });
        });
        counted.sort(function (a, b) { return a.day - b.day; });
        return { counted: counted, excluded: excluded };
    }

    function projectStockout(nowDay, available, demand, counted) {
        if (available === null || demand === null || demand <= 0) return null;
        var balance = available;
        var byDay = {};
        counted.forEach(function (entry) {
            byDay[entry.day] = (byDay[entry.day] || 0) + entry.quantity;
        });
        for (var offset = 0; offset <= 730; offset += 1) {
            var day = nowDay + offset;
            if (byDay[day]) balance += byDay[day];
            if (balance < demand) return isoDay(day);
            balance -= demand;
        }
        return null;
    }

    function calculate(input) {
        var source = input || {};
        var row = source.row || {};
        var nowDay = source.now === undefined ? today() : dayValue(source.now);
        if (nowDay === null) nowDay = today();
        var leadDays = assumption(source, row, ["leadDays", "lead_days", "lead_time_days", "supplier_lead_days"], DEFAULTS.leadDays);
        var reviewDays = assumption(source, row, ["reviewDays", "review_days"], DEFAULTS.reviewDays);
        var safety = assumption(source, row, ["safety", "safety_stock", "min"], DEFAULTS.safety);
        var caseSize = assumption(source, row, ["caseSize", "case_size", "pack_size"], DEFAULTS.caseSize);
        var minHistoryDays = assumption(source, row, ["minHistoryDays"], DEFAULTS.minHistoryDays);
        var available = finite(pick(row, ["available"]));
        var onHand = finite(pick(row, ["on_hand", "onHand", "quantity", "quantity_on_hand"]));
        var reserved = finite(pick(row, ["reserved", "quantity_reserved"]));
        var availability = String(pick(row, ["availability"]) || "").trim().toLowerCase();
        var unavailable = availability === "unavailable";
        var unlimited = availability === "unlimited" ||
            (available !== null && available < 0) ||
            (onHand !== null && onHand < 0);
        if (unavailable || unlimited) {
            available = null;
            onHand = null;
        } else if (available === null && onHand !== null) {
            available = onHand - (reserved === null ? 0 : reserved);
        }
        var supplyState = unlimited ? "unlimited" : unavailable ? "unavailable"
            : available === null ? "missing" : "finite";
        var sku = String(pick(row, ["sku", "product_id", "id"]) || "");
        var branch = String(pick(row, ["branch_id", "branch_code", "branch", "branch_name"]) || "");
        var horizonEnd = nowDay + Math.round(leadDays) + Math.round(reviewDays);
        var arrivals = splitArrivals(source, nowDay, horizonEnd, sku);
        var basis = demandBasis(source, row, minHistoryDays, sku);
        var dueInbound = arrivals.counted.reduce(function (sum, entry) { return sum + entry.quantity; }, 0);
        var usable = available === null ? null : available + dueInbound;
        var demand = basis.demandPerDay;
        var target = demand === null ? null : demand * (leadDays + reviewDays) + safety;
        var deficit = unlimited ? 0 : (target === null || usable === null ? null : Math.max(0, target - usable));
        var suggested = deficit === null ? null : (deficit > 0 && caseSize > 0 ? Math.ceil(deficit / caseSize) * caseSize : 0);
        var stockoutDate = projectStockout(nowDay, available, demand, arrivals.counted);
        var stockoutDay = dayValue(stockoutDate);
        return {
            readOnly: true,
            sku: sku,
            product: String(pick(row, ["product", "name", "product_name"]) || ""),
            variant: String(pick(row, ["variant", "variant_name", "variant_id"]) || ""),
            unit: String(pick(row, ["unit", "uom", "unit_of_measure"]) || ""),
            branch: branch,
            branchName: String(pick(row, ["branch_name", "branch"]) || branch),
            onHand: onHand, reserved: reserved, available: available,
            availability: unlimited ? "unlimited" : unavailable ? "unavailable" : null,
            supplyState: supplyState, unlimited: unlimited,
            leadDays: leadDays, reviewDays: reviewDays, safety: safety, caseSize: caseSize,
            minHistoryDays: minHistoryDays,
            target: target, dueInbound: dueInbound, usableSupply: usable,
            shortfall: deficit, suggested: suggested,
            horizonEnd: isoDay(horizonEnd), stockoutDate: stockoutDate,
            interimShortage: stockoutDay !== null && stockoutDay < horizonEnd,
            demand: basis, demandPerDay: demand,
            countedArrivals: arrivals.counted, excludedArrivals: arrivals.excluded,
            snapshot: {
                at: isoDay(nowDay), sampleDays: basis.measuredDays,
                arrivals: arrivals.counted.length + arrivals.excluded.length,
                source: String(source.source || "stock")
            }
        };
    }

    function planKey(plan) {
        return [plan.branch, plan.sku, plan.variant, plan.unit].join("|");
    }

    function matchesBranch(row, keys) {
        if (!keys) return true;
        var values = [row.branch_id, row.branch_code, row.branch, row.branch_name];
        return values.some(function (value) {
            return value !== null && value !== undefined && value !== "" && keys.indexOf(String(value)) !== -1;
        });
    }

    function branchKeysFor(branch) {
        if (!branch || branch === "all") return null;
        var keys = [String(branch)];
        var app = global._retail;
        if (app && typeof app.branchKeys === "function") {
            try {
                var resolved = app.branchKeys(branch);
                if (Array.isArray(resolved)) keys = resolved;
            } catch (error) { /* fall back to the raw branch key */ }
        }
        return keys.map(String);
    }

    function rowIdentities(row) {
        return [row.sku, row.product_id, row.id].filter(function (value) {
            return value !== null && value !== undefined && value !== "";
        }).map(String);
    }

    function branchValues(object) {
        return [object.branch_id, object.branch_code, object.branch, object.branch_name]
            .filter(function (value) { return value !== null && value !== undefined && value !== ""; })
            .map(String);
    }

    function scopedEntries(list, row, keys) {
        var identities = rowIdentities(row);
        var rowBranch = branchValues(row);
        var accepted = keys || branchKeysFor(pick(row, ["branch_id", "branch_code", "branch", "branch_name"]));
        return (Array.isArray(list) ? list : []).filter(function (entry) {
            if (!entry) return false;
            var identity = pick(entry, ["sku", "product_id"]);
            if (identity === null || identities.indexOf(String(identity)) === -1) return false;
            var entryBranch = branchValues(entry);
            if (!entryBranch.length) return !rowBranch.length && !keys;
            if (!accepted) return true;
            return entryBranch.some(function (value) { return accepted.indexOf(value) !== -1; });
        });
    }

    function planAll(input) {
        var source = input || {};
        var stock = Array.isArray(source.stock) ? source.stock : [];
        var keys = branchKeysFor(source.branch);
        var plans = [];
        stock.forEach(function (row) {
            if (!row || !matchesBranch(row, keys)) return;
            var sku = String(pick(row, ["sku", "product_id", "id"]) || "");
            if (!sku) return;
            var inlineArrivals = Array.isArray(row.arrivals) && row.arrivals.length ? row.arrivals
                : Array.isArray(row.inbound) && row.inbound.length ? row.inbound
                : Array.isArray(row.confirmed_arrivals) && row.confirmed_arrivals.length ? row.confirmed_arrivals : null;
            var inlineSales = Array.isArray(row.sales) && row.sales.length ? row.sales
                : Array.isArray(row.sales_history) && row.sales_history.length ? row.sales_history
                : Array.isArray(row.history) && row.history.length ? row.history : null;
            plans.push(calculate({
                row: row, now: source.now, assumptions: source.assumptions,
                windowDays: source.windowDays, spikeFactor: source.spikeFactor,
                manualDemand: source.manualDemand, demandPerDay: source.demandPerDay,
                arrivals: inlineArrivals || scopedEntries(source.arrivals, row, keys),
                sales: inlineSales || scopedEntries(source.sales, row, keys),
                source: source.source
            }));
        });
        plans.sort(function (a, b) {
            if (a.branchName !== b.branchName) return a.branchName < b.branchName ? -1 : 1;
            return a.sku < b.sku ? -1 : a.sku > b.sku ? 1 : 0;
        });
        return plans;
    }

    global.GBRetailReplenishmentModel = {
        DEFAULTS: DEFAULTS, DASH: DASH,
        finite: finite, pick: pick, dayValue: dayValue, isoDay: isoDay,
        quantityText: quantityText, median: median,
        demandBasis: demandBasis, splitArrivals: splitArrivals,
        projectStockout: projectStockout, calculate: calculate,
        planKey: planKey, planAll: planAll
    };
})(typeof window !== "undefined" ? window : this);
