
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

    function apiGet(path) {
        let token = '';
        try {
            if (window.GBSession && typeof window.GBSession.token === 'function') {
                token = window.GBSession.token() || '';
            }
        } catch (e) { token = ''; }
        if (!token) {
            token =
                (typeof window.getGBAccessToken === 'function' && window.getGBAccessToken()) ||
                localStorage.getItem('token') ||
                localStorage.getItem('id_token') ||
                localStorage.getItem('gb-access-token') ||
                sessionStorage.getItem('gb-access-token') ||
                '';
        }
        const headers = token ? { Authorization: 'Bearer ' + token } : {};
        return fetch(path, { headers: headers })
            .then(function (r) { return r.json().catch(function () { return { success: false }; }); });
    }

    function projectFromContext() {
        const params = window.__gbAppParams__ || {};
        const m = window.location.search.match(/[?&]project=([^&]+)/);
        return (params.project || (m && decodeURIComponent(m[1])) || '').toString();
    }

    function preferredVm(vms) {
        if (!Array.isArray(vms) || !vms.length) return null;
        return vms.find(function (v) {
            return String(v.env || '').indexOf('development') !== -1 && String(v.status || '').indexOf('run') !== -1;
        }) || vms.find(function (v) {
            return String(v.status || '').indexOf('run') !== -1;
        }) || null;
    }

    function fillVmSelect(options, preferred) {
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
        if (preferred && window.GBTerminal) {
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
                label: t('terminal-vm-workspace', 'Workspace VM') + (data.status ? ' (' + data.status + ')' : ''),
            }];
        }).catch(function () { return []; });
    }

    function loadVmOptions() {
        const projectId = projectFromContext();
        if (!projectId) {
            apiGet('/api/vibe/projects').then(function (data) {
                const projects = (data && (data.projects || (data.success && data.data && data.data.projects))) || [];
                const jobs = projects.slice(0, 10).map(function (p) {
                    const pid = p.project_id || p.id;
                    return apiGet('/api/vibe/projects/' + encodeURIComponent(pid) + '/vms').then(function (vd) {
                        const vms = (vd && (vd.vms || (vd.success && vd.data && vd.data.vms))) || [];
                        return vms.map(function (v) {
                            return {
                                container: v.container_name || '',
                                label: (p.name || pid).substring(0, 24) + ' · ' + (v.env || 'vm') + (v.status ? ' (' + v.status + ')' : ''),
                            };
                        });
                    }).catch(function () { return []; });
                });
                return Promise.all([agentVmOptions()].concat(jobs));
            }).then(function (results) {
                const agent = results[0] || [];
                const groups = results.slice(1);
                const flat = [];
                agent.forEach(function (o) { if (o.container) flat.push(o); });
                groups.forEach(function (g) { if (Array.isArray(g)) flat.push.apply(flat, g); });
                const list = flat.filter(function (o) { return o.container; });
                const running = list.find(function (o) { return /run/i.test(o.label || ''); });
                const pref = agent[0] || running || list[0] || null;
                fillVmSelect(list, pref ? pref.container : null);
            }).catch(function () { vmOptionsLoaded = true; });
        } else {
            apiGet('/api/vibe/projects/' + encodeURIComponent(projectId) + '/vms').then(function (vd) {
                const vms = (vd && (vd.vms || (vd.success && vd.data && vd.data.vms))) || [];
                const pref = preferredVm(vms);
                fillVmSelect(vms.map(function (v) {
                    return {
                        container: v.container_name || '',
                        label: (v.env || 'vm') + (v.status ? ' (' + v.status + ')' : ''),
                    };
                }).filter(function (o) { return o.container; }), pref && pref.container_name);
            }).catch(function () { vmOptionsLoaded = true;   });
        }
    }

    function getSelectedContainer() {
        if (!vmOptionsLoaded || !vmSelect) return '';
        return (vmSelect.value || '').trim();
    }

    app._vm = {
        getWsUrl: getWsUrl,
        getSelectedContainer: getSelectedContainer,
        isReady: function () { return vmOptionsLoaded; },
        errorMessage: errorMessage,
        capabilityMessage: capabilityMessage
    };

    if (vmSelect) {
        vmSelect.addEventListener('change', function () { window.GBTerminal.onVmChange(); });
    }
    loadVmOptions();
})(window.GBTerminal = window.GBTerminal || {});
