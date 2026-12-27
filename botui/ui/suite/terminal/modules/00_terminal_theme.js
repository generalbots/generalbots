/* Terminal — xterm palette derived from the identity tokens.
 *
 * xterm wants concrete colours, not var() references, so each slot resolves
 * its --id-* token through the browser's own colour parser. The theme is
 * rebuilt whenever data-theme / data-color-scheme / the inline accent changes,
 * so the terminal follows the active theme like every other app. ANSI hues map
 * onto the identity semantic colours; black/white onto the neutral ink scale. */
(function (window) {
    'use strict';

    var FALLBACK = {
        background: '#fff8f2',
        foreground: '#2c2c2c',
        cursor: '#f28c28',
        cursorAccent: '#fff8f2',
        selectionBackground: 'rgba(242, 140, 40, 0.3)',
        black: '#6b7280',
        red: '#dc2626',
        green: '#22c55e',
        yellow: '#d97706',
        blue: '#2563eb',
        magenta: '#b45309',
        cyan: '#0d9488',
        white: '#4b5563',
        brightBlack: '#9ca3af',
        brightRed: '#ef4444',
        brightGreen: '#16a34a',
        brightYellow: '#d97706',
        brightBlue: '#2563eb',
        brightMagenta: '#f28c28',
        brightCyan: '#0d9488',
        brightWhite: '#2c2c2c'
    };

    var probe = null;
    var canvas = null;

    function probeNode() {
        if (!probe) {
            probe = document.createElement('span');
            probe.setAttribute('aria-hidden', 'true');
            probe.style.display = 'none';
            document.body.appendChild(probe);
        }
        return probe;
    }

    function token(name) {
        var root = document.documentElement;
        return getComputedStyle(root).getPropertyValue(name).trim();
    }

    /* xterm's parser understands rgb()/rgba(), not every CSS Colour 4 form
       (color-mix() can compute to color(srgb …)), so fall back to a 1x1
       canvas to obtain the concrete channels. */
    function channels(cssColor) {
        if (!canvas) {
            canvas = document.createElement('canvas');
            canvas.width = 1;
            canvas.height = 1;
        }
        var ctx = canvas.getContext('2d');
        ctx.clearRect(0, 0, 1, 1);
        // Invalid CSS assignments are ignored by canvas and leave the prior
        // fillStyle in place. Set a transparent sentinel so an invalid token
        // resolves through `color()` to its documented fallback.
        ctx.fillStyle = 'rgba(1, 2, 3, 0)';
        var invalidSentinel = ctx.fillStyle;
        ctx.fillStyle = cssColor;
        if (ctx.fillStyle === invalidSentinel) return '';
        ctx.fillRect(0, 0, 1, 1);
        var data = ctx.getImageData(0, 0, 1, 1).data;
        if (!data[3]) return '';
        return 'rgba(' + data[0] + ', ' + data[1] + ', ' + data[2] + ', ' + (data[3] / 255).toFixed(3) + ')';
    }

    /* Resolve any CSS colour (hex, hsl(), color-mix(), …) to a concrete
       rgb()/rgba() string that xterm's parser accepts. */
    function color(name, fallback) {
        var node = probeNode();
        node.style.color = '';
        node.style.color = token(name) || fallback;
        var out = getComputedStyle(node).color;
        if (!out || out === 'rgba(0, 0, 0, 0)') return fallback;
        if (out.indexOf('rgb') === 0) return out;
        return channels(out) || fallback;
    }

    function accentRgba(alpha) {
        var triplet = token('--id-accent-rgb') || '242, 140, 40';
        return 'rgba(' + triplet + ', ' + alpha + ')';
    }

    function theme() {
        return {
            background: color('--id-paper', FALLBACK.background),
            foreground: color('--id-ink', FALLBACK.foreground),
            cursor: color('--id-accent', FALLBACK.cursor),
            cursorAccent: color('--id-paper', FALLBACK.cursorAccent),
            selectionBackground: accentRgba(0.3),
            black: color('--id-gray-500', FALLBACK.black),
            red: color('--id-danger', FALLBACK.red),
            green: color('--id-success', FALLBACK.green),
            yellow: color('--id-warn', FALLBACK.yellow),
            blue: color('--id-hl-function', FALLBACK.blue),
            magenta: color('--id-hl-keyword', FALLBACK.magenta),
            cyan: color('--id-hl-attr', FALLBACK.cyan),
            white: color('--id-text', FALLBACK.white),
            brightBlack: color('--id-gray-400', FALLBACK.brightBlack),
            brightRed: color('--id-danger-icon', FALLBACK.brightRed),
            brightGreen: color('--id-success-text', FALLBACK.brightGreen),
            brightYellow: color('--id-warn', FALLBACK.brightYellow),
            brightBlue: color('--id-hl-function', FALLBACK.brightBlue),
            brightMagenta: color('--id-accent', FALLBACK.brightMagenta),
            brightCyan: color('--id-hl-attr', FALLBACK.brightCyan),
            brightWhite: color('--id-ink', FALLBACK.brightWhite)
        };
    }

    function fontFamily() {
        return token('--id-font-mono') || 'ui-monospace, Consolas, monospace';
    }

    /* One observer per subscription: theme id, colour scheme and the inline
       accent variables written by identity/accent.js all live on <html>.
       The returned disposer disconnects the observer, cancels the pending
       callback and makes any already queued callback inert. */
    function observe(apply) {
        if (typeof apply !== 'function') return function () {};
        var disposed = false;
        var timer = null;
        var observer = null;
        if (typeof MutationObserver === 'function') {
            observer = new MutationObserver(function () {
                if (disposed || timer !== null) return;
                timer = setTimeout(function () {
                    timer = null;
                    if (disposed) return;
                    apply(theme());
                }, 16);
            });
            observer.observe(document.documentElement, {
                attributes: true,
                attributeFilter: ['data-theme', 'data-color-scheme', 'style']
            });
        }
        return function dispose() {
            if (disposed) return;
            disposed = true;
            if (observer) {
                observer.disconnect();
                observer = null;
            }
            if (timer !== null) {
                clearTimeout(timer);
                timer = null;
            }
        };
    }

    /* Guard against a token slot resolving to a transparent or empty colour
       (which would make the terminal unreadable). Runs in the test rig only. */
    function selfCheck() {
        var t = theme();
        var problems = [];
        Object.keys(t).forEach(function (key) {
            if (!t[key] || t[key] === 'rgba(0, 0, 0, 0)') problems.push(key);
        });
        if (problems.length) throw new Error('terminal theme unresolved: ' + problems.join(', '));
        return true;
    }

    window.GBTerminalTheme = {
        theme: theme,
        fontFamily: fontFamily,
        observe: observe,
        selfCheck: selfCheck
    };

    if (window.GB_TEST_RIG) selfCheck();
})(window);
