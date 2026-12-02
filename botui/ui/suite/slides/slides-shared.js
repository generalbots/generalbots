"use strict";
/* #3059 — read-only viewer for a Slides share link.
 *
 * `/suite/slides/shared.html?link=<token>` is what the Share dialog copies for
 * a deck. The page is standalone: a reader on a share link has no session, so
 * it must not boot the desktop shell or the editor. The server resolves the
 * deck from the token alone (`GET /api/slides/shared/:token`).
 */
(function (window) {
    var ENDPOINT = "/api/slides/shared/";

    function byId(id) { return document.getElementById(id); }

    function text(id, value) {
        var el = byId(id);
        if (el) el.textContent = value;
    }

    function showError(message) {
        var state = byId("sharedState");
        var deck = byId("sharedDeck");
        var badge = byId("sharedBadge");
        if (deck) deck.hidden = true;
        if (badge) { badge.hidden = true; badge.textContent = ""; badge.style.display = "none"; }
        if (state) {
            state.hidden = false;
            state.classList.add("slides-shared-state-error");
            state.textContent = message;
        }
    }

    function tr(key, fallback) {
        return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
    }

    function token() {
        var match = /[?&]link=([^&#]+)/.exec(window.location.search || "");
        return match ? decodeURIComponent(match[1]) : "";
    }

    /* Text elements in reading order: top-to-bottom, then left-to-right. */
    function textsOf(slide) {
        var elements = (slide && slide.elements) || [];
        return elements
            .filter(function (el) {
                return el && el.content && typeof el.content.text === "string" && el.content.text.trim();
            })
            .sort(function (a, b) { return (a.y - b.y) || (a.x - b.x); });
    }

    function renderSlide(slide, index) {
        var section = document.createElement("section");
        section.className = "slides-shared-slide";
        var number = document.createElement("span");
        number.className = "slides-shared-number";
        number.textContent = String(index + 1);
        section.appendChild(number);
        var body = document.createElement("div");
        body.className = "slides-shared-content";
        textsOf(slide).forEach(function (el) {
            var line = document.createElement("p");
            line.className = "slides-shared-line slides-shared-" +
                String(el.element_type || "text").toLowerCase();
            line.textContent = el.content.text;
            body.appendChild(line);
        });
        if (!body.firstChild) {
            var empty = document.createElement("p");
            empty.className = "slides-shared-line slides-shared-empty";
            empty.textContent = "—";
            body.appendChild(empty);
        }
        section.appendChild(body);
        return section;
    }

    function render(deck) {
        var host = byId("sharedDeck");
        if (!host) return;
        text("sharedTitle", deck.name || "Shared presentation");
        document.title = deck.name || "Shared presentation";
        host.innerHTML = "";
        (deck.slides || []).forEach(function (slide, index) {
            host.appendChild(renderSlide(slide, index));
        });
        host.hidden = false;
        var state = byId("sharedState");
        if (state) state.hidden = true;
        var badge = byId("sharedBadge");
        if (badge) { badge.hidden = false; badge.style.display = ""; }
    }

    function start() {
        var link = token();
        if (!link) { showError(tr("docs-share-missing-token", "This link is missing its share token.")); return; }
        fetch(ENDPOINT + encodeURIComponent(link), { headers: { Accept: "application/json" } })
            .then(function (response) {
                if (!response.ok) throw new Error(String(response.status));
                return response.json();
            })
            .then(render)
            .catch(function () {
                showError(tr("docs-share-unavailable", "This shared link is no longer available."));
            });
    }

    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", start);
    } else {
        start();
    }
})(window);
