"use strict";

/* #4146 — one shared people/email address helper. A partial display name,
 * username or local part expands to a full address using the organization
 * domain; nothing is hardcoded. The domain comes from injected page config,
 * the product manifest, a `data-org-domain` attribute or the mailbox account
 * directory, so Mail, People and any future people picker behave the same. */

(function () {
    var CONFIG_KEYS = [
        "org_domain", "orgDomain", "organization_domain",
        "organizationDomain", "mail_domain", "mailDomain", "support_email",
    ];
    var LOCAL_PART = /^[a-z0-9!#$%&'*+/=?^_`{|}~-]+(?:\.[a-z0-9!#$%&'*+/=?^_`{|}~-]+)*$/i;

    function text(value) {
        return String(value == null ? "" : value).trim();
    }

    function cleanDomain(value) {
        var domain = text(value).replace(/^@+/, "").replace(/[.,;:]+$/, "").toLowerCase();
        if (!domain || domain.length > 253 || /[\s@]/.test(domain)) return "";
        if (!/^[a-z0-9](?:[a-z0-9-]*[a-z0-9])?(?:\.[a-z0-9](?:[a-z0-9-]*[a-z0-9])?)*$/.test(domain)) {
            return "";
        }
        return domain;
    }

    function emailDomain(address) {
        var value = text(address);
        var at = value.lastIndexOf("@");
        return at > 0 ? cleanDomain(value.slice(at + 1)) : "";
    }

    function attribute(node, name) {
        return node && typeof node.getAttribute === "function" ? text(node.getAttribute(name)) : "";
    }

    function configuredDomain(input) {
        var direct = attribute(input, "data-org-domain");
        if (direct) return cleanDomain(direct);
        if (window.GB_ORG_DOMAIN) return cleanDomain(window.GB_ORG_DOMAIN);
        var product = window.productConfig || {};
        for (var i = 0; i < CONFIG_KEYS.length; i += 1) {
            var raw = product[CONFIG_KEYS[i]];
            var fromConfig = cleanDomain(raw) || emailDomain(raw);
            if (fromConfig) return fromConfig;
        }
        var doc = typeof document !== "undefined" ? document : null;
        var meta = doc && typeof doc.querySelector === "function"
            ? doc.querySelector('meta[name="gb-org-domain"]')
            : null;
        var fromMeta = cleanDomain(attribute(meta, "content"));
        if (fromMeta) return fromMeta;
        var fromRoot = cleanDomain(doc && doc.documentElement
            ? attribute(doc.documentElement, "data-org-domain") : "");
        if (fromRoot) return fromRoot;
        return cleanDomain(doc && doc.body ? attribute(doc.body, "data-org-domain") : "");
    }

    // The mailbox directory is the org/config source available to every
    // composer: the selected account already belongs to the organization.
    function accountDomain() {
        var accounts = window.MailAccounts || [];
        var selected = typeof window.getSelectedMailAccountId === "function"
            ? String(window.getSelectedMailAccountId() || "")
            : "";
        var chosen = null;
        var fallback = null;
        for (var i = 0; i < accounts.length; i += 1) {
            var account = accounts[i] || {};
            if (selected && String(account.id || "") === selected) chosen = account;
            if (!fallback || account.is_primary) fallback = account;
        }
        return emailDomain((chosen || fallback || {}).email);
    }

    function sessionDomain() {
        var session = window.__GB_SESSION__ || {};
        var user = session.user || {};
        return emailDomain(user.email || session.email);
    }

    function domain(input) {
        return configuredDomain(input) || accountDomain() || sessionDomain();
    }

    function localPart(value) {
        var token = text(value);
        if (!token || /[<>\s,;]/.test(token)) return "";
        var at = token.lastIndexOf("@");
        if (at >= 0) {
            if (token.slice(at + 1)) return "";
            token = token.slice(0, at);
        }
        return LOCAL_PART.test(token) ? token : "";
    }

    function looksLikeLocalPart(value) {
        return !!localPart(value);
    }

    function expand(raw, input) {
        var token = text(raw);
        if (!token) return token;
        var open = token.indexOf("<");
        var close = token.lastIndexOf(">");
        if (open >= 0 && close > open) {
            var inner = token.slice(open + 1, close).trim();
            var full = expand(inner, input);
            if (full === inner) return token;
            return token.slice(0, open + 1) + full + token.slice(close);
        }
        var part = localPart(token);
        if (!part) return token;
        var host = domain(input);
        return host ? part + "@" + host : token;
    }

    function notify(input) {
        if (!input || typeof input.dispatchEvent !== "function") return;
        try {
            input.dispatchEvent(new CustomEvent("gb-address-expanded", {
                bubbles: true,
                detail: { value: input.value },
            }));
        } catch (error) {
            console.debug("[gb-people] address event unavailable", error);
        }
    }

    function complete(input) {
        if (!input) return "";
        var before = String(input.value == null ? "" : input.value);
        var after = expand(before, input);
        if (after === before) return before;
        input.value = after;
        notify(input);
        return after;
    }

    function attach(input) {
        if (!input) return;
        var bound = typeof input.getAttribute === "function"
            ? input.getAttribute("data-people-address-bound")
            : "";
        if (bound === "1") return;
        // A native input's `dataset` property is read-only; never assign it.
        if (typeof input.setAttribute === "function") {
            input.setAttribute("data-people-address-bound", "1");
        } else if (input.dataset) {
            input.dataset.peopleAddressBound = "1";
        }
        input.addEventListener("keydown", function (event) {
            if (event.key !== "Enter" || event.isComposing) return;
            var before = String(input.value == null ? "" : input.value);
            complete(input);
            // Completing the address must not submit the surrounding contact
            // form and close the dialog before the user can review the value.
            if (typeof event.preventDefault === "function" &&
                String(input.value == null ? "" : input.value) !== before) {
                event.preventDefault();
            }
        });
        input.addEventListener("blur", function () {
            complete(input);
        });
    }

    // Enter on an exact or unambiguous match commits it instead of the raw
    // partial text. Ambiguous prefixes stay a list the user must choose.
    function strongMatch(query, items) {
        var needle = text(query).toLowerCase();
        if (!needle || !items || !items.length) return -1;
        var exactEmail = -1;
        var exactName = -1;
        var local = needle.indexOf("@") >= 0 ? needle.slice(0, needle.lastIndexOf("@")) : needle;
        var byLocal = [];
        var byPrefix = [];
        for (var i = 0; i < items.length; i += 1) {
            var item = items[i] || {};
            var email = text(item.email).toLowerCase();
            var name = text(item.name).toLowerCase();
            if (email === needle) exactEmail = i;
            if (name === needle) exactName = i;
            var emailLocal = email.indexOf("@") >= 0 ? email.slice(0, email.indexOf("@")) : email;
            if (local && emailLocal === local) byLocal.push(i);
            if (email.indexOf(needle) === 0 || name.indexOf(needle) === 0) byPrefix.push(i);
        }
        if (exactEmail >= 0) return exactEmail;
        if (exactName >= 0) return exactName;
        if (byLocal.length === 1) return byLocal[0];
        if (items.length === 1) return 0;
        if (byPrefix.length === 1) return byPrefix[0];
        return -1;
    }

    window.GBPeopleAddress = {
        domain: domain,
        expand: expand,
        complete: complete,
        attach: attach,
        strongMatch: strongMatch,
        looksLikeLocalPart: looksLikeLocalPart,
        emailDomain: emailDomain,
        cleanDomain: cleanDomain,
        setOrgDomain: function (value) {
            window.GB_ORG_DOMAIN = cleanDomain(value);
        },
    };
})();
