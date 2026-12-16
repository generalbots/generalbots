"use strict";

/* #4146 — the People contact form reuses the shared people/address helper:
 * a bare local part typed for a colleague completes to the organization
 * domain on Enter or blur, while a full external address is left untouched.
 * Loaded after `js/people-address.js`; the advanced-search email filter is
 * deliberately not attached (it is a query, not an address being composed). */

(function () {
    function bind() {
        var helper = window.GBPeopleAddress;
        var form = document.getElementById("contact-form");
        if (!helper || typeof helper.attach !== "function" || !form) return;
        if (typeof form.querySelector !== "function") return;
        var email = form.querySelector('input[name="email"]');
        if (email) helper.attach(email);
    }

    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", bind);
    } else {
        bind();
    }
    document.addEventListener("htmx:afterSwap", bind);
})();
