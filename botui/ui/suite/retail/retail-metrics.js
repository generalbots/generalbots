/* #3554 — retail metric formatting. A failed or missing reading is never shown
 * as zero: only a successful response may produce a real 0. The helpers are
 * pure so the offline regression test can drive them without a browser.
 * #4091 — one stock classifier drives the KPI, the alert list and the
 * drill-down so an unmeasurable row can never be counted as healthy. */
(function (global) {
    "use strict";

    var DASH = "—";

    function finite(value) {
        if (value === null || value === undefined || value === "") return null;
        var number = Number(value);
        return Number.isFinite(number) ? number : null;
    }

    function money(value, currency) {
        var number = finite(value);
        if (number === null) return DASH;
        if (global.GBMoney && typeof global.GBMoney.format === "function") {
            return global.GBMoney.format({ amount: number, currency: currency || "USD" });
        }
        return "$" + number.toFixed(2);
    }

    function count(value, loaded) {
        if (!loaded) return DASH;
        var number = finite(value);
        return number === null ? DASH : String(Math.round(number));
    }

    function revenue(products, loaded) {
        if (!loaded) return null;
        var rows = Array.isArray(products) ? products : [];
        if (!rows.length) return 0;
        var values = rows.map(function (row) { return finite(row && row.revenue); });
        if (values.some(function (value) { return value === null; })) return null;
        return values.reduce(function (total, value) { return total + value; }, 0);
    }

    function orders(products, loaded) {
        if (!loaded) return null;
        var rows = Array.isArray(products) ? products : [];
        if (!rows.length) return 0;
        var values = rows.map(function (row) {
            return finite(row && (row.orders != null ? row.orders
                : row.units_sold != null ? row.units_sold : row.sales_count));
        });
        if (values.some(function (value) { return value === null; })) return null;
        return values.reduce(function (total, value) { return total + value; }, 0);
    }

    function isUnlimited(row) {
        if (!row) return false;
        var availability = String(row.availability || "").toLowerCase();
        if (availability === "unlimited") return true;
        var available = finite(row.available);
        var onHand = finite(row.on_hand);
        return (available !== null && available < 0) || (onHand !== null && onHand < 0);
    }

    /* #4091 — the only stock classifier. A row is low or ok only when both
     * readings are finite; anything null, absent, blank or invalid is
     * "unknown" and must never be counted as a passing check. #4419 —
     * unlimited supply is not low or missing, and an unavailable supply
     * source stays unknown rather than becoming a false shortage. */
    function classify(row) {
        var availability = String(row && row.availability || "").toLowerCase();
        if (availability === "unavailable") return "unknown";
        if (isUnlimited(row)) return "ok";
        var available = finite(row && row.available);
        var minimum = finite(row && row.min);
        if (available === null || minimum === null) return "unknown";
        return available <= minimum ? "low" : "ok";
    }

    /* Aggregate for the low-stock KPI and the alert region. `state` is one of
     * unloaded, empty, unmeasurable, mixed, partial, low or healthy:
     * - unloaded      no successful stock response yet
     * - empty         a successful response with no rows
     * - unmeasurable  rows exist but none carries both readings
     * - mixed         at least one low row plus unverified rows
     * - partial       no low row, but some rows still need verification
     * - low           every row assessed and at least one is low
     * - healthy       every row assessed, none low (a real success) */
    function stockAssessment(stock, loaded) {
        var rows = Array.isArray(stock) ? stock : [];
        var assessment = {
            state: "unloaded", loaded: loaded === true, total: rows.length,
            low: 0, unknown: 0, ok: 0
        };
        if (!assessment.loaded) return assessment;
        if (rows.length === 0) {
            assessment.state = "empty";
            return assessment;
        }
        rows.forEach(function (row) {
            var kind = classify(row);
            if (kind === "unknown") assessment.unknown += 1;
            else if (kind === "low") assessment.low += 1;
            else assessment.ok += 1;
        });
        if (assessment.unknown === assessment.total) assessment.state = "unmeasurable";
        else if (assessment.low > 0 && assessment.unknown > 0) assessment.state = "mixed";
        else if (assessment.low > 0) assessment.state = "low";
        else if (assessment.unknown > 0) assessment.state = "partial";
        else assessment.state = "healthy";
        return assessment;
    }

    /* KPI value: a numeric low count only when it is honest to state one. An
     * unloaded list or a set where nothing (or nothing low) could be assessed
     * stays unavailable instead of reporting a green zero. */
    function lowStockValue(assessment) {
        if (!assessment || assessment.state === "unloaded") return null;
        if (assessment.unknown > 0 && assessment.low === 0) return null;
        return assessment.low;
    }

    function activePromos(promos, loaded, branch) {
        if (!loaded) return null;
        return (Array.isArray(promos) ? promos : []).filter(function (promo) {
            if (!promo || promo.status !== "active") return false;
            var scope = promo.store_id || promo.branch_id;
            return !scope || !branch || branch === "all" ||
                String(scope) === String(branch);
        }).length;
    }

    function statValues(state) {
        var source = state || {};
        var products = Array.isArray(source.topProducts) ? source.topProducts : [];
        var revenueValue = revenue(products, source.topProductsLoaded === true);
        var orderValue = source.ordersLoaded === true
            ? finite(source.ordersCount)
            : orders(products, source.topProductsLoaded === true);
        var stock = stockAssessment(source.stock, source.stockLoaded === true);
        var lowValue = lowStockValue(stock);
        var promoValue = activePromos(source.promos, source.promosLoaded === true, source.currentBranch);
        return {
            "stat-revenue": revenueValue === null ? DASH : money(revenueValue),
            "stat-orders": orderValue === null ? DASH : count(orderValue, true),
            "stat-low-stock": lowValue === null ? DASH : count(lowValue, true),
            "stat-promos": promoValue === null ? DASH : count(promoValue, true)
        };
    }

    global.GBRetailMetrics = {
        DASH: DASH,
        finite: finite,
        money: money,
        count: count,
        revenue: revenue,
        orders: orders,
        isUnlimited: isUnlimited,
        classify: classify,
        stockAssessment: stockAssessment,
        lowStockValue: lowStockValue,
        activePromos: activePromos,
        statValues: statValues
    };
})(typeof window !== "undefined" ? window : globalThis);
