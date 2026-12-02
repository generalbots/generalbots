"use strict";
/**
 * 02c_external_links.js - Web links open in the person's own browser.
 *
 * Inside the desktop app a link with target="_blank" or window.open does
 * nothing, so every http(s) link of the page goes through the app's
 * `open_external_url` command (https only). In a plain browser links stay
 * ordinary links. When the app refuses, or is an older build without the
 * command, the old behaviour is tried and a notice offers the address to copy.
 */
(function () {
    var A = window.GBAssistant;
    var WEB = /^https?:\/\//i;

    function tr(pt, en) { return (A.locale || "").startsWith("pt") ? pt : en; }
    function bridge() {
        var b = window.__TAURI_INTERNALS__ || (window.__TAURI__ && window.__TAURI__.core) || null;
        return b && typeof b.invoke === "function" ? b : null;
    }
    function sameSite(url) {
        try { return new URL(url).host === window.location.host; } catch (e) { return false; }
    }

    function notice(url) {
        var old = document.getElementById("gbLinkNotice");
        if (old) { old.remove(); }
        var box = document.createElement("div");
        box.id = "gbLinkNotice";
        box.className = "gb-drv-toast gb-drv-toast-error gb-link-notice";
        box.setAttribute("role", "alert");
        var text = document.createElement("span");
        text.textContent = tr("Não foi possível abrir o link.", "Could not open the link.") + " " +
            tr("Copie o endereço:", "Copy the address:");
        var address = document.createElement("span");
        address.className = "gb-link-notice-url";
        address.textContent = url;
        var close = document.createElement("button");
        close.type = "button";
        close.className = "gb-link-notice-x";
        close.setAttribute("aria-label", tr("Fechar", "Close"));
        close.textContent = "×";
        close.addEventListener("click", function () { box.remove(); });
        box.append(text, address, close);
        document.body.appendChild(box);
        setTimeout(function () { if (!box.contains(document.activeElement)) { box.remove(); } }, 15000);
    }

    /** Opens `url` outside the app. Resolves true when it was handed over. */
    A.openExternal = function (url) {
        url = String(url || "");
        var b = bridge();
        if (!b) {
            window.open(url, "_blank", "noopener,noreferrer");
            return Promise.resolve(true);
        }
        return Promise.resolve().then(function () {
            return b.invoke("open_external_url", { url: url });
        }).then(function () { return true; }, function () {
            try { window.open(url, "_blank", "noopener,noreferrer"); } catch (e) { /* nothing more to try */ }
            notice(url);
            return false;
        });
    };

    /* One handler for every web link of the page, drawn now or later; it
       listens first so a handler that stops the click cannot hide it. */
    document.addEventListener("click", function (e) {
        if (e.button !== 0 || !bridge()) { return; }
        var a = e.target && e.target.closest ? e.target.closest("a[href]") : null;
        var href = a ? a.getAttribute("href") : "";
        if (!WEB.test(href) || sameSite(href) || a.hasAttribute("download")) { return; }
        e.preventDefault();
        A.openExternal(href);
    }, true);
})();
