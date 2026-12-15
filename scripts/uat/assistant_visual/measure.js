async (spec) => {
    await document.fonts.ready;
    await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    const root = document.documentElement;
    const errors = [];
    const rect = el => el.getBoundingClientRect();
    const round = number => Math.round(number * 64) / 64;
    const hit = (el, x, y) => el.contains(document.elementFromPoint(x, y));
    const single = (parent, selector) => {
        const matches = [...parent.querySelectorAll(selector)].filter(el => {
            const box = rect(el);
            return box.width && box.height && getComputedStyle(el).visibility === "visible";
        });
        if (matches.length !== 1) throw new Error(selector + " visible count: " + matches.length);
        return matches[0];
    };
    if (document.readyState !== "complete" || !window.__assistantVisual ||
        Date.now() !== spec.epoch || devicePixelRatio !== spec.scale ||
        innerWidth !== spec.width || innerHeight !== spec.height ||
        Intl.DateTimeFormat().resolvedOptions().locale !== spec.locale ||
        !matchMedia("(prefers-reduced-motion: reduce)").matches ||
        !matchMedia("(prefers-color-scheme: " + spec.osScheme + ")").matches) {
        throw new Error("Fixture environment is not ready or does not match the capture");
    }
    const styles = [...document.querySelectorAll('link[rel="stylesheet"]')];
    if (styles.some(link => !link.disabled && (!link.media || matchMedia(link.media).matches) && !link.sheet)) {
        throw new Error("A stylesheet has not loaded");
    }
    const appearance = window.GBThemeState?.state();
    const scheme = root.getAttribute("data-color-scheme");
    const nativeScheme = getComputedStyle(root).colorScheme;
    if (scheme !== spec.resolved || appearance?.scheme !== spec.scheme ||
        nativeScheme !== spec.resolved) {
        errors.push("scheme mismatch: " + JSON.stringify([scheme, appearance?.scheme, nativeScheme]));
    }
    const zoom = Math.round(100 * Number(getComputedStyle(root).zoom || 1));
    if (zoom !== 100) errors.push("app zoom: " + zoom);
    if ((window.__visualDefect || null) !== spec.negative) throw new Error("Unexpected control mutation");
    let scope, origin, windowBounds;
    if (spec.app === "assistant") {
        if (location.pathname !== spec.path || document.title !== "Assistant" ||
            !document.querySelector("#gb-sidebar") || !document.querySelector("#gb-main") ||
            !window.GBAssistant?._authReady || !document.querySelector("#gbGreeting")?.textContent) throw new Error("Standalone Assistant is not ready");
        scope = document;
        origin = rect(single(document, ".gb-app"));
    } else {
        if (location.pathname !== spec.path) throw new Error("Desktop shell is not ready");
        const work = single(document, "#desktop-content");
        const windowEl = single(work,
            ':is(.window-element-glass, .window-element)[data-window-app="' + spec.host + '"]');
        scope = single(windowEl, ".window-body-glass, .window-body");
        const ready = single(scope, spec.ready);
        if (["pending", "loading", "failed", "timed-out"].includes(scope.dataset.gbWindowStyle)) {
            throw new Error("Window styles have not settled successfully");
        }
        origin = rect(scope);
        if (spec.app !== spec.host) scope = ready;
        const windowBox = rect(windowEl);
        const workBox = rect(work);
        windowBounds = {
            x: round(windowBox.left - workBox.left), y: round(windowBox.top - workBox.top),
            width: round(windowBox.width), height: round(windowBox.height),
        };
        if (spec.state === "floating" && (origin.width < 540 || origin.width > 560)) {
            errors.push("floating content width: " + origin.width);
        }
        if (spec.state === "cascade") {
            const workspace = workBox, box = windowBox;
            const close = single(windowEl, ".window-dot-close, .window-header .btn-close");
            const button = rect(close);
            if (!hit(close, button.x + button.width / 2, button.y + button.height / 2)) {
                errors.push("cascade close control unreachable");
            }
            if (box.left < workspace.left - 1 || box.top < workspace.top - 1 ||
                box.right > workspace.right + 1 || box.bottom > workspace.bottom + 1) {
                errors.push("window outside workspace: " +
                    JSON.stringify([box.left, box.top, box.right, box.bottom]));
            }
        }
    }
    const regions = {};
    for (const [name, selector] of Object.entries(spec.regions)) {
        const el = selector ? single(name === "menu" ? document : scope, selector) : scope;
        if (name === "menu" && (!el.__tbBtn || !scope.contains(el.__tbBtn))) {
            throw new Error("The open menu belongs to another window");
        }
        const box = rect(el);
        const style = getComputedStyle(el);
        const controls = [...el.querySelectorAll("button, input, select, textarea, [role=button], [role=menuitem]")]
            .filter(control => {
                const b = rect(control);
                return b.width && b.height && getComputedStyle(control).visibility === "visible";
            });
        if (el.matches("button, input, select, textarea, [role=button]")) controls.unshift(el);
        // Inspect small chrome crops. Editors may scroll their document bodies.
        if (["toolbar", "command-group", "new-chat", "menu",
            "appearance", "switch", "toggle-focus"].includes(name)) {
            const inspect = controls;
            for (const control of inspect) {
                const b = rect(control);
                if (!control.matches(":disabled") && !hit(control, b.x + b.width / 2, b.y + b.height / 2)) {
                    errors.push(name + ": unreachable " + (control.id || control.className));
                }
                if (control.matches("button, [role=button]") && control.clientWidth &&
                    control.scrollWidth > control.clientWidth + 1) {
                    errors.push(name + ": clipped control " + (control.id || control.className));
                }
                for (const text of control.querySelectorAll("span")) {
                    if (text.clientWidth && text.scrollWidth > text.clientWidth + 1 &&
                        getComputedStyle(text).textOverflow !== "ellipsis") {
                        errors.push(name + ": clipped label " + (control.id || control.className));
                    }
                }
            }
            for (const [index, control] of inspect.entries()) {
                const a = rect(control);
                for (const other of inspect.slice(index + 1)) {
                    if (control.contains(other) || other.contains(control)) continue;
                    const b = rect(other);
                    if (Math.min(a.right, b.right) - Math.max(a.left, b.left) > 1 &&
                        Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top) > 1) {
                        errors.push(name + ": intersecting controls");
                    }
                }
            }
        }
        if (name === "toggle-focus" && (style.outlineStyle === "none" ||
            parseFloat(style.outlineWidth) === 0) && style.boxShadow === "none") {
            errors.push("focus indicator missing");
        }
        const padding = name === "toggle-focus" ? 4 : 0;
        const x = Math.floor(box.left) - padding, y = Math.floor(box.top) - padding;
        const right = Math.ceil(box.right) + padding, bottom = Math.ceil(box.bottom) + padding;
        if (x < 0 || y < 0 || right > innerWidth || bottom > innerHeight) {
            errors.push(name + ": crop outside viewport");
        }
        const leftClip = Math.max(0, x), topClip = Math.max(0, y);
        const width = Math.min(innerWidth, right) - leftClip;
        const height = Math.min(innerHeight, bottom) - topClip;
        const svg = el.querySelector("svg");
        const glyph = svg && rect(svg);
        regions[name] = {
            crop: width > 0 && height > 0 ? {
                x: leftClip + scrollX, y: topClip + scrollY, width, height, scale: 1,
            } : null,
            metrics: {
                x: round(box.x - origin.x), y: round(box.y - origin.y),
                width: round(box.width), height: round(box.height),
                availableWidth: round(origin.width),
                ...((name === "content" && windowBounds) ? {
                    windowX: windowBounds.x, windowY: windowBounds.y,
                    windowWidth: windowBounds.width, windowHeight: windowBounds.height,
                } : {}),
                scrollExcess: Math.max(0, el.scrollWidth - el.clientWidth),
                fontFamily: style.fontFamily, fontSize: style.fontSize, fontWeight: style.fontWeight,
                border: style.borderTopWidth, radius: style.borderTopLeftRadius,
                paper: style.backgroundColor, ink: style.color,
                outline: style.outline, shadow: style.boxShadow,
                glyphWidth: glyph && round(glyph.width), glyphHeight: glyph && round(glyph.height),
                stroke: svg && getComputedStyle(svg.querySelector("path,line,polygon,circle") || svg).strokeWidth,
            },
        };
    }
    if (spec.state.startsWith("chat-")) {
        const toolbar = scope.querySelector("#chatHeaderActions");
        if (toolbar.querySelectorAll(".gb-chat-header-btn").length !== 2 ||
            toolbar.querySelectorAll(".gb-parity-workshop-btn").length !==
            (spec.state === "chat-after" ? 1 : 0)) errors.push("unexpected Chat action count");
    }
    if (root.scrollWidth > innerWidth + 1) errors.push("page horizontal overflow");
    if (scope !== document && scope.scrollWidth > scope.clientWidth + 1) {
        errors.push("window content horizontal overflow");
    }
    return {
        errors, regions, scheme, nativeScheme, zoom,
        fonts: [...document.fonts].filter(font => font.status === "loaded")
            .map(font => [font.family, font.weight, font.style].join("/")).sort(),
        app: spec.app,
        accent: appearance?.accent,
        paperToken: getComputedStyle(root).getPropertyValue("--id-paper").trim(),
        inkToken: getComputedStyle(root).getPropertyValue("--id-ink").trim(),
    };
}
