(() => {
    "use strict";
    const root = document.documentElement;
    const theme = window.GBThemeState;
    const assistant = location.pathname === "/suite/assistant/assistant.html";
    const surface = document.querySelector(assistant ? "#gb-main" : "#chat-app #messages");
    const input = document.querySelector(assistant ? "#gbInputDock" : "#chat-app #messageInput");
    if (!theme || !surface?.getClientRects().length || !input ||
        (assistant && !document.querySelector("#gbNavAppearance")) ||
        (!assistant && !document.querySelector("#desktop-content"))) {
        throw new Error("Expected a visible standalone Assistant or desktop Chat");
    }
    const styles = getComputedStyle(surface);
    const control = getComputedStyle(input);
    const identity = getComputedStyle(root);
    const rect = surface.getBoundingClientRect();
    const token = (name) => identity.getPropertyValue("--id-" + name).trim();
    const palette = Object.fromEntries(["paper", "ink", "accent", "accent-text", "focus"].map(
        (name) => [name, token(name)]
    ));
    const context = document.createElement("canvas").getContext("2d");
    function luminance(color) {
        context.clearRect(0, 0, 1, 1);
        context.fillStyle = color;
        context.fillRect(0, 0, 1, 1);
        const rgb = context.getImageData(0, 0, 1, 1).data;
        return [0.2126, 0.7152, 0.0722].reduce((sum, weight, index) => {
            const value = rgb[index] / 255;
            return sum + weight * (value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4);
        }, 0);
    }
    const levels = [luminance(palette.paper), luminance(palette["accent-text"])].sort((a, b) => b - a);
    return {
        app: assistant ? "assistant" : "chat",
        path: location.pathname,
        os: matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light",
        preference: JSON.parse(localStorage.getItem("gb-appearance")),
        current: theme.current(),
        resolved: theme.currentScheme(),
        scheme: root.dataset.colorScheme,
        native: control.colorScheme,
        palette,
        contrast: (levels[0] + 0.05) / (levels[1] + 0.05),
        paper: styles.backgroundColor,
        ink: styles.color,
        focus: document.activeElement === input ? control.boxShadow : null,
        typography: [styles.fontFamily, styles.fontSize, styles.lineHeight, control.fontFamily, control.fontSize],
        geometry: [rect.width, rect.height, styles.padding, control.borderRadius],
        links: [...document.querySelectorAll("link[data-gb-theme-id]")].map(
            (link) => ({ id: link.id, accent: link.dataset.gbThemeId, media: link.media, loaded: !!link.sheet })
        ),
        prepaint: window.__gbAppearanceBeforePaint,
        firstPaint: performance.getEntriesByName("first-paint")[0]?.startTime,
    };
})()
