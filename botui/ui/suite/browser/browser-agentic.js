(function () {
    'use strict';
    if (window.GBAppLifecycle) GBAppLifecycle.begin('browser');

    var root = (document.currentScript && document.currentScript.closest &&
        document.currentScript.closest('[id^="window-body-"]')) || document;
    const MEMORY_API = '/api/vibe/browser-memory';
    const DRIVER_API = '/api/vibe/browser-driver';
    let driverRunId = null;
    let driverSteps = [];

    function $(id) {
        return root === document ? document.getElementById(id) : root.querySelector('#' + id);
    }

    function t(key, fallback, params) {
        let text = window.gbT ? window.gbT(key, fallback, params) : fallback;
        text = text == null ? '' : String(text);
        Object.keys(params || {}).forEach(function (name) {
            text = text.split('{' + name + '}').join(String(params[name]));
        });
        return text;
    }

    function authHeaders() {
        try {
            if (window.GBSecurity && typeof window.GBSecurity.buildAuthHeaders === 'function') {
                return window.GBSecurity.buildAuthHeaders({}) || {};
            }
            if (window.GBSession && typeof window.GBSession.token === 'function') {
                const token = window.GBSession.token();
                if (token) return { Authorization: 'Bearer ' + token };
            }
        } catch (e) { /* shared session unavailable */ }
        return {};
    }

    function currentUrl() {
        const input = $('browser-url');
        return input ? input.value.trim() : '';
    }

    function currentDomain() {
        const url = currentUrl();
        try { return new URL(url).hostname; } catch (e) { return ''; }
    }

    function api(path, method, body) {
        const headers = Object.assign({ 'Content-Type': 'application/json' }, authHeaders());
        const opts = { method: method || 'GET', headers: headers, credentials: 'same-origin' };
        if (body) opts.body = JSON.stringify(body);
        return fetch(path, opts).then(function (r) {
            if (!r.ok) {
                return r.json().catch(function () { return {}; }).then(function (data) {
                    const error = new Error('HTTP ' + r.status);
                    error.detail = data;
                    throw error;
                });
            }
            return r.json().catch(function () { return {}; });
        });
    }

    function esc(s) {
        return String(s == null ? '' : s).replace(/[&<>"']/g, function (c) {
            return { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c];
        });
    }

    function renderMemory() {
        const domain = currentDomain();
        const body = $('browser-agentic-body');
        if (!body) return;
        body.innerHTML =
            '<div class="browser-agentic-section">' +
            '<h4>' + esc(t('browser-memory-title', 'Browsing memory')) + '</h4>' +
            '<div class="browser-agentic-row">' +
            '<input id="bmFact" class="browser-agentic-input" data-i18n-placeholder="browser-memory-fact-placeholder" placeholder="' +
            esc(t('browser-memory-fact-placeholder', 'Remember a fact about this page…')) + '" />' +
            '<button id="bmRemember" class="browser-agentic-btn">' + esc(t('browser-memory-remember', 'Remember')) + '</button>' +
            '</div>' +
            '<div id="bmChips" class="browser-agentic-chips"></div>' +
            '</div>' +
            '<div class="browser-agentic-section">' +
            '<h4>' + esc(t('browser-memory-ask-title', 'Ask from memory (cited)')) + '</h4>' +
            '<div class="browser-agentic-row">' +
            '<input id="bmQuestion" class="browser-agentic-input" data-i18n-placeholder="browser-memory-question-placeholder" placeholder="' +
            esc(t('browser-memory-question-placeholder', 'Question about pages you browsed…')) + '" />' +
            '<button id="bmAsk" class="browser-agentic-btn">' + esc(t('browser-memory-ask', 'Ask')) + '</button>' +
            '</div>' +
            '<div id="bmAnswer" class="browser-agentic-answer"></div>' +
            '</div>';

        const domainInput = $('bmFact');
        if (domainInput && domain) {
            domainInput.placeholder = t('browser-memory-fact-domain',
                'Remember a fact about {domain}…', { domain: domain });
        }

        const remember = $('bmRemember');
        if (remember) {
            remember.addEventListener('click', function () {
                const fact = $('bmFact').value.trim();
                const url = currentUrl();
                const dom = currentDomain();
                if (!fact || !dom) {
                    const box = $('bmChips');
                    if (box) box.innerHTML = '<p class="browser-agentic-dim">' +
                        esc(t('browser-memory-needs-page', 'Open a page and enter a fact first.')) + '</p>';
                    return;
                }
                api(MEMORY_API, 'POST', { domain: dom, url: url || dom, fact: fact }).then(function () {
                    $('bmFact').value = '';
                    loadChips();
                }).catch(function () {
                    const box = $('bmChips');
                    if (box) box.innerHTML = '<p class="browser-agentic-dim">' +
                        esc(t('browser-memory-unavailable', 'Browsing memory is unavailable right now.')) + '</p>';
                });
            });
        }

        const ask = $('bmAsk');
        if (ask) {
            ask.addEventListener('click', function () {
                const q = $('bmQuestion').value.trim();
                if (!q) return;
                const answerBox = $('bmAnswer');
                answerBox.innerHTML = '<em>' + esc(t('browser-memory-answering', 'Answering from memory…')) + '</em>';
                const dom = currentDomain();
                api(MEMORY_API + '/ask', 'POST', { question: q, domains: dom ? [dom] : [] }).then(function (d) {
                    if (!d.success) {
                        answerBox.innerHTML = '<p class="browser-agentic-dim">' +
                            esc(t('browser-memory-answer-failed', 'No cited answer is available yet.')) + '</p>';
                        return;
                    }
                    let html = '<p>' + esc(d.answer.answer).replace(/\n/g, '<br>') + '</p>';
                    if (d.answer.citations && d.answer.citations.length) {
                        html += '<ul class="browser-agentic-citations">' + d.answer.citations.map(function (c) {
                            return '<li><a href="#" onclick="event.preventDefault();GBBrowser.go(\'' +
                                esc(c) + '\');return false;">' + esc(c) + '</a></li>';
                        }).join('') + '</ul>';
                    }
                    answerBox.innerHTML = html;
                }).catch(function () {
                    answerBox.innerHTML = '<p class="browser-agentic-dim">' +
                        esc(t('browser-memory-unavailable', 'Browsing memory is unavailable right now.')) + '</p>';
                });
            });
        }

        loadChips();
    }

    function loadChips() {
        const box = $('bmChips');
        if (!box) return;
        const dom = currentDomain();
        const query = dom ? '?domain=' + encodeURIComponent(dom) : '';
        api(MEMORY_API + query).then(function (d) {
            const chips = (d.chips) || [];
            box.innerHTML = '';
            if (!chips.length) {
                box.innerHTML = '<p class="browser-agentic-dim">' +
                    esc(t('browser-memory-empty', 'No memory for this domain yet. Browse and click “Remember”.')) + '</p>';
                return;
            }
            chips.forEach(function (chip) {
                const el = document.createElement('div');
                el.className = 'browser-agentic-chip';
                el.innerHTML = '<strong>' + esc(chip.domain) + '</strong> — ' + esc(chip.fact);
                box.appendChild(el);
            });
        }).catch(function () {
            box.innerHTML = '<p class="browser-agentic-dim">' +
                esc(t('browser-memory-unavailable', 'Browsing memory is unavailable right now.')) + '</p>';
        });
    }

    function renderDriver() {
        const body = $('browser-agentic-body');
        if (!body) return;
        body.innerHTML =
            '<div class="browser-agentic-section">' +
            '<h4>' + esc(t('browser-task-title', 'Browser driver (task contract)')) + '</h4>' +
            '<div class="browser-agentic-row"><label for="bdGoal">' + esc(t('browser-task-goal', 'Goal')) + '</label>' +
            '<input id="bdGoal" class="browser-agentic-input" data-i18n-placeholder="browser-task-goal-placeholder" placeholder="' +
            esc(t('browser-task-goal-placeholder', 'e.g. extract pricing from the homepage')) + '" /></div>' +
            '<div class="browser-agentic-row"><label for="bdPolicy">' + esc(t('browser-task-policy', 'Policy')) + '</label>' +
            '<input id="bdPolicy" class="browser-agentic-input" value="' +
            esc(t('browser-task-default-policy', 'read-only, no logins')) + '" /></div>' +
            '<div class="browser-agentic-row"><label for="bdBudget">' + esc(t('browser-task-budget', 'Budget')) + '</label>' +
            '<input id="bdBudget" class="browser-agentic-input" type="number" min="1" max="50" value="8" style="width:4rem" /> ' +
            esc(t('browser-task-steps', 'steps')) + '</div>' +
            '<button id="bdStart" class="browser-agentic-btn">' +
            (window.GBIcons ? window.GBIcons.html('play', 14) : '') +
            ' ' + esc(t('browser-task-start', 'Start task')) + '</button>' +
            '<div id="bdPlan" class="browser-agentic-plan"></div>' +
            '</div>';

        const start = $('bdStart');
        if (!start) return;
        start.addEventListener('click', function () {
            const goal = $('bdGoal').value.trim();
            const policy = $('bdPolicy').value.trim();
            const budget = parseInt($('bdBudget').value, 10) || 8;
            const url = currentUrl();
            const planBox = $('bdPlan');
            if (!url || !goal) {
                planBox.innerHTML = '<p class="browser-agentic-dim">' +
                    esc(t('browser-task-required', 'Open a page and enter a goal first.')) + '</p>';
                return;
            }
            start.disabled = true;
            planBox.innerHTML = '<p class="browser-agentic-dim">' +
                esc(t('browser-task-starting', 'Starting task…')) + '</p>';
            api(DRIVER_API + '/start', 'POST', {
                contract: {
                    url: url,
                    goal: goal,
                    policy: policy || t('browser-task-default-policy', 'read-only, no logins'),
                    budget_steps: budget
                }
            }).then(function (d) {
                start.disabled = false;
                if (!d.success) {
                    planBox.innerHTML = '<p class="browser-agentic-dim">' +
                        esc(t('browser-task-failed', 'Could not start the task.')) +
                        (d.error ? ' ' + esc(d.error) : '') + '</p>';
                    return;
                }
                driverRunId = d.run.run_id;
                driverSteps = d.run.plan || [];
                renderPlan(d.run);
                GBBrowser.go(url);
            }).catch(function () {
                start.disabled = false;
                planBox.innerHTML = '<p class="browser-agentic-dim">' +
                    esc(t('browser-task-failed', 'Could not start the task.')) + '</p>';
            });
        });
    }

    function renderPlan(run) {
        const box = $('bdPlan');
        if (!box) return;
        const steps = run.plan || [];
        const done = (run.steps || []).length;
        let html = '<h5>' + esc(t('browser-task-plan', 'Plan ({done}/{total} steps)',
            { done: done, total: steps.length })) + '</h5><ol class="browser-agentic-plan-list">';
        steps.forEach(function (s, i) {
            const completed = i < done;
            html += '<li class="' + (completed ? 'done' : '') + '">' + esc(s) +
                (completed ? ' ' + (window.GBIcons ? window.GBIcons.html('check', 14) : '') :
                    ' <button class="browser-agentic-btn small" data-step="' + i + '">' +
                    esc(t('browser-task-done', 'done')) + '</button>') +
                '</li>';
        });
        html += '</ol>';
        if (done >= steps.length && run.status !== 'complete') {
            html += '<button id="bdComplete" class="browser-agentic-btn">' +
                esc(t('browser-task-complete', 'Finish and complete')) + '</button>';
        }
        box.innerHTML = html;

        box.querySelectorAll('button[data-step]').forEach(function (btn) {
            btn.addEventListener('click', function () {
                const i = parseInt(btn.dataset.step, 10);
                const step = driverSteps[i];
                if (!driverRunId || !step) return;
                api(DRIVER_API + '/runs/' + encodeURIComponent(driverRunId) + '/step', 'POST', {
                    description: step,
                    detail: t('browser-task-step-detail', 'executed by user')
                }).then(function (d) {
                    if (d.run) renderPlan(d.run);
                }).catch(function () {});
            });
        });
        const finish = $('bdComplete');
        if (finish) {
            finish.addEventListener('click', function () {
                api(DRIVER_API + '/runs/' + encodeURIComponent(driverRunId) + '/complete', 'POST')
                    .then(function (d) { if (d.run) renderPlan(d.run); })
                    .catch(function () {});
            });
        }
    }

    function wire() {
        const toggle = $('btn-agentic');
        const panel = $('browser-agentic-panel');
        if (!toggle || !panel) return;
        toggle.addEventListener('click', function () {
            const visible = panel.style.display !== 'none';
            panel.style.display = visible ? 'none' : 'flex';
            if (!visible) {
                const activeTab = panel.querySelector('.browser-agentic-tab.active');
                const tab = activeTab ? activeTab.dataset.tab : 'chips';
                if (tab === 'chips') renderMemory(); else renderDriver();
            }
        });
        panel.querySelectorAll('.browser-agentic-tab').forEach(function (tab) {
            tab.addEventListener('click', function () {
                panel.querySelectorAll('.browser-agentic-tab').forEach(function (item) { item.classList.remove('active'); });
                tab.classList.add('active');
                if (tab.dataset.tab === 'chips') renderMemory(); else renderDriver();
            });
        });
    }

    if (document.readyState === 'loading') {
        document.addEventListener('DOMContentLoaded', wire);
    } else {
        wire();
    }
    if (window.GBAppLifecycle) GBAppLifecycle.end('browser');
})();
