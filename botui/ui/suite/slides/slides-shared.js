"use strict";
(function (window) {
    var ENDPOINT = "/api/slides/shared/";
    var SESSION_KEY = "gb-slides-analytics-session";
    var currentLink = "";
    var measurementEnabled = false;
    var currentSlides = [];

    function byId(id) { return document.getElementById(id); }

    function randomOpaque() {
        try {
            if (window.crypto && typeof window.crypto.getRandomValues === "function") {
                var bytes = new Uint8Array(16);
                window.crypto.getRandomValues(bytes);
                var out = "";
                for (var i = 0; i < bytes.length; i += 1) {
                    out += (bytes[i] < 16 ? "0" : "") + bytes[i].toString(16);
                }
                return "s-" + out;
            }
        } catch (error) { /* fall through */ }
        return "s-" + Date.now().toString(36) + "-" +
            Math.floor(Math.random() * 0xffffffff).toString(36);
    }

    function sessionId() {
        try {
            var existing = window.sessionStorage && window.sessionStorage.getItem(SESSION_KEY);
            if (existing && /^[A-Za-z0-9_.:-]{1,128}$/.test(existing)) return existing;
            var created = randomOpaque();
            if (window.sessionStorage) window.sessionStorage.setItem(SESSION_KEY, created);
            return created;
        } catch (error) {
            return randomOpaque();
        }
    }

    function enterSlide(slideIndex, slideId) {
        if (!measurementEnabled || !currentLink) return Promise.resolve(null);
        var index = Number(slideIndex);
        if (!isFinite(index) || index < 0 || index >= currentSlides.length) {
            return Promise.resolve(null);
        }
        var session = sessionId();
        var id = slideId || "";
        var eventId = "se-" + session + "-" + index;
        return fetch(ENDPOINT + encodeURIComponent(currentLink) + "/events", {
            method: "POST",
            headers: {
                Accept: "application/json",
                "Content-Type": "application/json",
                "X-Slides-Session": session
            },
            credentials: "same-origin",
            cache: "no-store",
            body: JSON.stringify({
                type: "slide-enter",
                session_id: session,
                event_id: eventId,
                slide_index: index,
                slide_id: id
            })
        }).catch(function () { return null; });
    }

    window.GBSlidesSharedAnalytics = {
        sessionId: sessionId,
        enterSlide: enterSlide,
        measurementEnabled: function () { return measurementEnabled; }
    };

    function text(id, value) {
        var el = byId(id);
        if (el) el.textContent = value;
    }

    function showError(message) {
        var state = byId("sharedState");
        var deck = byId("sharedDeck");
        var badge = byId("sharedBadge");
        // #3571 — clearing the deck is part of revocation: a failed
        // revalidation must not leave the previously rendered copy visible.
        if (deck) { deck.innerHTML = ""; deck.hidden = true; }
        if (badge) { badge.hidden = true; badge.textContent = ""; badge.style.display = "none"; }
        if (state) {
            state.hidden = false;
            state.classList.add("slides-shared-state-error");
            state.textContent = message;
        }
    }

    function showGone() {
        showError(tr("docs-share-unavailable", "This shared link is no longer available."));
    }

    function showUnavailable() {
        showError(tr("docs-share-open-failed", "The shared presentation could not be opened. Try again later."));
    }

    function tr(key, fallback) {
        return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
    }

    function token() {
        var match = /[?&]link=([^&#]+)/.exec(window.location.search || "");
        return match ? decodeURIComponent(match[1]) : "";
    }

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
        section.setAttribute("data-slide-index", String(index));
        if (slide && slide.id) section.setAttribute("data-slide-id", String(slide.id));
        section.addEventListener("click", function () {
            enterSlide(index, slide && slide.id ? slide.id : "");
        });
        return section;
    }

    function render(deck) {
        var host = byId("sharedDeck");
        if (!host) return;
        currentSlides = Array.isArray(deck.slides) ? deck.slides : [];
        measurementEnabled = !!(deck.measurement && deck.measurement.enabled);
        host.setAttribute("data-measurement",
            measurementEnabled ? "enabled" : "disabled");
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
        currentLink = link;
        fetch(ENDPOINT + encodeURIComponent(link), {
            headers: {
                Accept: "application/json",
                "X-Slides-Session": sessionId(),
            },
            credentials: "same-origin",
            cache: "no-store",
        })
            .then(function (response) {
                if (response.status === 404 || response.status === 410 || response.status === 403) {
                    throw new Error("gone");
                }
                if (!response.ok) throw new Error(String(response.status));
                return response.json();
            })
            .then(function (deck) {
                render(deck);
                if (window.GBSharedLink) {
                    // #3571 — revalidate on return; a revoked link clears the
                    // deck instead of keeping the cached presentation visible.
                    window.GBSharedLink.watch({
                        endpoint: ENDPOINT,
                        token: link,
                        fetch: function (target, options) {
                            var opts = Object.assign({}, options || {});
                            opts.headers = Object.assign({}, opts.headers || {}, {
                                "X-Slides-Session": sessionId(),
                            });
                            opts.credentials = "same-origin";
                            return window.fetch(target, opts);
                        },
                        onDocument: render,
                        onRevoked: showGone,
                        onError: showUnavailable,
                    });
                }
            })
            .catch(function (error) {
                if (error && error.message === "gone") { showGone(); return; }
                showUnavailable();
            });
    }

    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", start);
    } else {
        start();
    }
})(window);
