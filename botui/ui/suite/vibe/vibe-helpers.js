function vibeUrlToken() {
    try {
        var raw = (window.location.hash || "") + "&" + (window.location.search || "");
        var m = /[?&]token=([^&]+)/.exec(raw);
        return m ? decodeURIComponent(m[1]) : "";
    } catch (e) {
        return "";
    }
}

function vibeAccessToken() {
    var stored =
        (typeof window.getGBAccessToken === "function" && window.getGBAccessToken()) ||
        localStorage.getItem("token") ||
        localStorage.getItem("id_token") ||
        localStorage.getItem("gb-access-token") ||
        sessionStorage.getItem("gb-access-token") ||
        localStorage.getItem("management_token") ||
        "";
    if (stored) return stored;
    var fromUrl = vibeUrlToken();
    if (fromUrl) {
        try {
            localStorage.setItem("gb-access-token", fromUrl);
        } catch (e) { window.gbLogError ? gbLogError(e, "vibeAccessToken") : console.error("vibeAccessToken", e); }
    }
    return fromUrl;
}

function vibeAuthFetch(path, options) {
    options = options || {};
    options.headers = Object.assign({}, options.headers || {});
    var token = vibeAccessToken();
    if (token) options.headers.Authorization = "Bearer " + token;
    return fetch(path, options);
}

function esc(text) {
var d = document.createElement("div");
d.textContent = text || "";
return d.innerHTML;
}

function vibeAddMsg(role, text) {
var isChat = role === "user" || role === "bot";
var box = isChat ? vibeChatMirrorEl() : document.getElementById("vibeRunnerLogList");
if (!box) return null;
var div = document.createElement("div");
if (role === "user") {
div.style.cssText =
"align-self:flex-end;background:var(--id-accent,var(--id-hl-function));color:var(--id-surface-solid);font-weight:500;padding:6px 10px;border-radius: var(--id-radius-sm) var(--id-radius-sm) 0 var(--id-radius-sm);max-width:92%;word-wrap:break-word;font-size: var(--id-text-xs);line-height:1.45;";
div.textContent = text;
} else if (role === "system") {
div.style.cssText =
"align-self:flex-start;color:var(--id-accent-text,#84d669);padding:2px 0;font-size: var(--id-text-xs);line-height:1.5;word-wrap:break-word;";
div.innerHTML = text;
} else {
div.style.cssText =
"align-self:flex-start;background:var(--surface-hover,transparent);color:var(--text,#263630);padding:6px 10px;border-radius: var(--id-radius-sm) var(--id-radius-sm) var(--id-radius-sm) 0;max-width:92%;word-wrap:break-word;font-size: var(--id-text-xs);line-height:1.5;border:1px solid var(--border,transparent);";
div.className = "vibe-bot-msg";
if (typeof marked !== "undefined" && marked.parse) {
div.innerHTML = marked.parse(text);
} else {
div.textContent = text;
}
}
box.appendChild(div);
box.scrollTop = box.scrollHeight;
return div;
}

function vibeAddStreamStart() {
vibeStreamId = "vibe-stream-" + Date.now();
vibeStreamContent = "";
var el = vibeAddMsg("bot", "▍");
if (el) el.id = vibeStreamId;
return el;
}

function vibeChatMirrorEl() {
    var el = document.getElementById("vibeChatMirror");
    if (!el) {
        el = document.createElement("div");
        el.id = "vibeChatMirror";
        el.style.cssText = "display:none;position:absolute;left:-9999px;top:0;width:1px;height:1px;overflow:hidden;";
        document.body.appendChild(el);
    }
    return el;
}

function vibeUpdateStream(content) {
vibeStreamContent += content || "";
var el = document.getElementById(vibeStreamId);
if (!el) return;
if (typeof marked !== "undefined" && marked.parse) {
el.innerHTML = marked.parse(vibeStreamContent);
} else {
el.textContent = vibeStreamContent;
}
var box = document.getElementById("vibeChatMirror");
if (box) box.scrollTop = box.scrollHeight;
}

function vibeFinalizeStream() {
var el = document.getElementById(vibeStreamId);
if (el) {
if (typeof marked !== "undefined" && marked.parse) {
el.innerHTML = marked.parse(vibeStreamContent);
} else {
el.textContent = vibeStreamContent;
}
el.removeAttribute("id");
}
vibeStreamId = null;
vibeStreamContent = "";
vibeStreaming = false;
}

function vibeMakeWindowDraggable(el, handleSel) {
    if (!el || el.dataset.vibeDrag) return;  
    el.dataset.vibeDrag = "1";
    var handle = handleSel ? el.querySelector(handleSel) : el;
    if (!handle) handle = el;
    handle.style.cursor = "move";
    var startX = 0, startY = 0, origLeft = 0, origTop = 0, dragging = false, moved = false;
    handle.addEventListener("pointerdown", function (e) {
        if (e.button !== 0) return;
        if (e.target.closest("button,input,select,a,textarea")) return;
        dragging = true;
        moved = false;
        startX = e.clientX;
        startY = e.clientY;
        var rect = el.getBoundingClientRect();
        origLeft = rect.left;
        origTop = rect.top;
        el.style.left = rect.left + "px";
        el.style.top = rect.top + "px";
        el.style.right = "auto";
        el.style.bottom = "auto";
        e.preventDefault();
    });
    document.addEventListener("pointermove", function (e) {
        if (!dragging) return;
        var dx = e.clientX - startX;
        var dy = e.clientY - startY;
        if (!moved && Math.hypot(dx, dy) > 4) moved = true;
        if (!moved) return;
        el.style.left = Math.max(0, origLeft + dx) + "px";
        el.style.top = Math.max(0, origTop + dy) + "px";
    });
    document.addEventListener("pointerup", function () {
        dragging = false;
    });
    handle.addEventListener("click", function (e) {
        if (moved) {
            e.preventDefault();
            e.stopPropagation();
            moved = false;
        }
    }, true);
}

function vibeMakeWindowResizable(el, minW, minH) {
    if (!el || el.dataset.vibeResize) return;  
    el.dataset.vibeResize = "1";
    minW = minW || 240;
    minH = minH || 160;
    var grip = document.createElement("div");
    grip.style.cssText =
        "position:absolute;right:0;bottom:0;width:16px;height:16px;cursor:se-resize;" +
        "background:linear-gradient(135deg,transparent 50%,color-mix(in srgb, var(--id-surface-solid) 18%, transparent) 50%);" +
        "border-bottom-right-radius: var(--id-radius-sm);z-index:5;";
    el.style.position = "absolute";
    el.appendChild(grip);
    var startX = 0, startY = 0, origW = 0, origH = 0, resizing = false;
    grip.addEventListener("pointerdown", function (e) {
        if (e.button !== 0) return;
        resizing = true;
        startX = e.clientX;
        startY = e.clientY;
        origW = el.offsetWidth;
        origH = el.offsetHeight;
        e.preventDefault();
        e.stopPropagation();
    });
    document.addEventListener("pointermove", function (e) {
        if (!resizing) return;
        el.style.width = Math.max(minW, origW + (e.clientX - startX)) + "px";
        el.style.height = Math.max(minH, origH + (e.clientY - startY)) + "px";
    });
    document.addEventListener("pointerup", function () {
        resizing = false;
    });
}

function isRelocated(el) {
    if (!el) return true;
    if (el.classList && el.classList.contains("vibe-tool-relocated")) return true;
    var p = el.parentElement;
    while (p) {
        if (/^window-body-/.test(p.id || "")) return true;
        p = p.parentElement;
    }
    return false;
}

function vibeWireWindowPanels() {
    if (!isRelocated(document.getElementById("vibeRunDock"))) {
        vibeMakeWindowDraggable(document.getElementById("vibeRunDock"), ".vibe-rd-handle");
        vibeMakeWindowResizable(document.getElementById("vibeRunDock"), 260, 200);
    }
    if (!isRelocated(document.getElementById("vibeGraphPanel"))) {
        vibeMakeWindowDraggable(document.getElementById("vibeGraphPanel"), "#vibeGraphPanel > div:first-child");
        vibeMakeWindowResizable(document.getElementById("vibeGraphPanel"), 320, 240);
    }
    if (!isRelocated(document.getElementById("vibeMetricsPanel"))) {
        vibeMakeWindowDraggable(document.getElementById("vibeMetricsPanel"), "#vibeMetricsPanel > div:first-child");
        vibeMakeWindowResizable(document.getElementById("vibeMetricsPanel"), 320, 240);
    }
}

function setVibeStatus(status) {
}
