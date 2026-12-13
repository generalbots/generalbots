"use strict";

if (window.GBAppLifecycle) GBAppLifecycle.begin("attendant");

const API_BASE = window.location.origin;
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
let conversationHistory = [];
let lastQueueError = null;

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
