
(function (app) {
  "use strict";
  const {
    APP, DEFAULT_PLAN_ID, STATUSES, PRIORITIES, isServerPlanId, authHeaders,
    $, $$, el, uid, today, addDays, clamp, Store, View, renderKanban, renderGantt, renderList,
  } = app;

  function inputToTime(value) {
    if (!value) return null;
    if (window.GBDateTime && window.GBDateTime.toDate) {
      const date = window.GBDateTime.toDate(value);
      return isNaN(date.getTime()) ? null : date.getTime();
    }
    const parts = value.split("-");
    const date = new Date(Number(parts[0]), Number(parts[1]) - 1, Number(parts[2]), 12, 0, 0, 0);
    return isNaN(date.getTime()) ? null : date.getTime();
  }

  function openTaskEditor(task) {
    const modal = $("#plan-modal-container");
    if (!modal) return;
    const opener = document.activeElement;
    modal.innerHTML = "";
    const prioOpts = PRIORITIES.map(function (p) { return '<option value="' + p.id + '"' + (task.priority === p.id ? " selected" : "") + '>' + p.label + '</option>'; }).join("");
    const stOpts = STATUSES.map(function (s) { return '<option value="' + s.id + '"' + (task.status === s.id ? " selected" : "") + '>' + s.label + '</option>'; }).join("");
    // Local components, not `toISOString()`: a date input is a civil day, so
    // east of UTC a local midnight would otherwise render as the previous day.
    const toDateInput = function (ts) {
      if (!ts) return "";
      if (window.GBDateTime && window.GBDateTime.dateOnly) return window.GBDateTime.dateOnly(ts);
      const d = new Date(ts);
      if (isNaN(d.getTime())) return "";
      const pad = function (n) { return String(n).padStart(2, "0"); };
      return d.getFullYear() + "-" + pad(d.getMonth() + 1) + "-" + pad(d.getDate());
    };
    modal.innerHTML = '<div class="plan-modal-backdrop" id="plan-modal-backdrop"></div>' +
      '<div class="plan-modal">' +
        '<div class="plan-modal-header"><h3>Editar Tarefa</h3><button class="plan-modal-close" id="plan-modal-close">×</button></div>' +
        '<div class="plan-modal-body">' +
          '<label>Título<input id="f-title" value="' + (task.title || "").replace(/"/g, "&quot;") + '" /></label>' +
          '<label>Status<select id="f-status">' + stOpts + '</select></label>' +
          '<label>Prioridade<select id="f-priority">' + prioOpts + '</select></label>' +
          '<label>Responsável<input id="f-assignee" value="' + (task.assignee || "").replace(/"/g, "&quot;") + '" /></label>' +
          '<label>Início<input type="date" id="f-start" value="' + toDateInput(task.start) + '" /></label>' +
          '<label>Prazo<input type="date" id="f-end" value="' + toDateInput(task.end) + '" /></label>' +
          '<label>Progresso (%)<input type="number" min="0" max="100" id="f-progress" value="' + (task.progress || 0) + '" /></label>' +
          '<label>Tags (vírgula)<input id="f-tags" value="' + (task.tags || []).join(", ").replace(/"/g, "&quot;") + '" /></label>' +
        '</div>' +
        '<div class="plan-modal-footer">' +
          '<button class="plan-btn plan-btn-secondary" id="plan-comment" onclick="openPlanTaskComments(\'' + task.id + '\', \'' + (task.title || "").replace(/'/g, "\\'") + '\')">' + (window.GBIcons ? window.GBIcons.html("chat", 14) : "") + '</button>' +
          '<button class="plan-btn plan-btn-secondary" id="plan-cancel" data-i18n="action-cancel">' + (window.gbT ? window.gbT("action-cancel", "Cancel") : "Cancel") + '</button>' +
          '<button class="plan-btn plan-btn-primary" id="plan-save" data-i18n="action-save">' + (window.gbT ? window.gbT("action-save", "Save") : "Save") + '</button>' +
        '</div>' +
      '</div>';
    function close() {
      modal.innerHTML = "";
      const target = opener?.isConnected ? opener : $("#newTaskBtn");
      if (target) target.focus();
    }
    $("#f-title").focus();
    $("#plan-modal-close").onclick = close;
    $("#plan-modal-backdrop").onclick = close;
    $("#plan-cancel").onclick = close;
    $("#plan-save").onclick = function () {
      const patch = {
        title: $("#f-title").value.trim() || task.title,
        status: $("#f-status").value,
        priority: $("#f-priority").value,
        assignee: $("#f-assignee").value.trim(),
        start: $("#f-start").value ? inputToTime($("#f-start").value) : task.start,
        end: $("#f-end").value ? inputToTime($("#f-end").value) : task.end,
        progress: clamp(parseInt($("#f-progress").value, 10) || 0, 0, 100),
        tags: $("#f-tags").value.split(",").map(function (s) { return s.trim(); }).filter(Boolean)
      };
      Store.updateTask(task.id, patch);
      if (window.GBCollab && window.GBCollab.isConnected && window.GBCollab.isConnected()) {
        window.GBCollab.send("plan_update", { content: JSON.stringify(Object.assign({ type: "task", id: task.id }, patch)) });
      }
      syncTaskToBackend(Object.assign({ id: task.id }, patch), "update");
      close();
    };
  }

  function promptNewTask(status) {
    if (Store.loadState !== "ready") return;
    const id = uid();
    const start = today();
    const t = { id: id, title: "Nova tarefa", status: status || "todo", priority: "medium", start, end: addDays(start, 7), progress: 0, assignee: "", tags: [] };
    Store.addTask(t);
    syncTaskToBackend(t, "create");
    openTaskEditor(t);
  }

  function render() {
    const content = $("#plan-content");
    if (!content) return;
    const unavailable = Store.loadState !== "ready";
    ["#newTaskBtn", "#aiAssistBtn", "#importBtn", "#exportBtn", "#planTitle"].forEach(function (selector) {
      const control = $(selector);
      if (control) control.disabled = unavailable;
    });
    const title = $("#planTitle");
    if (title && document.activeElement !== title) title.value = unavailable ? "" : Store.data.title || "";
    const saveStatus = $("#saveStatus");
    if (saveStatus) saveStatus.hidden = unavailable;
    if (unavailable || !Store.data.tasks.length) {
      renderPlanState(content);
    } else if (View.current === "kanban") {
      renderKanban();
    } else if (View.current === "gantt") {
      renderGantt();
    } else {
      renderList();
    }
  }

  function translated(key, fallback) {
    return window.gbT ? window.gbT(key, fallback) : fallback;
  }

  function renderPlanState(content) {
    const state = Store.loadState;
    const description = state === "ready"
      ? translated("plan-empty-title", "This plan has no tasks.")
      : state === "unreadable"
        ? translated("plan-read-error", "Could not read the saved plan. Retry or download the saved file for recovery.")
        : translated("status-loading", "Loading…");
    const panel = el("section", { class: "plan-empty plan-start-state" },
      el("p", { role: "status", "aria-live": "polite" }, description));
    const actions = el("div", { class: "plan-start-actions" });
    function action(key, fallback, primary, onClick) {
      actions.appendChild(el("button", {
        type: "button",
        class: "plan-btn " + (primary ? "plan-btn-primary" : "plan-btn-secondary"),
        onclick: onClick
      }, translated(key, fallback)));
    }

    if (state === "ready") {
      action("plan-new-task", "New task", true, function () { promptNewTask("todo"); });
      action("plan-add-samples", "Add sample tasks", false, function () {
        if (!Store.seed()) return;
        Store.data.tasks.forEach(function (task) { syncTaskToBackend(task, "create"); });
        $("#newTaskBtn")?.focus();
      });
    } else if (state === "unreadable") {
      action("action-retry", "Retry", true, function () {
        Store.load();
        render();
        connectCurrentPlan();
        const target = content.querySelector(".plan-start-actions button") || $("#newTaskBtn");
        if (target) target.focus();
      });
      if (Store.unreadableJson !== null) {
        action("plan-download-recovery", "Download saved file", false, function () {
          downloadPlan(Store.unreadableJson, "plan-recovery.json");
        });
      }
    }
    if (actions.firstChild) panel.appendChild(actions);
    content.textContent = "";
    content.appendChild(panel);
  }

  function connectCurrentPlan() {
    if (Store.loadState !== "ready") return;
    bindPlanCommentsBadge();
    if (isServerPlanId(Store.data.id)) initCollab();
  }

  function initViewTabs() {
    $$(".plan-view-tab").forEach(function (b) {
      b.addEventListener("click", function () {
        View.current = b.dataset.view;
        $$(".plan-view-tab").forEach(function (x) { x.classList.toggle("active", x === b); });
        render();
      });
    });
  }

  function initCollab() {
    if (!window.GBCollab) return;
    const plan = Store.data;
    window.GBCollab.connect({
      app: APP,
      docId: String(plan.id),
      collaboratorsEl: $("#collaborators"),
      onEdit: function (msg) {
        if (Store.data !== plan || !msg || !msg.content) return;
        try {
          const u = JSON.parse(msg.content);
          if (u.type === "task") Store.updateTask(u.id, u);
          else if (u.type === "status") Store.updateTask(u.id, { status: u.status });
        } catch (_) { window.gbLogError ? gbLogError(_, "onEdit") : console.error("onEdit", _); }
      }
    });
  }

  function initAuth() {
    if (window.GBAuthGuard) GBAuthGuard.injectLoginButton($("#gb-auth-button"));
  }

  let planCreation = null;
  async function createServerPlan(plan) {
    try {
      const res = await fetch("/api/plan", {
        method: "POST",
        headers: authHeaders(),
        body: JSON.stringify({ title: plan.title || translated("plan-default-title", "Untitled plan") })
      });
      if (!res.ok) return null;
      const data = await res.json();
      if (!data || !data.ok || !data.plan || !data.plan.id || Store.data !== plan) return null;
      Store.data.id = data.plan.id;
      Store.notify();
      connectCurrentPlan();
      return data.plan.id;
    } catch (e) {
      console.error("plan create failed", e);
      return null;
    }
  }

  function ensureServerPlan() {
    const plan = Store.data;
    if (isServerPlanId(plan.id)) return Promise.resolve(plan.id);
    if (planCreation?.plan === plan) return planCreation.request;
    const creation = { plan, request: null };
    creation.request = createServerPlan(plan).finally(function () {
      if (planCreation === creation) planCreation = null;
    });
    planCreation = creation;
    return creation.request;
  }

  function markSyncFailed(status) {
    const el = document.getElementById("saveStatus");
    if (!el) return;
    const message = window.gbT
      ? window.gbT("plan-status-sync-failed", "Sync failed — kept on this device only")
      : "Sync failed — kept on this device only";
    el.removeAttribute("data-i18n");
    el.textContent = status ? message + " (" + status + ")" : message;
    el.setAttribute("data-state", "error");
  }

  function syncTaskToBackend(task, mode, options) {
    if (Store.loadState !== "ready") return;
    const plan = Store.data;
    if (!isServerPlanId(plan.id)) {
      ensureServerPlan().then(function (id) {
        if (id && Store.data === plan) syncTaskToBackend(task, mode, options);
      });
      return;
    }
    const payload = {
      plan_id: plan.id,
      task_id: task.id,
      title: task.title,
      status: task.status,
      priority: task.priority,
      assignee: task.assignee || null,
      start: task.start || null,
      end: task.end || null,
      tags: task.tags || []
    };
    fetch(mode === "create" ? "/api/plan/task" : "/api/plan/task/update", {
      method: "POST",
      headers: authHeaders(),
      body: JSON.stringify(payload)
    }).then(function (resp) {
      if (Store.data !== plan) return;
      if (!resp.ok) {
        markSyncFailed(resp.status);
        if (options && typeof options.onError === "function") options.onError(resp.status);
        return;
      }
      const el = document.getElementById("saveStatus");
      if (el) {
        el.setAttribute("data-i18n", "plan-status-all-saved");
        el.textContent = window.gbT ? window.gbT("plan-status-all-saved", "All saved") : "All saved";
        el.removeAttribute("data-state");
      }
      if (options && typeof options.onSuccess === "function") options.onSuccess();
    }).catch(function (e) {
      if (Store.data !== plan) return;
      console.error("plan task sync failed", e);
      markSyncFailed(0);
      if (options && typeof options.onError === "function") options.onError(0);
    });
  }

  async function onAiAssist() {
    if (Store.loadState !== "ready") return;
    const plan = Store.data;
    const instruction = (window.GBModal||{prompt:prompt}).prompt("Descreva o que a IA deve planejar (ex: adicionar etapas de QA):");
    if (!instruction) return;
    const aiBtn = $("#aiAssistBtn");
    if (aiBtn) { aiBtn.disabled = true; aiBtn.innerHTML = (window.GBIcons ? window.GBIcons.html("robot", 15) + " " : "") + "..."; }
    const context = JSON.stringify({ title: Store.data.title, tasks: Store.data.tasks });
    try {
      const res = await fetch("/api/plan/ai/assist", {
        method: "POST",
        headers: authHeaders(),
        body: JSON.stringify({ instruction: instruction, context: context })
      });
      const data = await res.json();
      if (Store.data !== plan || Store.loadState !== "ready") return;
      if (data.ok && Array.isArray(data.suggestions) && data.suggestions.length) {
        const start = today();
        const end = addDays(start, 7);
        data.suggestions.forEach(function (s) {
          const id = uid();
          const t = {
            id: id,
            title: s.title || "Nova tarefa",
            status: ["todo", "inprogress", "review", "done"].indexOf(s.status) >= 0 ? s.status : "todo",
            priority: ["low", "medium", "high", "urgent"].indexOf(s.priority) >= 0 ? s.priority : "medium",
            assignee: s.assignee || "",
            start,
            end,
            progress: 0,
            tags: []
          };
          Store.addTask(t);
          syncTaskToBackend(t, "create");
        });
        (window.GBModal||{alert:alert}).alert(data.suggestions.length + " tarefa(s) sugerida(s) adicionada(s).");
      } else {
        (window.GBModal||{alert:alert}).alert("IA: " + (data.error || "sem sugestões"));
      }
    } catch (e) {
      console.error(e);
      (window.GBModal||{alert:alert}).alert("Falha ao chamar a IA.");
    } finally {
      if (aiBtn) { aiBtn.disabled = false; aiBtn.innerHTML = (window.GBIcons ? window.GBIcons.html("robot", 15) + " " : "") + "IA Assist"; }
    }
  }

  function onExport() {
    downloadPlan(JSON.stringify(Store.data, null, 2),
      (Store.data.title || "plan").replace(/\s+/g, "_") + ".json");
  }

  function downloadPlan(data, filename) {
    const blob = new Blob([data], { type: "application/json" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = filename;
    document.body.appendChild(a);
    a.click();
    document.body.removeChild(a);
    URL.revokeObjectURL(url);
  }

  async function onImportFile(e) {
    const file = e.target.files && e.target.files[0];
    if (!file) return;
    try {
      const text = await file.text();
      const parsed = JSON.parse(text);
      if (parsed && Array.isArray(parsed.tasks) && Store.loadState === "ready") {
        Store.data = parsed;
        Store.data.id = DEFAULT_PLAN_ID;
        Store.notify();
        Store.data.tasks.forEach(function (t) { syncTaskToBackend(t, "create"); });
        (window.GBModal||{alert:alert}).alert((window.gbT ? window.gbT("plan-import-success", "Plan imported with {count} task(s).") : "Plan imported with {count} task(s).").replace("{count}", Store.data.tasks.length));
      } else {
        (window.GBModal||{alert:alert}).alert(window.gbT ? window.gbT("plan-invalid-file", "Invalid plan file.") : "Invalid plan file.");
      }
    } catch (err) {
      console.error(err);
      (window.GBModal||{alert:alert}).alert(window.gbT ? window.gbT("plan-invalid-file", "Invalid plan file.") : "Invalid plan file.");
    }
    e.target.value = "";
  }

  function wireToolbar() {
    const title = $("#planTitle");
    if (title) title.addEventListener("change", function () {
      if (Store.loadState !== "ready") return;
      Store.data.title = title.value.trim();
      Store.save();
    });
    const newBtn = $("#newTaskBtn");
    if (newBtn) newBtn.addEventListener("click", function () { promptNewTask("todo"); });

    const aiBtn = $("#aiAssistBtn");
    if (aiBtn) aiBtn.addEventListener("click", function () { onAiAssist(); });

    const expBtn = $("#exportBtn");
    if (expBtn) expBtn.addEventListener("click", function () { onExport(); });

    const impBtn = $("#importBtn");
    if (impBtn) {
      let fileInput = document.getElementById("plan-import-input");
      if (!fileInput) {
        fileInput = document.createElement("input");
        fileInput.type = "file";
        fileInput.id = "plan-import-input";
        fileInput.accept = "application/json";
        fileInput.style.display = "none";
        document.body.appendChild(fileInput);
        fileInput.addEventListener("change", function (ev) { onImportFile(ev); });
      }
      impBtn.addEventListener("click", function () { fileInput.click(); });
    }
  }

  function bindPlanCommentsBadge() {
    const btn = document.getElementById("commentsBtn");
    if (btn && window.GBCollabComments) {
      window.GBCollabComments.bindBadge(btn, {
        resourceType: "plan",
        resourceId: String(Store.data.id),
        includeChildren: true
      });
    }
  }

  Object.assign(app, {
    openTaskEditor,
    inputToTime,
    promptNewTask,
    render,
    initViewTabs,
    initCollab,
    initAuth,
    ensureServerPlan,
    syncTaskToBackend,
    onAiAssist,
    onExport,
    onImportFile,
    wireToolbar,
    bindPlanCommentsBadge,
    connectCurrentPlan,
  });
})(window.__gbPlan);
