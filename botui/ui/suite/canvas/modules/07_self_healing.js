(function () {
    "use strict";

    var MAX_FAST_ATTEMPTS = 6;  
    var attempts = 0;
    var slow = false;

    var EXPECTED_CSS = Array.from(document.querySelectorAll('link[href*="/suite/canvas/canvas.p"]'))
        .map(function (l) { return l.href; });

    function canvasRootGone() {
        return !document.getElementById("canvas-app-root");
    }

    function canvasFullyMounted() {
        return !!document.getElementById("main-canvas")
            && !!document.querySelector(".canvas-toolbar")
            && !!document.querySelector(".canvas-main")
            && !!document.querySelector(".properties-panel")
            && !!document.getElementById("export-modal");
    }

    function cssLoaded() {
        var links = Array.from(document.querySelectorAll('link[href*="canvas.p"]'));
        return links.length > 0 && links.every(function (l) { return l.sheet; });
    }

    function reloadMissingPartials() {
        if (canvasFullyMounted()) return;
        Array.from(document.querySelectorAll("#canvas-app-root > [hx-get]")).forEach(function (el) {
            if (window.htmx) htmx.process(el);
        });
    }

    function reloadMissingCss() {
        if (cssLoaded()) return;
        Array.from(document.querySelectorAll('link[href*="canvas.p"]')).forEach(function (link) {
            if (link.sheet) return;
            var fresh = document.createElement("link");
            fresh.rel = "stylesheet";
            fresh.href = link.href;
            if (link.parentNode) link.parentNode.replaceChild(fresh, link);
        });
        EXPECTED_CSS.forEach(function (href) {
            var exists = Array.from(document.querySelectorAll('link[href*="canvas.p"]'))
                .some(function (l) { return l.href === href; });
            if (!exists) {
                var fresh = document.createElement("link");
                fresh.rel = "stylesheet";
                fresh.href = href;
                document.body.appendChild(fresh);
            }
        });
    }

    function heal() {
        if (canvasRootGone()) return;
        if (canvasFullyMounted() && cssLoaded()) {
            setTimeout(heal, 5000);
            return;
        }
        attempts++;
        if (!slow && attempts >= MAX_FAST_ATTEMPTS) slow = true;
        reloadMissingPartials();
        reloadMissingCss();
        setTimeout(heal, slow ? 5000 : 1500);
    }

    setTimeout(heal, 1000);
})();
