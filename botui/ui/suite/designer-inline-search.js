
        function showSearchPanel() {
            let panel = document.getElementById('search-panel');
            if (!panel) {
                panel = document.createElement('div');
                panel.id = 'search-panel';
                panel.className = 'magic-panel visible';
                panel.style.right = '300px';
                panel.innerHTML = '<div class="magic-header"><span>Search Nodes</span><button class="magic-close" onclick="hideSearchPanel()">&times;</button></div>'
                    + '<div style="padding:12px"><input type="text" id="node-search-input" placeholder="Search by type or content..." oninput="searchNodes(this.value)" style="width:100%;padding:8px;border:1px solid var(--border);border-radius: var(--id-radius-sm);background:var(--surface);color:var(--text)"></div>'
                    + '<div id="search-results" style="padding:0 12px 12px;max-height:300px;overflow-y:auto"></div>';
                document.body.appendChild(panel);
            } else {
                panel.classList.add('visible');
            }
            document.getElementById('node-search-input').focus();
        }

        function hideSearchPanel() {
            var panel = document.getElementById('search-panel');
            if (panel) panel.classList.remove('visible');
        }

        function searchNodes(query) {
            var results = document.getElementById('search-results');
            if (!results) return;
            if (!query.trim()) { results.innerHTML = ''; return; }
            var q = query.toLowerCase();
            var found = [];
            GBDesignerState.nodes.forEach(function(node) {
                var template = GBDesignerTemplates[node.type];
                var label = node.type;
                var fieldText = Object.values(node.fields).join(' ').toLowerCase();
                if (label.toLowerCase().includes(q) || fieldText.includes(q)) {
                    found.push(node);
                }
            });
            if (found.length === 0) {
                results.innerHTML = '<div style="text-align:center;color:var(--text-secondary);padding:16px">No nodes found</div>';
                return;
            }
            results.innerHTML = found.map(function(node) {
                return '<div style="padding:8px;border:1px solid var(--border);border-radius: var(--id-radius-sm);margin-bottom:6px;cursor:pointer;display:flex;justify-content:space-between;align-items:center" onclick="selectAndPan(\'' + node.id + '\')">'
                    + '<span><strong>' + node.type + '</strong> - ' + Object.values(node.fields).join(', ').substring(0, 60) + '</span>'
                    + '<span style="color:var(--text-secondary);font-size: var(--id-text-xs)">(' + Math.round(node.x) + ',' + Math.round(node.y) + ')</span>'
                    + '</div>';
            }).join('');
        }

        function selectAndPan(nodeId) {
            selectNode(nodeId);
            var node = GBDesignerState.nodes.get(nodeId);
            if (node) {
                GBDesignerState.pan.x = -node.x * GBDesignerState.zoom + 400;
                GBDesignerState.pan.y = -node.y * GBDesignerState.zoom + 300;
                updateCanvasTransform();
            }
        }

        async function deployFlow() {
            var filename = document.getElementById('current-filename').value;
            if (!filename && !GBDesignerState.driveSource) {
                GBModal.alert('Save the flow first before deploying.');
                return;
            }
            var basCode = generateBasCode();
            var path = GBDesignerState.driveSource ? GBDesignerState.driveSource.path : filename;
            var bucket = GBDesignerState.driveSource ? GBDesignerState.driveSource.bucket : null;

            if (!bucket) {
                bucket = await new Promise(function (resolve) {
                    GBModal.prompt('Enter bot bucket name (e.g., mybot.gbai):', function (value) {
                        resolve(value || null);
                    });
                });
                if (!bucket) return;
            }
            if (!path) path = 'dialog.bas';

            try {
                var resp = await fetch('/api/files/write', {
                    method: 'POST',
                    headers: { 'Content-Type': 'application/json' },
                    body: JSON.stringify({ bucket: bucket, path: path, content: basCode })
                });
                if (resp.ok) {
                    GBModal.alert('Flow deployed to ' + bucket + '/' + path + ' successfully!');
                } else {
                    var err = await resp.json();
                    GBModal.alert('Deploy failed: ' + (err.error || 'Unknown error'));
                }
            } catch (e) {
                GBModal.alert('Deploy failed: ' + e.message);
            }
        }

        function showVersionsPanel() {
            var panel = document.getElementById('versions-panel');
            if (!panel) {
                panel = document.createElement('div');
                panel.id = 'versions-panel';
                panel.className = 'magic-panel visible';
                panel.style.right = '300px';
                panel.innerHTML = '<div class="magic-header"><span>Version History</span><button class="magic-close" onclick="hideVersionsPanel()">&times;</button></div>'
                    + '<div id="versions-content" style="padding:12px;max-height:400px;overflow-y:auto"></div>';
                document.body.appendChild(panel);
            } else {
                panel.classList.add('visible');
            }
            loadVersions();
        }

        function hideVersionsPanel() {
            var panel = document.getElementById('versions-panel');
            if (panel) panel.classList.remove('visible');
        }

        async function loadVersions() {
            var content = document.getElementById('versions-content');
            if (!content) return;
            content.innerHTML = '<div style="text-align:center;color:var(--text-secondary)">Loading versions...</div>';
            var filename = document.getElementById('current-filename').value;
            if (!filename && !GBDesignerState.driveSource) {
                content.innerHTML = '<div style="text-align:center;color:var(--text-secondary);padding:20px">No file saved yet. Save your flow first.</div>';
                return;
            }
            var path = GBDesignerState.driveSource ? GBDesignerState.driveSource.path : filename;
            var bucket = GBDesignerState.driveSource ? GBDesignerState.driveSource.bucket : 'default';
            try {
                var resp = await fetch('/api/files/versions/list', {
                    method: 'POST',
                    headers: { 'Content-Type': 'application/json' },
                    body: JSON.stringify({ bucket: bucket, path: path })
                });
                if (resp.ok) {
                    var payload = await resp.json();
                    var versions = Array.isArray(payload) ? payload : (payload.versions || []);
                    if (versions.length === 0) {
                        content.innerHTML = '<div style="text-align:center;color:var(--text-secondary);padding:20px">No version history available.</div>';
                        return;
                    }
                    content.innerHTML = versions.map(function(v, i) {
                        var label = v.label || v.stamp || ('Version ' + (versions.length - i));
                        return '<div style="padding:8px;border:1px solid var(--border);border-radius: var(--id-radius-sm);margin-bottom:6px;cursor:pointer;display:flex;justify-content:space-between" data-designer-version="' + String(v.version || v.id || '').replace(/"/g, '&quot;') + '">'
                            + '<span>' + label + '</span>'
                            + '<span style="color:var(--text-secondary);font-size: var(--id-text-xs)">' + (v.date || '') + '</span>'
                            + '</div>';
                    }).join('');
                    Array.prototype.forEach.call(content.querySelectorAll('[data-designer-version]'), function (row) {
                        row.addEventListener('click', function () { restoreVersion(row.getAttribute('data-designer-version')); });
                    });
                } else {
                    content.innerHTML = '<div style="text-align:center;color:var(--text-secondary);padding:20px">Could not load versions.</div>';
                }
            } catch (e) {
                content.innerHTML = '<div style="text-align:center;color:var(--text-secondary);padding:20px">Error loading versions.</div>';
            }
        }

        function restoreVersion(versionId) {
            GBModal.confirm('Restore this version? Current unsaved changes will be lost.', async function () {
            var filename = document.getElementById('current-filename').value;
            var path = GBDesignerState.driveSource ? GBDesignerState.driveSource.path : filename;
            var bucket = GBDesignerState.driveSource ? GBDesignerState.driveSource.bucket : 'default';
            try {
                var restoreResp = await fetch('/api/files/versions/restore', {
                    method: 'POST',
                    headers: { 'Content-Type': 'application/json' },
                    body: JSON.stringify({ bucket: bucket, path: path, version: versionId })
                });
                if (!restoreResp.ok) throw new Error('HTTP ' + restoreResp.status);
                var resp = await fetch('/api/files/read', {
                    method: 'POST',
                    headers: { 'Content-Type': 'application/json' },
                    body: JSON.stringify({ bucket: bucket, path: path })
                });
                if (resp.ok) {
                    var data = await resp.json();
                    if (data.content) {
                        document.getElementById('canvas-inner').innerHTML = '';
                        GBDesignerState.nodes.clear();
                        GBDesignerState.connections = [];
                        GBDesignerState.selectedNode = null;
                        GBDesignerState.history = [];
                        GBDesignerState.historyIndex = -1;
                        GBDesignerState.nextNodeId = 1;
                        parseBasicCodeToNodes(data.content);
                        hideVersionsPanel();
                    }
                }
            } catch (e) {
                GBModal.alert('Error restoring version: ' + e.message);
            }
            });
        }

        function gbDesignerBoot() {
            if (typeof window.initDesigner === 'function') window.initDesigner();
        }
        if (document.readyState === 'loading') {
            if (!window.__gbDesignerDomReadyBound) {
                window.__gbDesignerDomReadyBound = true;
                document.addEventListener('DOMContentLoaded', gbDesignerBoot);
            }
        } else {
            gbDesignerBoot();
        }
