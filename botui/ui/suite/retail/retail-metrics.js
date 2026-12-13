/* #3554 — retail metric formatting. A failed or missing reading is never shown
 * as zero: only a successful response may produce a real 0. The helpers are
 * pure so the offline regression test can drive them without a browser. */
(function (global) {
    "use strict";

    var DASH = "—";

    function finite(value) {
        if (value === null || value === undefined || value === "") return null;
        var number = Number(value);
        return Number.isFinite(number) ? number : null;
    }

    function money(value) {
        var number = finite(value);
        return number === null ? DASH : "$" + number.toFixed(2);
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
        var total = 0;
        var known = false;
        rows.forEach(function (row) {
            var value = finite(row && row.revenue);
            if (value === null) return;
            known = true;
            total += value;
        });
        return known ? total : null;
    }

    function orders(products, loaded) {
        if (!loaded) return null;
        var rows = Array.isArray(products) ? products : [];
        if (!rows.length) return 0;
        var total = 0;
        var known = false;
        rows.forEach(function (row) {
            var value = finite(row && (row.orders != null ? row.orders
                : row.units_sold != null ? row.units_sold : row.sales_count));
            if (value === null) return;
            known = true;
            total += value;
        });
        return known ? total : null;
    }

    function lowStock(stock, loaded) {
        if (!loaded) return null;
        return (Array.isArray(stock) ? stock : []).filter(function (row) {
            var available = finite(row && row.available);
            var minimum = finite(row && row.min);
            return available !== null && minimum !== null && available <= minimum;
        }).length;
    }

    function activePromos(promos, loaded, branch) {
        if (!loaded) return null;
        return (Array.isArray(promos) ? promos : []).filter(function (promo) {
            if (!promo || promo.status !== "active") return false;
            return !promo.branch_id || !branch || branch === "all" ||
                String(promo.branch_id) === String(branch);
        }).length;
    }

    function statValues(state) {
        var source = state || {};
        var products = Array.isArray(source.topProducts) ? source.topProducts : [];
        var revenueValue = revenue(products, source.topProductsLoaded === true);
        var orderValue = orders(products, source.topProductsLoaded === true);
        var lowValue = lowStock(source.stock, source.stockLoaded === true);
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
        activePromos: activePromos,
        statValues: statValues
    };
})(typeof window !== "undefined" ? window : globalThis);
