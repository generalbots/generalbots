(function (D) {
    "use strict";
    var M = D.__git;
    var D = window.VibeDialogs;
    function sidebar() {
        var box = D.el("div", "vibe-git-commit-panel");

        var head = D.el("div", "vibe-dialog-title", "CHANGES");
        var commitBox = D.el("div", "vibe-commit-box");
        var msg = D.el("textarea", "vibe-textarea");
        msg.id = "vibeGitMessage";
        msg.placeholder = "Commit message (Ctrl+Enter)";
        var commitBtn = D.el("button", "vibe-btn primary", "Commit");
        commitBtn.id = "vibeGitCommitBtn";
        commitBtn.disabled = true;
        commitBtn.addEventListener("click", function () { M.commit(false); });
        var commitPushBtn = D.el("button", "vibe-btn", "Commit & Push");
        commitPushBtn.id = "vibeGitCommitPushBtn";
        commitPushBtn.disabled = true;
        commitPushBtn.addEventListener("click", function () { M.commit(true); });
        commitBox.appendChild(msg);
        var btnRow = D.el("div", "vibe-git-btnrow");
        btnRow.appendChild(commitBtn);
        btnRow.appendChild(commitPushBtn);
        commitBox.appendChild(btnRow);
        var selectionCount = D.el("span", "vibe-status info", "0 files selected");
        selectionCount.id = "vibeGitSelectionCount";
        selectionCount.setAttribute("role", "status");
        selectionCount.setAttribute("aria-live", "polite");
        commitBox.appendChild(selectionCount);

        var stageAll = D.el("button", "vibe-btn vibe-git-stageall", "Stage all");
        stageAll.id = "vibeGitStageAll";
        stageAll.disabled = true;
        stageAll.addEventListener("click", function () {
            if (M.state.error || !M.repoName()) return;
            M.state.files.forEach(function (f) { M.state.staged[f.file] = true; });
            M.renderStagedList();
        });

        var list = D.el("div", "vibe-list vibe-git-changes");
        list.id = "vibeGitFileList";
        list.innerHTML = '<div class="vibe-empty">Loading status…</div>';

        box.appendChild(head);
        box.appendChild(commitBox);
        box.appendChild(stageAll);
        box.appendChild(list);
        return box;
    }

    function renderStagedList() {
        var list = document.getElementById("vibeGitFileList");
        if (!list) return;
        if (M.state.error) {
            list.innerHTML = '<div class="vibe-empty vibe-git-state-error" role="status" aria-live="polite" data-state="unavailable">' +
                D.esc(M.state.error) + "</div>";
            if (M.updateSelectionCount) M.updateSelectionCount();
            return;
        }
        if (!M.state.files.length) {
            list.innerHTML = '<div class="vibe-empty">Working tree clean.</div>';
            if (M.updateSelectionCount) M.updateSelectionCount();
            return;
        }
        list.innerHTML = "";
        M.state.files.forEach(function (f) {
            var row = D.el("div", "vibe-list-item");
            var check = D.el("input", "vibe-git-check");
            check.type = "checkbox";
            check.checked = M.state.staged[f.file] !== false;
            check.addEventListener("change", function () {
                M.state.staged[f.file] = check.checked;
                if (M.updateSelectionCount) M.updateSelectionCount();
            });
            var label = D.el("span", "vibe-git-file", f.file);
            var badge = D.el("span", M.badgeClass(M.statusLetter(f)), M.statusLetter(f));
            row.appendChild(check);
            row.appendChild(label);
            row.appendChild(badge);
            row.addEventListener("click", function (ev) {
                if (ev.target === check) return;
                M.state.selected = f.file;
                M.renderCrumb();
                M.loadDiff();
            });
            list.appendChild(row);
        });
        if (M.updateSelectionCount) M.updateSelectionCount();
    }

    function updateSelectionCount() {
        var unavailable = !!M.state.error || M.state.available === false || !M.repoName();
        var total = M.state.files.length;
        var selected = M.state.files.filter(function (f) { return M.state.staged[f.file] !== false; }).length;
        var label = document.getElementById("vibeGitSelectionCount");
        if (label) {
            label.textContent = unavailable
                ? (window.gbT ? window.gbT("vibe-git-unavailable", "Unavailable") : "Unavailable")
                : selected + " of " + total + " files selected";
        }
        ["vibeGitCommitBtn", "vibeGitCommitPushBtn"].forEach(function (id) {
            var button = document.getElementById(id);
            if (button) button.disabled = unavailable || selected === 0;
        });
        var stageAll = document.getElementById("vibeGitStageAll");
        if (stageAll) stageAll.disabled = unavailable;
    }

    M.sidebar = sidebar;
    M.renderStagedList = renderStagedList;
    M.updateSelectionCount = updateSelectionCount;
})(window.VibeDialogs);
