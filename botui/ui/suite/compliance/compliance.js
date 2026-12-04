if (window.GBAppLifecycle) GBAppLifecycle.begin("compliance");
(function() {
    var t = function(k, d) { return (typeof window.gbT === 'function') ? window.gbT(k, d) : d; };
    var checks = [];
    var issues = [];
    var auditLog = [];
    var risks = [];
    var training = [];
    var currentTab = 'dashboard';

    function showFeedback(msg, type) {
        var el = document.getElementById('compliance-feedback');
        if (!el) {
            el = document.createElement('div');
            el.id = 'compliance-feedback';
            el.style.cssText = 'position:fixed;top:16px;right:16px;padding:10px 16px;border-radius: var(--id-radius-sm);font-size: var(--id-text-xs);z-index:var(--z-system);transition:opacity 0.3s';
            document.body.appendChild(el);
        }
        el.textContent = msg;
        el.style.background = type === 'error' ? 'var(--id-danger-icon)' : 'var(--id-success)';
        el.style.color = '#fff';
        el.style.opacity = '1';
        setTimeout(function() { el.style.opacity = '0'; }, 3000);
    }

    function switchTab(tab) {
        currentTab = tab;
        document.querySelectorAll('.compliance-tab').forEach(function(t) { t.classList.remove('active'); });
        document.querySelectorAll('.compliance-panel').forEach(function(p) { p.classList.remove('active'); });
        var btn = document.querySelector('.compliance-tab[data-tab="' + tab + '"]');
        if (btn) btn.classList.add('active');
        var panel = document.getElementById('panel-' + tab);
        if (panel) panel.classList.add('active');
    }

    // #3080 — one score definition shared with /api/compliance/report: the
    // mean of the per-check scores. The old passed/total ratio showed a number
    // that could not match the report (failure signal: "score disagrees with
    // the Checks tab").
    function overallScore() {
        if (checks.length === 0) return 0;
        var total = 0;
        checks.forEach(function(c) { total += Number(c.score) || 0; });
        return Math.round(total / checks.length);
    }

    function updateStats() {
        var total = checks.length;
        var passed = checks.filter(function(c) { return c.status === 'passed' || c.status === 'compliant'; }).length;
        var failed = checks.filter(function(c) { return c.status === 'failed' || c.status === 'non_compliant'; }).length;
        var warnings = checks.filter(function(c) { return c.status === 'warning' || c.status === 'partial_compliance'; }).length;
        var score = overallScore();
        var statTotal = document.getElementById('stat-total');
        var statPassed = document.getElementById('stat-passed');
        var statFailed = document.getElementById('stat-failed');
        var statWarnings = document.getElementById('stat-warnings');
        var statScore = document.getElementById('stat-score');
        if (statTotal) statTotal.textContent = total;
        if (statPassed) statPassed.textContent = passed;
        if (statFailed) statFailed.textContent = failed;
        if (statWarnings) statWarnings.textContent = warnings;
        if (statScore) statScore.textContent = score + '%';
        renderDashboard();
    }

    function renderDashboard() {
        var frameworks = document.getElementById('frameworks-container');
        if (frameworks) {
            var fwList = window._complianceFrameworks || [];
            frameworks.innerHTML = fwList.map(function(fw) {
                var pct = fw.coverage_percent || 0;
                var colorClass = pct >= 80 ? 'green' : pct >= 50 ? 'yellow' : 'red';
                return '<div class="compliance-framework" style="cursor:pointer" onclick="window._compliance.openFramework(\'' + (fw.name || '').replace(/'/g, '') + '\')">'
                    + '<div class="compliance-framework-name">' + (fw.name || '') + ' <span style="color:var(--text-secondary);font-weight:400;font-size: var(--id-text-xs)">v' + (fw.version || '1.0.0') + '</span></div>'
                    + '<div class="compliance-framework-score">' + pct + '% coverage (' + (fw.controls_with_evidence || 0) + '/' + (fw.total_controls || 0) + ' controls)</div>'
                    + '<div class="compliance-framework-bar"><div class="compliance-framework-bar-fill ' + colorClass + '" style="width:' + pct + '%"></div></div>'
                    + '</div>';
            }).join('');
        }

        var activity = document.getElementById('activity-container');
        if (activity) {
            var recent = auditLog.slice(-5).reverse();
            if (recent.length === 0) {
                activity.innerHTML = '<div class="compliance-empty">' + escapeHtml(t('compliance-no-recent-activity', 'No recent activity')) + '</div>';
            } else {
                activity.innerHTML = recent.map(function(a) {
                    return '<div class="compliance-activity-item">'
                        + '<span class="compliance-badge ' + (a.type || 'info') + '">' + (a.type || 'info') + '</span>'
                        + '<span>' + (a.description || '') + '</span>'
                        + '<span class="compliance-activity-time">' + (a.timestamp || '') + '</span>'
                        + '</div>';
                }).join('');
            }
        }

        var scoreDisplay = document.getElementById('score-display');
        if (scoreDisplay) {
            var score = overallScore();
            var colorClass = score >= 80 ? 'green' : score >= 50 ? 'yellow' : 'red';
            scoreDisplay.innerHTML = '<div class="compliance-score-circle ' + colorClass + '">' + score + '%</div>'
                + '<div class="compliance-score-label">' + escapeHtml(t('compliance-overall-compliance-score', 'Overall Compliance Score')) + '</div>';
        }

        var chart = document.getElementById('score-chart');
        if (chart) {
            var passed = checks.filter(function(c) { return c.status === 'passed'; }).length;
            var failed = checks.filter(function(c) { return c.status === 'failed'; }).length;
            var warnings = checks.filter(function(c) { return c.status === 'warning'; }).length;
            var maxVal = Math.max(passed, failed, warnings, 1);
            chart.innerHTML = '<div class="compliance-chart-col">'
                + '<div class="compliance-chart-value">' + passed + '</div>'
                + '<div class="compliance-chart-bar-fill green" style="height:' + (passed / maxVal * 100) + '%"></div>'
                + '<div class="compliance-chart-label">' + escapeHtml(t('compliance-stat-passed', 'Passed')) + '</div>'
                + '</div>'
                + '<div class="compliance-chart-col">'
                + '<div class="compliance-chart-value">' + failed + '</div>'
                + '<div class="compliance-chart-bar-fill red" style="height:' + (failed / maxVal * 100) + '%"></div>'
                + '<div class="compliance-chart-label">' + escapeHtml(t('compliance-stat-failed', 'Failed')) + '</div>'
                + '</div>'
                + '<div class="compliance-chart-col">'
                + '<div class="compliance-chart-value">' + warnings + '</div>'
                + '<div class="compliance-chart-bar-fill yellow" style="height:' + (warnings / maxVal * 100) + '%"></div>'
                + '<div class="compliance-chart-label">' + escapeHtml(t('compliance-stat-warnings', 'Warnings')) + '</div>'
                + '</div>';
        }
    }

    function renderChecks() {
        var tbody = document.getElementById('checks-tbody');
        if (!tbody) return;
        if (checks.length === 0) {
            tbody.innerHTML = '<tr><td colspan="6" class="compliance-empty">' + escapeHtml(t('compliance-no-checks-found', 'No checks found')) + '</td></tr>';
            return;
        }
        tbody.innerHTML = checks.map(function(c) {
            // The API names the control in control_id/control_name; the old
            // renderer read id/name and printed blanks (#3080).
            var controlId = c.control_id || c.id || '';
            var controlName = c.control_name || c.name || '';
            var score = (c.score == null) ? '—' : Math.round(Number(c.score)) + '%';
            return '<tr>'
                + '<td>' + escapeHtml(String(controlId)) + '</td>'
                + '<td>' + escapeHtml(String(controlName)) + '</td>'
                + '<td><span class="compliance-badge ' + escapeHtml(String(c.framework || '')) + '">' + escapeHtml(String(c.framework || '')) + '</span></td>'
                + '<td><span class="compliance-badge ' + escapeHtml(String(c.status || '')) + '">' + escapeHtml(String(c.status || '')) + '</span></td>'
                + '<td>' + escapeHtml(score) + '</td>'
                + '<td><button class="compliance-action-btn primary" onclick="window._compliance.runCheck(\'' + escapeHtml(String(c.id || '')) + '\')">' + escapeHtml(t('compliance-action-run', 'Run')) + '</button></td>'
                + '</tr>';
        }).join('');
    }

    function renderIssues() {
        var tbody = document.getElementById('issues-tbody');
        if (!tbody) return;
        if (issues.length === 0) {
            tbody.innerHTML = '<tr><td colspan="6" class="compliance-empty">' + escapeHtml(t('compliance-no-issues-found', 'No issues found')) + '</td></tr>';
            return;
        }
        tbody.innerHTML = issues.map(function(iss) {
            return '<tr>'
                + '<td>' + (iss.id || '') + '</td>'
                + '<td>' + (iss.title || '') + '</td>'
                + '<td><span class="compliance-badge ' + (iss.severity || '') + '">' + (iss.severity || '') + '</span></td>'
                + '<td><span class="compliance-badge ' + (iss.status || '') + '">' + (iss.status || '') + '</span></td>'
                + '<td>' + (iss.assignee || '') + '</td>'
                + '<td>' + (iss.created_at || '') + '</td>'
                + '</tr>';
        }).join('');
    }

    function renderAuditLog() {
        var tbody = document.getElementById('audit-tbody');
        if (!tbody) return;
        if (auditLog.length === 0) {
            tbody.innerHTML = '<tr><td colspan="4" class="compliance-empty">' + escapeHtml(t('compliance-no-audit-entries', 'No audit entries')) + '</td></tr>';
            return;
        }
        tbody.innerHTML = auditLog.slice().reverse().map(function(a) {
            return '<tr>'
                + '<td>' + (a.timestamp || '') + '</td>'
                + '<td><span class="compliance-badge ' + (a.type || 'info') + '">' + (a.type || 'info') + '</span></td>'
                + '<td>' + (a.description || '') + '</td>'
                + '<td>' + (a.user || '') + '</td>'
                + '</tr>';
        }).join('');
    }

    function renderRisks() {
        var container = document.getElementById('risks-cards');
        if (!container) return;
        if (risks.length === 0) {
            container.innerHTML = '<div class="compliance-empty">' + escapeHtml(t('compliance-no-risks-recorded', 'No risks recorded')) + '</div>';
            return;
        }
        container.innerHTML = risks.map(function(r) {
            var score = (r.likelihood || 1) * (r.impact || 1);
            var riskClass = 'risk-' + score;
            return '<div class="compliance-risk-card">'
                + '<h4>' + (r.title || '') + '</h4>'
                + '<p>' + (r.description || '') + '</p>'
                + '<div class="compliance-risk-card-meta">'
                + '<span class="compliance-badge ' + riskClass + '">' + t('compliance-risk-score', 'Score: ' + score).replace('{ $score }', score).replace('{$score}', score) + '</span>'
                + '<span class="compliance-badge ' + (r.status || 'open') + '">' + (r.status || 'open') + '</span>'
                + '</div>'
                + '</div>';
        }).join('');
    }

    function renderTraining() {
        var container = document.getElementById('training-list');
        if (!container) return;
        if (training.length === 0) {
            container.innerHTML = '<div class="compliance-empty">' + escapeHtml(t('compliance-no-training-records', 'No training records')) + '</div>';
            return;
        }
        container.innerHTML = training.map(function(t) {
            return '<div class="compliance-training-card">'
                + '<div class="compliance-training-info">'
                + '<h4>' + (t.title || '') + '</h4>'
                + '<p>' + (t.assignee || '') + ' - ' + escapeHtml(t('compliance-due-label', 'Due:')) + ' ' + (t.due_date || '') + '</p>'
                + '</div>'
                + '<span class="compliance-badge ' + (t.status || 'not-started') + '">' + (t.status || 'not-started') + '</span>'
                + '</div>';
        }).join('');
    }

    async function apiCall(url, options) {
        try {
            var resp = await fetch(url, options);
            if (!resp.ok) throw new Error('HTTP ' + resp.status);
            var text = await resp.text();
            return text ? JSON.parse(text) : null;
        } catch (e) {
            showFeedback('API error: ' + e.message, 'error');
            return null;
        }
    }

    async function loadChecks() {
        // #3080 — the report aggregates up to SCORE_SAMPLE_LIMIT (200) rows;
        // request the same window so both scores cover one set of checks.
        var data = await apiCall('/api/compliance/checks?limit=200');
        if (data) { checks = Array.isArray(data) ? data : []; updateStats(); renderChecks(); }
    }

    async function loadFrameworks() {
        var data = await apiCall('/api/compliance/frameworks');
        if (!data) return;
        window._complianceFrameworks = [];
        for (var i = 0; i < data.length; i++) {
            var fw = data[i];
            var detail = await apiCall('/api/compliance/frameworks/' + fw.id);
            window._complianceFrameworks.push({
                id: fw.id,
                name: fw.name,
                version: fw.version,
                coverage_percent: detail ? (detail.coverage_percent || 0) : 0,
                controls_with_evidence: detail ? (detail.controls_with_evidence || 0) : 0,
                total_controls: detail ? (detail.total_controls || 0) : (fw.controls_count || 0)
            });
        }
        renderDashboard();
    }

    function createFramework() {
        // #2297 — themed modal input instead of the blocking native prompt.
        GBModal.prompt('Framework name (LGPD, GDPR, SOC 2, ISO 27001, PCI-DSS or custom):', async function (name) {
        if (!name) return;
        GBModal.prompt('Version (default 1.0.0):', '1.0.0', async function (enteredVersion) {
        var version = enteredVersion || '1.0.0';
        var data = await apiCall('/api/compliance/frameworks', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({
                name: name,
                version: version,
                framework_key: name.toLowerCase().replace(/\s+/g, '_')
            })
        });
        if (data) {
            showFeedback('Framework created', 'success');
            loadFrameworks();
        }
        });
        });
    }

    function openFramework(name) {
        var overlay = document.getElementById('framework-detail-overlay');
        if (!overlay) return;
        overlay.style.display = 'flex';
        var body = document.getElementById('framework-detail-body');
        if (body) {
            body.innerHTML = '<div class="loading-state"><div class="spinner"></div></div>';
        }
        var url = '/api/ui/compliance/framework/' + encodeURIComponent(name);
        if (typeof htmx !== 'undefined' && body) {
            htmx.ajax('GET', url, { target: '#framework-detail-body', swap: 'innerHTML' });
        } else {
            fetch(url)
                .then(function (r) { return r.text(); })
                .then(function (html) { if (body) body.innerHTML = html; })
                .catch(function () {
                    if (body) body.innerHTML = '<div class="framework-detail-error">' + escapeHtml(t('compliance-failed-load-framework', 'Failed to load framework')) + '</div>';
                });
        }
    }

    function closeFrameworkDetail() {
        var overlay = document.getElementById('framework-detail-overlay');
        if (overlay) overlay.style.display = 'none';
    }

    async function loadIssues() {
        var data = await apiCall('/api/compliance/issues');
        if (data) { issues = Array.isArray(data) ? data : []; renderIssues(); }
    }

    async function loadAuditLog() {
        var data = await apiCall('/api/compliance/audit-log');
        if (data) { auditLog = Array.isArray(data) ? data : []; renderAuditLog(); renderDashboard(); }
    }

    async function loadRisks() {
        var data = await apiCall('/api/compliance/risks');
        if (data) { risks = Array.isArray(data) ? data : []; renderRisks(); }
    }

    async function loadTraining() {
        var data = await apiCall('/api/compliance/training');
        if (data) { training = Array.isArray(data) ? data : []; renderTraining(); }
    }

    async function runCheck(checkId) {
        var data = await apiCall('/api/compliance/checks/' + checkId + '/run', { method: 'POST' });
        if (data) {
            showFeedback('Check executed successfully', 'success');
            loadChecks();
            loadAuditLog();
        }
    }

    async function createIssue() {
        var title = document.getElementById('issue-title').value;
        var severity = document.getElementById('issue-severity').value;
        var assignee = document.getElementById('issue-assignee').value;
        var description = document.getElementById('issue-description').value;
        if (!title) { showFeedback('Title is required', 'error'); return; }
        var data = await apiCall('/api/compliance/issues', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ title: title, severity: severity, assignee: assignee, description: description, status: 'open' })
        });
        if (data) {
            hideModal('issue-modal');
            showFeedback('Issue created', 'success');
            loadIssues();
        }
    }

    async function updateIssue(issueId, status) {
        var data = await apiCall('/api/compliance/issues/' + issueId, {
            method: 'PUT',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ status: status })
        });
        if (data) { showFeedback('Issue updated', 'success'); loadIssues(); }
    }

    async function createTraining() {
        var title = document.getElementById('training-title').value;
        var assignee = document.getElementById('training-assignee').value;
        var dueDate = document.getElementById('training-due').value;
        if (!title) { showFeedback('Title is required', 'error'); return; }
        var data = await apiCall('/api/compliance/training', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ title: title, assignee: assignee, due_date: dueDate, status: 'not-started' })
        });
        if (data) {
            hideModal('training-modal');
            showFeedback('Training record created', 'success');
            loadTraining();
        }
    }

    function exportReport() {
        var report = {
            generated_at: new Date().toISOString(),
            checks: checks,
            issues: issues,
            audit_log: auditLog,
            risks: risks,
            training: training
        };
        var blob = new Blob([JSON.stringify(report, null, 2)], { type: 'application/json' });
        var a = document.createElement('a');
        a.href = URL.createObjectURL(blob);
        a.download = 'compliance-report-' + new Date().toISOString().slice(0, 10) + '.json';
        a.click();
        URL.revokeObjectURL(a.href);
        showFeedback('Report exported', 'success');
    }

    function showModal(id) {
        var el = document.getElementById(id);
        if (el) el.classList.add('visible');
    }

    function hideModal(id) {
        var el = document.getElementById(id);
        if (el) el.classList.remove('visible');
    }

    // #2017 — "Run Compliance Scan" used to call a route that the current
    // server does register (`POST /api/compliance/scan`) but the current app
    // never called: the header button only re-fetched the lists, so the scan
    // could not be triggered from the live UI (the legacy `/suite/tools/*`
    // pages that did post it were deleted in 48b4797be). Run the scan, then
    // refresh every list it changes.
    async function runScan() {
        var data = await apiCall('/api/compliance/scan', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' }
        });
        if (data && data.ok) {
            showFeedback(data.message || 'Compliance scan completed', 'success');
        }
        loadAll();
    }

    function loadAll() {
        loadChecks();
        loadIssues();
        loadAuditLog();
        loadRisks();
        loadTraining();
        loadFrameworks();
    }

    document.querySelectorAll('.compliance-tab').forEach(function(tab) {
        tab.addEventListener('click', function() { switchTab(this.dataset.tab); });
    });

    window._compliance = {
        runCheck: runCheck,
        createIssue: createIssue,
        updateIssue: updateIssue,
        createTraining: createTraining,
        exportReport: exportReport,
        showModal: showModal,
        hideModal: hideModal,
        loadAll: loadAll,
        runScan: runScan,
        createFramework: createFramework,
        openFramework: openFramework,
        closeFrameworkDetail: closeFrameworkDetail,
        loadFrameworks: loadFrameworks
    };

    loadAll();
})();
