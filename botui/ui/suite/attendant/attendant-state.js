"use strict";

if (window.GBAppLifecycle) GBAppLifecycle.begin("attendant");

const ATTENDANT_POLL_MS = 5000;
const ATTENDANT_STORAGE_ID = "gb-attendant-id";
const ATTENDANT_STORAGE_NAME = "gb-attendant-name";

let currentSessionId = null;
let currentAttendantId = null;
let currentAttendantName = "";
let currentAttendantStatus = "offline";
let conversations = [];
let attendants = [];
let ws = null;
let reconnectAttempts = 0;
let reconnectTimer = null;
let pollTimer = null;
let queueFilter = "all";
let attendantIdentity = null;
let attendantJoined = false;
let connectionState = "offline";
let queueInFlight = false;
let claimNextInFlight = false;
let conversationHistory = [];
let attendantCanned = [];
let attendantTags = [];
let attendantWrapUpCodes = [];
let pendingCannedResponse = null;

let llmAssistConfig = {
    tips_enabled: false,
    polish_enabled: false,
    smart_replies_enabled: false,
    auto_summary_enabled: false,
    sentiment_enabled: false,
};

function at(key, fallback, params) {
    if (typeof window.gbT === "function") {
        const value = window.gbT(key, fallback, params);
        if (value != null && value !== key) return String(value);
    }
    let text = String(fallback == null ? key : fallback);
    if (params && typeof params === "object") {
        Object.keys(params).forEach((name) => {
            text = text.split("{" + name + "}").join(String(params[name]));
        });
    }
    return text;
}

function attendantEscape(value) {
    if (window.GBShared && window.GBShared.html && typeof window.GBShared.html.escape === "function") {
        return window.GBShared.html.escape(value);
    }
    return String(value == null ? "" : value)
        .replace(/&/g, "&amp;")
        .replace(/</g, "&lt;")
        .replace(/>/g, "&gt;")
        .replace(/"/g, "&quot;")
        .replace(/'/g, "&#39;");
}

/* Legacy name used by the emoji picker. */
function escapeHtml(value) {
    return attendantEscape(value);
}

function attendantCsrfToken() {
    try {
        const match = document.cookie.match(/(?:^|;\s*)csrf_token=([^;]+)/);
        return match ? decodeURIComponent(match[1]) : "";
    } catch (e) {
        return "";
    }
}

function attendantFetch(url, options) {
    const init = Object.assign({}, options || {});
    init.credentials = "same-origin";
    if (window.GBSession && typeof window.GBSession.fetch === "function") {
        return window.GBSession.fetch(url, init);
    }
    const headers = new Headers(init.headers || {});
    const csrf = attendantCsrfToken();
    if (csrf && !headers.has("X-CSRF-Token")) headers.set("X-CSRF-Token", csrf);
    init.headers = headers;
    return window.fetch(url, init);
}

async function attendantApi(url, options) {
    const response = await attendantFetch(url, options);
    const text = await response.text();
    let body = null;
    if (text) {
        try {
            body = JSON.parse(text);
        } catch (e) {
            body = null;
        }
    }
    if (!response.ok) {
        const detail =
            body && typeof body === "object"
                ? body.message || body.error || body.detail || ""
                : "";
        const error = new Error(detail || at("attendant-http-error", "Request failed ({status})", { status: response.status }));
        error.status = response.status;
        error.body = body;
        throw error;
    }
    return body;
}

async function attendantApiFallback(primaryUrl, primaryOptions, fallbackUrl, fallbackOptions) {
    try {
        return await attendantApi(primaryUrl, primaryOptions);
    } catch (error) {
        if (fallbackUrl && (error.status === 404 || error.status === 405)) {
            return attendantApi(fallbackUrl, fallbackOptions || primaryOptions);
        }
        throw error;
    }
}

function attendantNormalizeAgent(row) {
    const source = row && typeof row === "object" ? row : {};
    const id = source.agent_id || source.id || "";
    const status = source.status || "online";
    return {
        agent_id: id,
        name: source.name || source.username || at("attendant-you", "You"),
        status: status,
        status_message: source.status_message || null,
        last_activity_at: source.last_activity_at || new Date().toISOString(),
        available: source.available !== undefined ? !!source.available : status === "online",
        channel: source.channel || null,
    };
}

function attendantNormalizeSession(raw) {
    if (!raw || typeof raw !== "object") return null;
    if (raw.session_id && raw.user_name !== undefined) {
        return Object.assign({ tags: [] }, raw, {
            tags: Array.isArray(raw.tags) ? raw.tags.filter(Boolean) : [],
        });
    }
    const id = raw.id || raw.session_id || "";
    if (!id) return null;
    const status = raw.status === "ended" ? "resolved" : (raw.status || "waiting");
    const started = raw.started_at || raw.created_at || raw.last_message_time || "";
    let wait = Number(raw.wait_time_seconds);
    if (!Number.isFinite(wait) || wait <= 0) {
        wait = 0;
        if (status === "waiting" && started) {
            const startedAt = new Date(started).getTime();
            if (!Number.isNaN(startedAt)) wait = Math.max(0, Math.floor((Date.now() - startedAt) / 1000));
        }
    }
    return {
        session_id: id,
        user_id: raw.customer_id || raw.user_id || null,
        bot_id: raw.bot_id || null,
        channel: raw.channel || "web",
        user_name: raw.customer_name || raw.user_name || at("attendant-anonymous", "Anonymous"),
        user_email: raw.customer_email || raw.user_email || null,
        user_phone: raw.customer_phone || raw.user_phone || null,
        last_message: raw.initial_message || raw.last_message || raw.subject || "",
        last_message_time: raw.last_message_time || raw.started_at || raw.created_at || "",
        waiting_time_seconds: wait,
        priority: Number(raw.priority) || 0,
        status: status,
        server_status: raw.status || "waiting",
        assigned_to: raw.agent_id || raw.assigned_to || null,
        assigned_to_name: raw.assigned_to_name || null,
        tags: Array.isArray(raw.tags) ? raw.tags.filter(Boolean) : [],
        session_number: raw.session_number || "",
        subject: raw.subject || "",
        transfer_count: Number(raw.transfer_count) || 0,
    };
}

function attendantNormalizeMessage(raw) {
    const source = raw && typeof raw === "object" ? raw : {};
    const kind = source.sender_type || source.sender || "";
    const sender =
        kind === "customer" ? "customer" : kind === "system" ? "system" : kind === "attendant" || kind === "agent" ? "attendant" : "system";
    return {
        sender: sender,
        content: source.content || "",
        created_at: source.created_at || "",
        is_internal: source.is_internal === true,
        attachments: Array.isArray(source.attachments) ? source.attachments : [],
    };
}

function attendantApiError(error) {
    if (!error) return at("attendant-toast-error", "An error occurred");
    if (error.status === 401) return at("attendant-sign-in-required", "Sign in to use the attendant console.");
    if (error.status === 403) return at("attendant-forbidden", "You do not have permission to use the attendant console.");
    if (error.status === 409) return error.message;
    if (error.name === "TypeError") return at("attendant-server-error", "The attendant service is unavailable. Try again.");
    return error.message || at("attendant-toast-error", "An error occurred");
}

async function loadAttendantIdentity() {
    try {
        if (window.GBSession && typeof window.GBSession.probe === "function") {
            const auth = window.GBSession.auth || (await window.GBSession.probe(null, true));
            if (auth) {
                return {
                    authenticated: auth.is_authenticated === true || auth.status === "authenticated",
                    userId: auth.user_id || "",
                    botName: auth.bot_name || "",
                };
            }
        }
        const bot = window.__INITIAL_BOT_NAME__ || "default";
        const response = await window.fetch("/api/auth?bot_name=" + encodeURIComponent(bot), {
            credentials: "same-origin",
        });
        if (!response.ok) return null;
        const auth = await response.json();
        return {
            authenticated: auth.is_authenticated === true || auth.status === "authenticated",
            userId: auth.user_id || "",
            botName: auth.bot_name || bot,
        };
    } catch (e) {
        return null;
    }
}

function attendantStoredAgent() {
    try {
        const id = sessionStorage.getItem(ATTENDANT_STORAGE_ID) || "";
        const name = sessionStorage.getItem(ATTENDANT_STORAGE_NAME) || "";
        return id ? { id: id, name: name } : null;
    } catch (e) {
        return null;
    }
}

function attendantRememberAgent(id, name) {
    try {
        if (id) sessionStorage.setItem(ATTENDANT_STORAGE_ID, id);
        else sessionStorage.removeItem(ATTENDANT_STORAGE_ID);
        if (name) sessionStorage.setItem(ATTENDANT_STORAGE_NAME, name);
        else sessionStorage.removeItem(ATTENDANT_STORAGE_NAME);
    } catch (e) {
        /* private mode keeps the identity for this page only */
    }
}

function setConnectionState(next) {
    const previous = connectionState;
    connectionState = next;
    const host = document.getElementById("attendantConnection");
    const label = document.getElementById("attendantConnectionText");
    const key =
        next === "live"
            ? "attendant-connection-live"
            : next === "polling"
              ? "attendant-connection-polling"
              : "attendant-connection-offline";
    const fallback = next === "live" ? "Live" : next === "polling" ? "Polling" : "Offline";
    if (host) host.setAttribute("data-state", next);
    if (label) label.textContent = at(key, fallback);
    if (previous === next) return;
    if (next === "live" && previous !== "offline") {
        showToast(at("attendant-toast-connection-restored", "Connection restored"), "success");
    } else if (next === "offline" && previous === "live") {
        showToast(at("attendant-toast-connection-lost", "Connection lost. Reconnecting..."), "warning");
    }
}

function attendantStatusKey(status) {
    if (status === "busy") return "attendant-status-busy-msg";
    if (status === "away") return "attendant-status-away-msg";
    if (status === "online") return "attendant-status-ready";
    return "attendant-status-offline-msg";
}

function showToast(message, type) {
    const container = document.getElementById("toastContainer");
    if (!container) return;
    const toast = document.createElement("div");
    toast.className = "toast " + (type || "info");
    const isAlert = type === "error" || type === "warning";
    toast.setAttribute("role", isAlert ? "alert" : "status");
    toast.setAttribute("aria-live", isAlert ? "assertive" : "polite");
    toast.setAttribute("aria-atomic", "true");
    const text = document.createElement("span");
    text.textContent = message;
    toast.appendChild(text);
    container.appendChild(toast);
    setTimeout(() => {
        toast.style.opacity = "0";
        setTimeout(() => toast.remove(), 300);
    }, 4000);
}

function formatTime(timestamp) {
    if (!timestamp) return "";
    const date = new Date(timestamp);
    if (isNaN(date.getTime())) return "";
    const now = new Date();
    const diff = (now - date) / 1000;
    if (diff < 60) return at("attendant-just-now", "Just now");
    if (diff < 3600) return Math.floor(diff / 60) + " min";
    if (diff < 86400) return gbFormatTime(date, { hour: "2-digit", minute: "2-digit" });
    return gbFormatDate(date);
}

function formatWaitTime(seconds) {
    if (!seconds || seconds < 0) return "";
    if (seconds < 60) return seconds + "s";
    if (seconds < 3600) return Math.floor(seconds / 60) + "m";
    return Math.floor(seconds / 3600) + "h " + Math.floor((seconds % 3600) / 60) + "m";
}
