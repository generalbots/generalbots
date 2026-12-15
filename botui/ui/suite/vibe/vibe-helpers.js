/* #4150 — Vibe has no credential resolver. A legacy credential in the URL is
 * rejected, never read: the value is not decoded, stored or forwarded, only
 * the parameter name is matched so the URL is replaced before the value can
 * reach history, a referrer, a screenshot or telemetry. */
var VIBE_OBSOLETE_URL_PARAMS = [
    "token",
    "access_token",
    "id_token",
    "management_token",
    "gb_token",
    "gb-access-token",
    "gb-ws-token",
];

function vibeIsObsoleteTokenParam(name) {
    return VIBE_OBSOLETE_URL_PARAMS.indexOf(String(name || "").toLowerCase()) !== -1;
}

function vibeScrubCredentialUrl() {
    try {
        var url = new URL(window.location.href);
        var changed = false;
        function removeTokenParam(params) {
            Array.from(params.keys()).forEach(function (key) {
                if (vibeIsObsoleteTokenParam(key)) {
                    params.delete(key);
                    changed = true;
                }
            });
        }
        removeTokenParam(url.searchParams);
        var hash = url.hash.slice(1);
        var queryStart = hash.indexOf("?");
        var isParameterHash = queryStart === -1 && /^[^=/?&]+=/.test(hash);
        if (queryStart !== -1 || isParameterHash) {
            var hashQuery = new URLSearchParams(hash.slice(queryStart + 1));
            var original = hashQuery.toString();
            removeTokenParam(hashQuery);
            var filtered = hashQuery.toString();
            if (filtered !== original) {
                var prefix = isParameterHash ? "" : hash.slice(0, queryStart);
                url.hash = prefix + (filtered ? (isParameterHash ? "" : "?") + filtered : "");
            }
        }
        if (changed && window.history && typeof window.history.replaceState === "function") {
            window.history.replaceState(window.history.state, "", url.pathname + url.search + url.hash);
        }
    } catch (error) {
        // A failed URL rewrite must never turn the original URL into log data.
        if (window.gbLog) window.gbLog.warn("Could not remove an obsolete Vibe URL parameter.");
    }
}

vibeScrubCredentialUrl();

function vibeAuthFetch(path, options) {
    var session = window.GBSession;
    if (!session || typeof session.fetchCookie !== "function") {
        return Promise.reject(new Error("Vibe session transport is unavailable."));
    }
    return session.fetchCookie(path, options);
}

function esc(text) {
var d = document.createElement("div");
d.textContent = text || "";
return d.innerHTML;
}

/* #3627 — every HTML string that reaches an innerHTML assignment goes through
 * the shared allowlist sanitizer first. `marked` passes raw HTML through, and
 * the text is LLM/agent output (including tool results and fetched pages), so
 * it is untrusted. If the sanitizer failed to load we fail closed to escaped
 * text instead of injecting the markup. */
function vibeSanitizeHtml(html) {
    if (window.GBSanitize && typeof window.GBSanitize.html === "function") {
        return window.GBSanitize.html(html);
    }
    return esc(html);
}

function vibeRenderMarkdown(text) {
    var raw = text == null ? "" : String(text);
    if (typeof marked !== "undefined" && marked.parse) {
        return vibeSanitizeHtml(marked.parse(raw));
    }
    return esc(raw);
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
/* System lines echo server errors that can embed user-supplied names; they
 * are plain text, never markup. */
div.textContent = text == null ? "" : String(text);
} else {
div.style.cssText =
"align-self:flex-start;background:var(--surface-hover,transparent);color:var(--text,#263630);padding:6px 10px;border-radius: var(--id-radius-sm) var(--id-radius-sm) var(--id-radius-sm) 0;max-width:92%;word-wrap:break-word;font-size: var(--id-text-xs);line-height:1.5;border:1px solid var(--border,transparent);";
div.className = "vibe-bot-msg";
div.innerHTML = vibeRenderMarkdown(text);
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
el.innerHTML = vibeRenderMarkdown(vibeStreamContent);
var box = document.getElementById("vibeChatMirror");
if (box) box.scrollTop = box.scrollHeight;
}

function vibeFinalizeStream() {
var el = document.getElementById(vibeStreamId);
if (el) {
el.innerHTML = vibeRenderMarkdown(vibeStreamContent);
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
