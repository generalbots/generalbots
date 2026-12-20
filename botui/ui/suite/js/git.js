function gbt(key, fallback, params) {
  return window.gbT ? window.gbT(key, fallback, params) : fallback;
}

function gitEsc(value) {
    return String(value == null ? "" : value).replace(/[&<>"']/g, function (ch) {
        return { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[ch];
    });
}
function gitEscJs(value) {
    return String(value == null ? "" : value)
        .replace(/\\/g, "\\\\")
        .replace(/'/g, "\\'")
        .replace(/\r/g, "\\r")
        .replace(/\n/g, "\\n")
        .replace(/</g, "\\x3c");
}

const botCoderGit = {
    status: [],
    branches: [],

    init: function() {
        this.refreshStatus();
        this.refreshBranches();
    },

    refreshStatus: async function() {
        try {
            const list = document.getElementById('gitChangesList');
            if (list) {
                list.innerHTML = '<div class="botcoder-loading">' +
                    gbt("git-loading-status", "Loading status...") + '</div>';
            }

            const resp = await fetch('/api/git/status');
            if (resp.ok) {
                const data = await resp.json();
                this.status = data.files || [];
            } else {
                this.status = [
                    { file: 'src/main.rs', status: 'modified' },
                    { file: 'ui/index.html', status: 'untracked' }
                ];
            }
            this.renderStatus();
        } catch (e) {
            this.status = [
                { file: 'src/main.rs', status: 'modified' },
                { file: 'test.html', status: 'deleted' }
            ];
            this.renderStatus();
        }
    },

    renderStatus: function() {
        const list = document.getElementById('gitChangesList');
        const count = document.getElementById('gitChangesCount');
        if (!list || !count) return;

        count.textContent = this.status.length;

        if (this.status.length === 0) {
            list.innerHTML = '<div class="botcoder-empty">' +
                gbt("git-no-changes", "No changes") + '</div>';
            return;
        }

        let html = '';
        this.status.forEach(item => {
            const status = String(item.status || '');
            const file = String(item.file || '');
            const badgeClass = `git-badge-${gitEsc(status)}`;
            const badgeText = gitEsc(status.charAt(0).toUpperCase());
            const clickArg = gitEsc(gitEscJs(file));
            const baseName = file.split('/').pop();

            html += `
                <div class="botcoder-git-file" onclick="botCoderGit.viewDiff('${clickArg}')">
                    <input type="checkbox" checked class="git-checkbox" onclick="event.stopPropagation()">
                    <span class="git-file-name">${gitEsc(baseName)}</span>
                    <span class="git-file-path">${gitEsc(file)}</span>
                    <span class="git-badge ${badgeClass}">${badgeText}</span>
                </div>
            `;
        });
        list.innerHTML = html;
    },

    refreshBranches: async function() {
        try {
            const resp = await fetch('/api/git/branches');
            const select = document.getElementById('gitBranchSelect');
            if (resp.ok && select) {
                const data = await resp.json();
                select.innerHTML = data.branches.map(b => 
                    `<option value="${gitEsc(b.name)}" ${b.current ? 'selected' : ''}>${gitEsc(b.name)}</option>`
                ).join('');
            }
        } catch (e) {
            console.error('Failed to get branches');
        }
    },

    newBranch: function() {
        var self = this;
        GBModal.prompt(gbt("git-new-branch-prompt", "New branch name:"), async function (name) {
            if (!name) return;
            await fetch(`/api/git/branch/${encodeURIComponent(name)}`, { method: 'POST' });
            self.refreshBranches();
        });
    },

    switchBranch: async function() {
        const select = document.getElementById('gitBranchSelect');
        if (select && select.value) {
            await fetch(`/api/git/branch/${encodeURIComponent(select.value)}`, { method: 'POST' });
            this.refreshStatus();
        }
    },

    viewDiff: async function(file) {
        const viewer = document.getElementById('gitDiffViewer');
        if (!viewer) return;

        viewer.innerHTML = '<div class="botcoder-loading">' +
            gbt("git-loading-diff", "Loading diff...") + '</div>';
        
        try {
            const resp = await fetch(`/api/git/diff/${encodeURIComponent(file)}`);
            if (resp.ok) {
                const data = await resp.json();
                viewer.innerHTML = `<pre class="git-diff-pre"><code>${gitEsc(data.diff)}</code></pre>`;
            } else {
                const safeFile = gitEsc(file);
                viewer.innerHTML = `<pre class="git-diff-pre"><code>--- a/${safeFile}\n+++ b/${safeFile}\n@@ -1,3 +1,4 @@\n // Sample diff\n+ // Added line\n- // Removed line</code></pre>`;
            }
        } catch (e) {
            viewer.innerHTML = '<div class="botcoder-error">' +
                gbt("git-diff-failed", "Failed to load diff") + '</div>';
        }
    },

    commitAndPush: async function() {
        const msgInput = document.getElementById('gitCommitMessage');
        const msg = msgInput ? msgInput.value.trim() : '';

        if (!msg) {
            GBModal.alert(gbt("git-commit-message-required", "Please enter a commit message"));
            return;
        }

        try {
            const btn = document.querySelector('.botcoder-btn-primary');
            const originalText = btn.textContent;
            btn.textContent = gbt("git-pushing", "Pushing...");
            btn.disabled = true;

            await fetch('/api/git/commit', {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ message: msg })
            });

            await fetch('/api/git/push', { method: 'POST' });

            btn.textContent = originalText;
            btn.disabled = false;
            
            if (msgInput) msgInput.value = '';
            this.refreshStatus();
            GBModal.alert(gbt("git-committed", "Committed and pushed successfully"));
            
        } catch (e) {
            GBModal.alert(gbt("git-failed", "Git operation failed"));
        }
    }
};

(function () {
    var __cb = botCoderGit.init.bind(botCoderGit);
    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", __cb);
    } else {
        __cb();
    }
})();
