
if (window.GBAppLifecycle) GBAppLifecycle.begin("terminal");

(function (app) {
    'use strict';

    function t(key, fallback) {
        return window.gbT ? window.gbT(key, fallback) : fallback;
    }

    function getWsUrl(sessionId, capability) {
        const proto = location.protocol === 'https:' ? 'wss:' : 'ws:';
        return proto + '//' + location.host + '/api/terminal/ws?id=' +
            encodeURIComponent(sessionId) + '&capability=' + encodeURIComponent(capability || '');
    }

    function errorMessage(data, status) {
        const code = (data && (data.error || data.code)) || '';
        const detail = data && (data.message || data.error);
        const context = currentContext();
        if (context && window.GBTerminalContext && (code === 'vm_not_found' || code === 'vm_stopped' || code === 'no_workspace_vm')) {
            return window.GBTerminalContext.message({
                context: context,
                state: code === 'vm_stopped' ? 'stopped' : 'missing'
            });
        }
        if (code === 'agent_vm_unavailable') {
            return t('terminal-error-agent-vm-unavailable', 'Terminal requires the agent VM, which is not available in this build.');
        }
        if (code === 'no_workspace_vm') {
            return t('terminal-error-no-workspace-vm', 'No workspace VM is running. Send a message in chat to start your workspace, then reopen the terminal.');
        }
        if (code === 'vm_not_found' || code === 'vm_stopped') {
            return t('terminal-error-vm-stopped', 'Your workspace VM is not running. Send a message in chat to start it, then reopen the terminal.');
        }
        if (code === 'incus_unavailable') {
            return t('terminal-error-incus-unavailable', 'Terminal needs Incus, but it is not installed or not available on this machine.');
        }
        if (code === 'terminal_forbidden') {
            return t('terminal-error-forbidden', 'The terminal cannot access the workspace VM. Check the Incus permissions.');
        }
        if (code === 'terminal_unavailable') {
            return detail || t('terminal-error-unavailable', 'Terminal is not available in this build.');
        }
        if (code === 'not_found' || status === 404) {
            return t('terminal-error-api-missing', 'Terminal is not available in this build (the terminal API is not compiled).');
        }
        return detail || ('HTTP ' + status);
    }

    function capabilityMessage() {
        const cfg = window.productConfig;
        if (cfg && cfg.terminal_available === false) {
            return t('terminal-error-desktop-build', 'Terminal requires the agent VM, which is not available in this desktop build.');
        }
        return '';
    }

    const vmSelect = document.getElementById('termVmSelect');
    let vmOptionsLoaded = false;
    let contextResult = null;
    let loadSeq = 0;

    function apiGet(path) {
        const security = window.GBSecurity;
        const headers = security && typeof security.buildAuthHeaders === 'function'
            ? security.buildAuthHeaders({}) : {};
        const send = window.GBSession && typeof window.GBSession.fetch === 'function'
            ? window.GBSession.fetch.bind(window.GBSession) : fetch;
        return send(path, { headers: headers })
            .then(function (r) { return r.json().catch(function () { return { success: false }; }); });
    }

    function queryParam(query, name) {
        const match = String(query || '').match(new RegExp('[?&]' + name + '=([^&]*)'));
        if (!match) return '';
        try { return decodeURIComponent(match[1].replace(/\+/g, ' ')); }
        catch (error) { return ''; }
    }

    function currentContext() {
        if (window.GBTerminalContext && typeof window.GBTerminalContext.fromParams === 'function') {
            return window.GBTerminalContext.fromParams(window.__gbAppParams__ || {});
        }
        const params = window.__gbAppParams__ || {};
        const query = window.location && window.location.search ? window.location.search : '';
        const queryProject = queryParam(query, 'project') || queryParam(query, 'projectId') || queryParam(query, 'project_id');
        const project = (params.project || params.projectId || params.project_id ||
            queryProject || '').toString().trim();
        if (!project) return null;
        const queryEnv = queryParam(query, 'environment') || queryParam(query, 'env');
        const rawEnv = params.environment || params.env || queryEnv || 'development';
        let env = String(rawEnv).trim().toLowerCase();
        if (env === 'dev') env = 'development';
        if (env === 'prod') env = 'production';
        return { project: project, env: env || 'development' };
    }

    function fillVmSelect(options, preferred, notify) {
        if (!vmSelect) return;
        vmSelect.innerHTML = '';
        let preselected = false;
        options.forEach(function (o) {
            const opt = document.createElement('option');
            opt.value = o.container || '';
            opt.textContent = o.label;
            if (preferred && o.container === preferred) {
                opt.selected = true;
                preselected = true;
            }
            vmSelect.appendChild(opt);
        });
        vmSelect.disabled = options.length === 0;
        if (options.length && !preselected) {
            vmSelect.selectedIndex = 0;
        }
        vmOptionsLoaded = true;
        if (notify && preferred && window.GBTerminal) {
            setTimeout(function () {
                if (window.GBTerminal && window.GBTerminal.onVmChange) window.GBTerminal.onVmChange();
            }, 250);
        }
    }

    function agentVmOptions() {
        return apiGet('/api/agent/vm/status').then(function (data) {
            if (!data || !data.has_vm || !data.vm_name) return [];
            return [{
                container: data.vm_name,
                status: data.status || '',
                label: t('terminal-vm-workspace', 'Workspace VM') + (data.status ? ' (' + data.status + ')' : ''),
            }];
        }).catch(function () { return []; });
    }

    function loadStandaloneOptions(seq) {
        return apiGet('/api/vibe/projects').then(function (data) {
            const projects = (data && (data.projects || (data.success && data.data && data.data.projects))) || [];
            const jobs = projects.slice(0, 10).map(function (p) {
                const pid = p.project_id || p.id;
                return apiGet('/api/vibe/projects/' + encodeURIComponent(pid) + '/vms').then(function (vd) {
                    const vms = (vd && (vd.vms || (vd.success && vd.data && vd.data.vms))) || [];
                    return vms.map(function (v) {
                        return {
                            container: v.container_name || '',
                            status: v.status || '',
                            label: (p.name || pid).substring(0, 24) + ' · ' + (v.env || 'vm') + (v.status ? ' (' + v.status + ')' : ''),
                        };
                    });
                }).catch(function () { return []; });
            });
            return Promise.all([agentVmOptions()].concat(jobs));
        }).then(function (results) {
            if (seq !== loadSeq) return;
            const agent = results[0] || [];
            const groups = results.slice(1);
            const flat = [];
            agent.forEach(function (o) { if (o.container) flat.push(o); });
            groups.forEach(function (g) { if (Array.isArray(g)) flat.push.apply(flat, g); });
            const list = flat.filter(function (o) { return o.container; });
            const running = list.find(function (o) {
                return String(o.status || '').trim().toLowerCase() === 'running';
            });
            const preferredAgent = agent.find(function (o) {
                return String(o.status || '').trim().toLowerCase() === 'running';
            });
            const pref = preferredAgent || running || agent[0] || list[0] || null;
            fillVmSelect(list, pref ? pref.container : null, false);
        }).catch(function () {
            if (seq === loadSeq) fillVmSelect([], null, false);
        });
    }

    function loadVmOptions() {
        const seq = ++loadSeq;
        vmOptionsLoaded = false;
        contextResult = null;
        const ctx = currentContext();
        if (!ctx) return loadStandaloneOptions(seq);
        if (!window.GBTerminalContext || typeof window.GBTerminalContext.resolve !== 'function') {
            contextResult = { context: ctx, state: 'lookup_error', ok: false };
            fillVmSelect([], null, false);
            return Promise.resolve(contextResult);
        }
        const snapshot = ctx;
        return window.GBTerminalContext.resolve(snapshot, {
            isCurrent: function () {
                if (seq !== loadSeq) return false;
                return window.GBTerminalContext.same(currentContext(), snapshot);
            }
        }).then(function (result) {
            if (seq !== loadSeq) return result;
            if (result && result.state === 'stale') return loadVmOptions();
            contextResult = result || { context: snapshot, state: 'lookup_error', ok: false };
            if (contextResult.ok) {
                fillVmSelect([{
                    container: contextResult.container,
                    label: (snapshot.env || 'vm') + ' (' + ((contextResult.vm && contextResult.vm.status) || 'running') + ')',
                }], contextResult.container, false);
            } else {
                fillVmSelect([], null, false);
            }
            return contextResult;
        }).catch(function () {
            if (seq !== loadSeq) return null;
            contextResult = { context: snapshot, state: 'lookup_error', ok: false };
            fillVmSelect([], null, false);
            return contextResult;
        });
    }

    function getSelectedContainer() {
        if (!vmOptionsLoaded || !vmSelect) return '';
        if (contextResult && !contextResult.ok) return '';
        return (vmSelect.value || '').trim();
    }

    function getContextMessage() {
        if (!contextResult || contextResult.ok) return '';
        if (window.GBTerminalContext && typeof window.GBTerminalContext.message === 'function') {
            return window.GBTerminalContext.message(contextResult);
        }
        return '';
    }

    app._vm = {
        getWsUrl: getWsUrl,
        getSelectedContainer: getSelectedContainer,
        getContextMessage: getContextMessage,
        refresh: loadVmOptions,
        isReady: function () { return vmOptionsLoaded; },
        errorMessage: errorMessage,
        capabilityMessage: capabilityMessage
    };

    if (vmSelect) {
        vmSelect.addEventListener('change', function () { window.GBTerminal.onVmChange(); });
    }
    document.addEventListener('gb:deep-link', function (event) {
        const detail = event && event.detail;
        if (!detail || detail.appId !== 'terminal') return;
        loadVmOptions().then(function () {
            if (window.GBTerminal && typeof window.GBTerminal.onVmChange === 'function') {
                window.GBTerminal.onVmChange();
            }
        });
    });
    loadVmOptions();
})(window.GBTerminal = window.GBTerminal || {});
