(function () {
    "use strict";

    // Mirror the catalog write routes for presentation only. The server still
    // checks the role and branch for every request.
    window.GBProductsCatalogAccess = async function (root, isLive) {
        var catalog = root && root.querySelector && root.querySelector(".products-container");
        if (!catalog || typeof window.fetch !== "function") return;
        var notice = catalog.querySelector("[data-catalog-notice]");
        if (!notice) return;
        try {
            var response = await window.fetch("/api/auth/me", {
                credentials: "same-origin", cache: "no-store"
            });
            if (!response.ok) return;
            var account = await response.json();
            if (!isLive() || !Array.isArray(account.roles)) return;
            var canCreate = account.roles.some(function (role) {
                return /^(admin|super_?admin)$/i.test(role);
            });
            catalog.setAttribute("data-catalog-access", canCreate ? "write" : "read");
            if (!canCreate && typeof window.gbT === "function") {
                notice.textContent = window.gbT("products-create-admin-required", notice.textContent);
            }
            notice.hidden = canCreate;
        } catch (_) {
            // A failed identity lookup does not establish a role.
        }
    };
})();
