"use strict";
(function (root) {
    const MAX = 1024 * 1024;
    let worker, next = 0, activeRequests = 0;
    const pending = new Map(), latest = new Map();
    const captionDrafts = new Map();
    function key(request) { return request.session_id + ":" + request.op; }
    function valid(response, request) {
        return response && response.protocol === 1 && response.save === "not-saved" &&
            response.request_id === request.request_id && response.session_id === request.session_id &&
            response.revision === request.revision && response.sequence === request.sequence &&
            latest.get(key(request)) === request.request_id;
    }
    async function native(request) {
        if (latest.get(key(request)) !== request.request_id) throw new Error("stale-response");
        let nativeRequest = request;
        if (request.op === "captions") {
            let input = request.input;
            if (typeof input.text !== "string") {
                const cached = captionDrafts.get(input.timeline_id);
                if (!cached || cached.revision !== request.revision) throw new Error("timeline-unavailable");
                input = {...cached.input, at_ms:input.at_ms};
            }
            input = {...input};
            delete input.timeline_id;
            nativeRequest = {...request,input};
        }
        const headers = {"Content-Type":"application/json"};
        const csrf = document.cookie.split("; ").find(value => value.startsWith("csrf_token="));
        if (csrf) headers["X-CSRF-Token"] = decodeURIComponent(csrf.slice(11));
        const response = await fetch("/api/slides/core/preview", {
            method:"POST", credentials:"same-origin", headers, body:JSON.stringify(nativeRequest)
        });
        if (!response.ok) throw new Error("preview-unavailable");
        const text = await response.text();
        if (new TextEncoder().encode(text).length > MAX) throw new Error("message-too-large");
        return JSON.parse(text);
    }
    function ensureWorker() {
        if (worker) return worker;
        worker = new Worker("/suite/slides/slides-core-worker.js");
        worker.onmessage = event => {
            const entry = pending.get(event.data && event.data.request_id);
            if (!entry) return;
            pending.delete(entry.request.request_id);
            clearTimeout(entry.timer);
            if (["worker-unavailable", "timeline_unavailable", "unsupported-operation", "unsupported-protocol"].includes(event.data.error)) {
                native(entry.request).then(entry.resolve, entry.reject);
            } else entry.resolve(event.data);
        };
        worker.onerror = () => {
            worker.terminate(); worker = null;
            for (const entry of pending.values()) {
                clearTimeout(entry.timer);
                native(entry.request).then(entry.resolve, entry.reject);
            }
            pending.clear();
        };
        return worker;
    }
    async function preview(op, input, context) {
        const ctx = context || {};
        if (typeof ctx.sessionId !== "string" || !ctx.sessionId || ctx.sessionId.length > 128 ||
            typeof op !== "string" || !["captions", "theme", "picture", "capabilities", "sections", "plan_section_membership"].includes(op) ||
            !Number.isSafeInteger(ctx.revision) || ctx.revision < 0 ||
            !Number.isSafeInteger(ctx.sequence) || ctx.sequence < 0) throw new Error("invalid-context");
        if (activeRequests >= 16) throw new Error("preview-budget-exceeded");
        const request = {protocol:1, request_id:"slides-" + (++next), session_id:ctx.sessionId,
            revision:ctx.revision, sequence:ctx.sequence, op, input};
        const bytes = new TextEncoder().encode(JSON.stringify(request));
        if (bytes.length > MAX) throw new Error("message-too-large");
        if (op === "captions" && typeof input.text === "string" && typeof input.timeline_id === "string") {
            if (captionDrafts.has(input.timeline_id)) throw new Error("timeline-id-reused");
            if (captionDrafts.size >= 8) captionDrafts.delete(captionDrafts.keys().next().value);
            captionDrafts.set(input.timeline_id, {input:{...input},revision:ctx.revision});
        }
        if (!latest.has(key(request)) && latest.size >= 256) latest.delete(latest.keys().next().value);
        latest.set(key(request), request.request_id);
        activeRequests++;
        try {
        const response = await new Promise((resolve, reject) => {
            let active;
            try { active = ensureWorker(); } catch (error) {
                native(request).then(resolve, reject); return;
            }
            const timer = setTimeout(() => {
                pending.delete(request.request_id);
                native(request).then(resolve, reject);
            }, 10000);
            pending.set(request.request_id, {request, resolve, reject, timer});
            active.postMessage(request);
        });
        if (!valid(response, request)) throw new Error("stale-response");
        if (response.error) throw new Error(response.error);
        return response.output;
        } finally { activeRequests--; }
    }
    function reset() {
        latest.clear();
        captionDrafts.clear();
        for (const entry of pending.values()) {
            clearTimeout(entry.timer); entry.reject(new Error("cancelled"));
        }
        pending.clear();
        if (worker) worker.terminate();
        worker = null;
    }
    root.GBSlidesCore = {preview, reset};
    root.addEventListener("pagehide", reset);
    root.addEventListener("gb:logout", reset);
    root.addEventListener("gb:session:cleared", reset);
})(window);
