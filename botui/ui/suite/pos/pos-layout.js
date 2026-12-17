"use strict";
/* #4444 — keyboard- and container-aware POS layout.
 *
 * The split follows the app container's own usable width and height instead of
 * only the desktop viewport, so a narrow desktop window and a phone keyboard
 * behave the same way. Resizing only updates CSS variables/classes and reveals
 * the focused field; it never re-renders the cart or reloads the catalog, so
 * the active cart, search query, payment method and pending order survive a
 * rotation with no extra request. */
(function () {
    var app = window.PosApp;
    var container = document.querySelector('.pos-container[data-gb-app="pos"]') ||
        document.querySelector('[data-gb-app="pos"]');
    if (!container) return;

    var COMPACT_WIDTH = 720;
    var SHORT_HEIGHT = 560;
    var KEYBOARD_INSET = 120;
    var frame = 0;
    var revealTimer = 0;
    var lastHeight = '';
    var lastLayout = '';
    var lastShort = '';
    var lastKeyboard = null;

    function nextFrame(callback) {
        if (typeof window.requestAnimationFrame === 'function') {
            return window.requestAnimationFrame(callback);
        }
        return window.setTimeout(callback, 16);
    }

    function viewportBounds() {
        var vv = window.visualViewport;
        var top = vv && typeof vv.offsetTop === 'number' ? vv.offsetTop : 0;
        var height = vv && typeof vv.height === 'number' && vv.height > 0 ? vv.height : window.innerHeight;
        return { top: top, bottom: top + height, inner: window.innerHeight || height, height: height };
    }

    function applyLayout() {
        var bounds = viewportBounds();
        var rect = typeof container.getBoundingClientRect === 'function'
            ? container.getBoundingClientRect()
            : null;
        var containerTop = rect ? rect.top : bounds.top;
        var available = Math.max(160, Math.floor(bounds.bottom - Math.max(containerTop, bounds.top)));
        var heightText = available + 'px';
        if (heightText !== lastHeight) {
            lastHeight = heightText;
            container.style.setProperty('--pos-visible-height', heightText);
        }

        var width = rect && rect.width > 0
            ? rect.width
            : (container.clientWidth || window.innerWidth || 0);
        var layout = width > 0 && width <= COMPACT_WIDTH ? 'stack' : 'side';
        if (layout !== lastLayout) {
            lastLayout = layout;
            container.setAttribute('data-pos-layout', layout);
        }
        var short = available <= SHORT_HEIGHT ? 'short' : 'tall';
        if (short !== lastShort) {
            lastShort = short;
            container.setAttribute('data-pos-height', short);
        }

        var inset = Math.max(0, bounds.inner - bounds.bottom);
        var root = document.documentElement;
        var keyboard = inset > KEYBOARD_INSET ||
            Boolean(root && root.classList && root.classList.contains('gb-keyboard-open'));
        if (keyboard !== lastKeyboard) {
            lastKeyboard = keyboard;
            container.classList.toggle('pos-keyboard-open', keyboard);
        }
    }

    function scheduleLayout() {
        if (frame) return;
        frame = nextFrame(function () {
            frame = 0;
            applyLayout();
        });
    }

    function scrollIntoViewport(scroller, target) {
        if (!scroller || !target) return;
        if (scroller.scrollHeight <= scroller.clientHeight + 1) return;
        var rect = target.getBoundingClientRect();
        var box = scroller.getBoundingClientRect();
        var margin = 12;
        if (rect.top < box.top + margin) {
            scroller.scrollTop -= box.top + margin - rect.top;
        } else if (rect.bottom > box.bottom - margin) {
            scroller.scrollTop += rect.bottom - (box.bottom - margin);
        }
    }

    function revealElement(target) {
        if (!target || !container.contains(target) || typeof target.getBoundingClientRect !== 'function') return;
        var scrollers = [];
        var node = target.parentNode;
        while (node && node.nodeType === 1) {
            if (typeof window.getComputedStyle === 'function') {
                var style = window.getComputedStyle(node);
                if (style && (style.overflowY === 'auto' || style.overflowY === 'scroll')) {
                    scrollers.push(node);
                }
            }
            if (node === container) break;
            node = node.parentNode;
        }
        scrollers.forEach(function (scroller) {
            scrollIntoViewport(scroller, target);
        });
    }

    function revealActiveField() {
        var active = document.activeElement;
        if (!active || !container.contains(active)) return;
        revealElement(active);
        var line = typeof active.closest === 'function' ? active.closest('.pos-cart-item') : null;
        if (!line || typeof line.querySelector !== 'function') return;
        var error = line.querySelector('.pos-qty-error');
        if (error && !error.hidden) revealElement(error);
    }

    function scheduleReveal(delay) {
        if (revealTimer) return;
        revealTimer = window.setTimeout(function () {
            revealTimer = 0;
            nextFrame(revealActiveField);
        }, typeof delay === 'number' ? delay : 30);
    }

    function revealQtyLine(id) {
        var error = document.getElementById('pos-qty-error-' + id);
        if (error && !error.hidden) {
            revealElement(error);
            return;
        }
        revealElement(document.getElementById('pos-qty-' + id));
    }

    if (app) {
        app.syncPosLayout = scheduleLayout;
        app.revealActiveField = revealActiveField;
        app.revealQtyLine = revealQtyLine;
    }

    if (typeof window.ResizeObserver === 'function') {
        var observer = new window.ResizeObserver(scheduleLayout);
        observer.observe(container);
        if (container.parentElement) observer.observe(container.parentElement);
    }
    window.addEventListener('resize', function () {
        scheduleLayout();
        scheduleReveal(80);
    });
    window.addEventListener('orientationchange', function () {
        window.setTimeout(function () {
            scheduleLayout();
            scheduleReveal(140);
        }, 80);
    });
    if (window.visualViewport && typeof window.visualViewport.addEventListener === 'function') {
        window.visualViewport.addEventListener('resize', function () {
            scheduleLayout();
            scheduleReveal(60);
        });
        window.visualViewport.addEventListener('scroll', function () {
            scheduleLayout();
            scheduleReveal(60);
        });
    }
    container.addEventListener('focusin', function () {
        scheduleLayout();
        scheduleReveal(60);
    });
    container.addEventListener('input', function () {
        scheduleReveal(30);
    });

    applyLayout();
})();
