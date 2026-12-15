/* Evaluate in Chrome through CDP after opening the Minutes surface with
 * synthetic meeting responses. Geometry is measured in the actual shell CSS.
 * The fixture never opens a modal, submits a form or sends a request. */
(() => {
    "use strict";

    const app = document.querySelector('.min-container[data-gb-app="minutes"]');
    const header = app?.querySelector(".min-header");
    if (!header) throw new Error("Mount the Minutes surface first.");

    const controls = Array.from(header.querySelectorAll(".min-header-actions button"));
    if (controls.length !== 6) throw new Error("Expected all six Minutes header actions.");

    const host = document.createElement("div");
    host.style.cssText = "position:fixed;inset-inline-start:-3000px;inset-block-start:0;visibility:hidden";
    document.body.append(host);

    function measure(width, longTitle) {
        const fixture = app.cloneNode(false);
        const fixtureHeader = header.cloneNode(true);
        fixture.style.inlineSize = width + "px";
        fixture.style.blockSize = "560px";
        fixture.append(fixtureHeader);
        if (longTitle) fixtureHeader.querySelector("h1").textContent = "Reunião extraordinária ".repeat(8);
        for (const button of fixtureHeader.querySelectorAll("button")) {
            button.removeAttribute("onclick");
            for (const name of button.getAttributeNames()) {
                if (name.startsWith("hx-")) button.removeAttribute(name);
            }
        }
        host.append(fixture);
        try {
            const bounds = fixtureHeader.getBoundingClientRect();
            if (fixtureHeader.scrollWidth > fixtureHeader.clientWidth + 1) {
                throw new Error("Minutes header overflows at " + width + "px.");
            }
            const actions = Array.from(fixtureHeader.querySelectorAll("button")).map((button) => {
                const rect = button.getBoundingClientRect();
                if (rect.left < bounds.left - 1 || rect.right > bounds.right + 1 ||
                    rect.top < bounds.top - 1 || rect.bottom > bounds.bottom + 1 ||
                    rect.width < 44 || rect.height < 44) {
                    throw new Error(button.dataset.i18n + " is clipped or too small at " + width + "px.");
                }
                return { key: button.dataset.i18n, width: rect.width, height: rect.height };
            });
            return { width, longTitle, clientWidth: fixtureHeader.clientWidth, actions };
        } finally {
            fixture.remove();
        }
    }

    try {
        return [measure(1220, false), measure(550, false), measure(390, false),
                measure(550, true), measure(390, true)];
    } finally {
        host.remove();
    }
})();
