
(function (app) {
'use strict';
if (window.GBAppLifecycle) GBAppLifecycle.begin("handoff");

function t(key, fallback, params) {
    if (typeof window.gbT === 'function') return window.gbT(key, fallback, params || {});
    return fallback.replace(/\{(\w+)\}/g, (token, name) => params?.[name] ?? token);
}

Object.assign(app, {
    t: t,

    state: {
        queue: [],
        agents: [],
        analytics: [],
        channels: [],
        csat: [],
        transcripts: [],
        sla: null,
        current: null,
        currentEvents: [],
        conversationSelection: null,
        lastError: null
    },

    init() {
        document.querySelectorAll('.handoff-tab').forEach(tab => {
            tab.addEventListener('click', () => {
                document.querySelectorAll('.handoff-tab').forEach(t => t.classList.remove('active'));
                document.querySelectorAll('.handoff-view').forEach(v => v.classList.remove('active'));
                tab.classList.add('active');
                const view = document.getElementById(tab.dataset.view + '-view');
                if (view) view.classList.add('active');
            });
        });
        const search = document.getElementById('handoffSearch');
        if (search) search.addEventListener('input', () => this.applyQueueFilter());
        const channelFilter = document.getElementById('handoffChannelFilter');
        if (channelFilter) channelFilter.addEventListener('change', () => this.applyQueueFilter());
        const transcriptSearch = document.getElementById('transcriptSearch');
        if (transcriptSearch) transcriptSearch.addEventListener('input', () => this.applyTranscriptFilter());
        document.querySelectorAll('[data-handoff-refresh]').forEach(btn => {
            btn.addEventListener('click', () => this.loadAll());
        });
        this.bindDelegates();
        this.loadAll();
    },

    // #3438 — the credential is the HttpOnly suite cookie. No token is read
    // from storage; a 401 is surfaced as "sign in", never as an empty console.
    async api(path, opts) {
        const options = Object.assign({ credentials: 'same-origin' }, opts || {});
        const headers = Object.assign({ 'Content-Type': 'application/json' }, options.headers || {});
        if (this.authToken()) headers.Authorization = 'Bearer ' + this.authToken();
        if (path.startsWith('/api/handoff/') && !/^(GET|HEAD|OPTIONS)$/i.test(options.method || 'GET')) {
            const csrf = (document.cookie || '').match(/(?:^|;\s*)csrf_token=([^;]+)/);
            if (csrf) headers['X-CSRF-Token'] = decodeURIComponent(csrf[1]);
        }
        options.headers = headers;
        const res = await fetch(path, options);
        if (res.status === 401) {
            this.showAuthGate();
            const error = new Error(t('handoff-auth-required', 'Sign in to open Handoff'));
            error.status = 401;
            throw error;
        }
        if (!res.ok) {
            let detail = '';
            try { const body = await res.json(); detail = body && body.error ? body.error : ''; } catch (e) { detail = ''; }
            const error = new Error(detail || ('HTTP ' + res.status));
            error.status = res.status;
            throw error;
        }
        if (res.status === 204) return null;
        return res.json();
    },

    authToken() {
        if (typeof window.getGBAccessToken === 'function') return window.getGBAccessToken() || null;
        if (window.GBSession && typeof window.GBSession.token === 'function') return window.GBSession.token() || null;
        return null;
    },

    showAuthGate() {
        this.state.lastError = 'unauthorized';
        const queue = document.getElementById('queue-list');
        if (!queue) return;
        const link = document.createElement('a');
        link.href = (window.GB_LOGIN_URL || '/login') +
            '?redirect=' + encodeURIComponent(window.location.origin + '/handoff');
        link.textContent = t('auth-sign-in-to-account', 'Sign in to your General Bots account');
        queue.innerHTML = '';
        const box = document.createElement('div');
        box.className = 'empty-state';
        box.setAttribute('role', 'alert');
        box.appendChild(link);
        queue.appendChild(box);
    },

    async loadAll() {
        await Promise.allSettled([
            this.loadQueue(), this.loadAnalytics(), this.loadChannels(), this.loadCSAT(),
            this.loadAgents(), this.loadSLA(), this.loadTranscripts(), this.loadDeflection(),
            this.loadAnalyticsCharts()
        ]);
    }
});
})(window.HandoffApp = window.HandoffApp || {});
