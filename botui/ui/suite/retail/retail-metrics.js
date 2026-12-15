/* #3554 — retail metric formatting. A failed or missing reading is never shown
 * as zero: only a successful response may produce a real 0. The helpers are
 * pure so the offline regression test can drive them without a browser. */
(function (global) {
    "use strict";

    var DASH = "—";

    function finite(value) {
        if (typeof value !== "number" && (typeof value !== "string" || !value.trim())) return null;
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

    function stockReading(row) {
        var available = finite(row && row.available);
        var minimum = finite(row && row.min);
        var status = "unknown";
        if (available !== null && minimum !== null) {
            status = available <= minimum ? "low" : "ok";
        }
        return { row: row || {}, available: available, minimum: minimum, status: status };
    }

    function stockSummary(stock, loaded) {
        var readings = loaded && Array.isArray(stock) ? stock.map(stockReading) : [];
        var low = 0;
        var unverified = 0;
        readings.forEach(function (reading, index) {
            reading.index = index;
            if (reading.status === "low") low += 1;
            if (reading.status === "unknown") unverified += 1;
        });
        return {
            readings: readings,
            low: !loaded || (unverified > 0 && unverified === readings.length) ? null : low,
            unverified: unverified,
        };
    }

    function lowStock(stock, loaded) {
        return stockSummary(stock, loaded).low;
    }

    function activePromos(promos, loaded, branch) {
        if (!loaded) return null;
        return (Array.isArray(promos) ? promos : []).filter(function (promo) {
            if (!promo || promo.status !== "active") return false;
            return !promo.branch_id || !branch || branch === "all" ||
                String(promo.branch_id) === String(branch);
        }).length;
    }

    function statValues(state, inventory) {
        var source = state || {};
        var products = Array.isArray(source.topProducts) ? source.topProducts : [];
        var revenueValue = revenue(products, source.topProductsLoaded === true);
        var orderValue = orders(products, source.topProductsLoaded === true);
        var lowValue = inventory ? inventory.low : lowStock(source.stock, source.stockLoaded === true);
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
        lowStock: lowStock,
        stockSummary: stockSummary,
        activePromos: activePromos,
        statValues: statValues
    };
})(typeof window !== "undefined" ? window : globalThis);
