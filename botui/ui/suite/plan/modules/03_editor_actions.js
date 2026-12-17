
(function (app) {
  "use strict";
  if (app._modules && app._modules.editor) return;
  const {
    APP, STATUSES, PRIORITIES, isServerPlanId, authHeaders,
    $, $$, uid, today, addDays, clamp, Store, View, renderKanban, renderGantt, renderList,
  } = app;

  function openTaskEditor(task) {
    const modal = $("#plan-modal-container");
    if (!modal) return;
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
    if (modal.dataset) modal.dataset.taskId = task.id;
    function close() {
      modal.innerHTML = "";
      if (modal.removeAttribute) modal.removeAttribute("data-task-id");
    }
    $("#plan-modal-close").onclick = close;
    $("#plan-modal-backdrop").onclick = close;
    $("#plan-cancel").onclick = close;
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
    $("#plan-save").onclick = function () {
      const parseDateInput = function (value, current) {
        if (!value) return current;
        if (current != null && toDateInput(current) === value) return current;
        const parsed = inputToTime(value);
        return parsed == null ? current : parsed;
      };
      const patch = {
        title: $("#f-title").value.trim() || task.title,
        status: $("#f-status").value,
        priority: $("#f-priority").value,
        assignee: $("#f-assignee").value.trim(),
        start: parseDateInput($("#f-start").value, task.start),
        end: parseDateInput($("#f-end").value, task.end),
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
    const id = uid();
    const start = today();
    const t = { id: id, title: "Nova tarefa", status: status || "todo", priority: "medium", start: start, end: addDays(start, 7), progress: 0, assignee: "", tags: [] };
    Store.addTask(t);
    syncTaskToBackend(t, "create");
    openTaskEditor(t);
  }

  function render() {
    if (View.current === "kanban") renderKanban();
    else if (View.current === "gantt") renderGantt();
    else renderList();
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
    if (!window.GBCollab || app._collabInitialized) return;
    app._collabInitialized = true;
    window.GBCollab.connect({
      app: APP,
      docId: String(Store.data.id),
      collaboratorsEl: $("#collaborators"),
      onEdit: function (msg) {
        if (!msg || !msg.content) return;
        try {
          const u = JSON.parse(msg.content);
          if (u.type === "task") Store.updateTask(u.id, u);
          else if (u.type === "status") Store.updateTask(u.id, { status: u.status });
        } catch (_) { window.gbLogError ? gbLogError(_, "onEdit") : console.error("onEdit", _); }
      }
    });
    app._cleanup.push(function () {
      if (typeof window.GBCollab.disconnect === "function") window.GBCollab.disconnect();
      app._collabInitialized = false;
    });
  }

  function initAuth() {
    if (window.GBAuthGuard) GBAuthGuard.injectLoginButton($("#gb-auth-button"));
  }

  let planCreation = null;
  async function createServerPlan() {
    try {
      const res = await fetch("/api/plan", {
        method: "POST",
        headers: authHeaders(),
        body: JSON.stringify({ title: Store.data.title || "Meu Plano" })
      });
      if (!res.ok) {
        Store.serverState = "unavailable";
        return null;
      }
      const data = await res.json();
      if (!data || !data.ok || !data.plan || !data.plan.id) {
        Store.serverState = "unavailable";
        return null;
      }
      Store.data.id = data.plan.id;
      Store.serverState = "ready";
      Store.notify();
      return data.plan.id;
    } catch (e) {
      Store.serverState = "unavailable";
      console.error("plan create failed", e);
      return null;
    }
  }

  function ensureServerPlan() {
    if (isServerPlanId(Store.data.id)) {
      Store.serverState = "ready";
      return Promise.resolve(Store.data.id);
    }
    if (!planCreation) {
      Store.serverState = "checking";
      if (typeof app.renderServerState === "function") app.renderServerState();
      planCreation = createServerPlan().then(function (id) {
        planCreation = null;
        if (typeof app.renderServerState === "function") app.renderServerState();
        return id;
      });
    }
    return planCreation;
  }

  function retryServerConnection() {
    if (Store.loadState !== "ready") return Promise.resolve(null);
    Store.serverState = "checking";
    if (typeof app.renderServerState === "function") app.renderServerState();
    if (isServerPlanId(Store.data.id)) {
      return fetch("/api/plan/" + encodeURIComponent(Store.data.id), { headers: authHeaders() })
        .then(function (res) {
          if (!res || !res.ok) throw new Error("plan-unavailable");
          Store.serverState = "ready";
          if (typeof app.renderServerState === "function") app.renderServerState();
          if (typeof app.handleServerPlanReady === "function") app.handleServerPlanReady(Store.data.id);
          return Store.data.id;
        })
        .catch(function () {
          Store.serverState = "unavailable";
          if (typeof app.renderServerState === "function") app.renderServerState();
          return null;
        });
    }
    return ensureServerPlan().then(function (id) {
      Store.serverState = id ? "ready" : "unavailable";
      if (id && typeof app.handleServerPlanReady === "function") app.handleServerPlanReady(id);
      if (typeof app.renderServerState === "function") app.renderServerState();
      return id;
    });
  }

  const PLAN_SYNC_TIMEOUT_MS = 15000;

  function markAllSaved() {
    const statusEl = $("#saveStatus");
    if (!statusEl) return;
    statusEl.setAttribute("data-i18n", "plan-status-all-saved");
    statusEl.textContent = window.gbT ? window.gbT("plan-status-all-saved", "All saved") : "All saved";
    statusEl.removeAttribute("data-state");
  }

  function markSyncFailed(status) {
    const statusEl = $("#saveStatus");
    if (!statusEl) return;
    const message = window.gbT
      ? window.gbT("plan-status-sync-failed", "Not saved — changes are kept here. Check your connection and try again.")
      : "Not saved — changes are kept here. Check your connection and try again.";
    statusEl.removeAttribute("data-i18n");
    statusEl.textContent = status ? message + " (" + status + ")" : message;
    statusEl.setAttribute("data-state", "error");
    if (!status) {
      Store.serverState = "unavailable";
      if (typeof app.renderServerState === "function") app.renderServerState();
    }
  }

  function taskPayload(planId, task) {
    return {
      plan_id: planId,
      task_id: task.id,
      title: task.title,
      status: task.status,
      priority: task.priority,
      assignee: task.assignee || null,
      start: task.start || null,
      end: task.end || null,
      progress: clamp(parseInt(task.progress, 10) || 0, 0, 100),
      tags: task.tags || []
    };
  }

  function postPlanTask(url, payload, headers) {
    const init = { method: "POST", headers: headers || authHeaders(), body: JSON.stringify(payload) };
    let timer = null;
    let controller = null;
    const stop = function () {
      if (timer !== null && typeof clearTimeout === "function") clearTimeout(timer);
      timer = null;
    };
    if (typeof AbortController !== "undefined" && typeof setTimeout === "function") {
      controller = new AbortController();
      init.signal = controller.signal;
      timer = setTimeout(function () { controller.abort(); }, PLAN_SYNC_TIMEOUT_MS);
    }
    return fetch(url, init).then(function (response) {
      stop();
      if (!response) return Promise.reject(Object.assign(new Error("rejected"), { status: 0 }));
      if (!response.ok) return Promise.reject(Object.assign(new Error("rejected"), { status: response.status }));
      if (typeof response.json !== "function") {
        return Promise.reject(Object.assign(new Error("malformed-response"), { status: response.status }));
      }
      let parsed;
      try {
        parsed = response.json();
      } catch (error) {
        return Promise.reject(Object.assign(new Error("malformed-response"), { status: response.status, cause: error }));
      }
      return Promise.resolve(parsed).then(function (data) {
        return { response: response, data: data };
      }, function (error) {
        return Promise.reject(Object.assign(new Error("malformed-response"), { status: response.status, cause: error }));
      });
    }).catch(function (error) {
      stop();
      if (error && typeof error.status === "number") return Promise.reject(error);
      return Promise.reject(Object.assign(new Error("network"), { status: 0, cause: error }));
    });
  }

  function serverTaskFromResponse(data, mode, task) {
    if (!data || typeof data !== "object" || data.ok !== true) return null;
    const serverTask = data.task;
    if (!serverTask || typeof serverTask !== "object" || Array.isArray(serverTask)) return null;
    if (typeof serverTask.id !== "string" || !serverTask.id.trim()) return null;
    if (mode !== "create" && task && serverTask.id !== task.id) return null;
    return serverTask;
  }

  function rewriteDependency(entry, oldId, newId) {
    if (typeof entry === "string") return entry === oldId ? newId : entry;
    if (!entry || typeof entry !== "object") return entry;
    const copy = Object.assign({}, entry);
    let changed = false;
    ["id", "task_id", "predecessor_id", "depends_on"].forEach(function (key) {
      if (copy[key] === oldId) {
        copy[key] = newId;
        changed = true;
      }
    });
    return changed ? copy : entry;
  }

  function reconcileTaskIdentity(oldId, serverTask) {
    if (!serverTask || typeof serverTask !== "object") return null;
    const serverId = typeof serverTask.id === "string" ? serverTask.id : "";
    if (!serverId.trim() || !Store.data || !Array.isArray(Store.data.tasks)) return null;
    const tasks = Store.data.tasks;
    let index = oldId ? tasks.findIndex(function (task) { return task.id === oldId; }) : -1;
    if (index < 0) index = tasks.findIndex(function (task) { return task.id === serverId; });
    const previous = index >= 0 ? tasks[index] : {};
    const next = Object.assign({}, previous, serverTask);
    next.id = serverId;
    if (Array.isArray(serverTask.depends)) next.depends = serverTask.depends.slice();
    else if (Array.isArray(serverTask.depends_on) && serverTask.depends_on.length) next.depends = serverTask.depends_on.slice();
    else if (!Array.isArray(next.depends)) next.depends = [];
    if (index >= 0) tasks[index] = next;
    else tasks.push(next);
    const renamed = Boolean(oldId && oldId !== serverId);
    if (renamed) {
      tasks.forEach(function (task) {
        if (Array.isArray(task.depends)) {
          task.depends = task.depends.map(function (entry) { return rewriteDependency(entry, oldId, serverId); });
        }
      });
    }
    Store.notify();
    if (renamed && typeof app.renameTaskIdentity === "function") app.renameTaskIdentity(oldId, serverId);
    if (renamed && window.GBCollab && window.GBCollab.isConnected && window.GBCollab.isConnected()) {
      window.GBCollab.send("plan_update", { content: JSON.stringify(Object.assign({ type: "task" }, next)) });
    }
    return next;
  }

  function syncTaskToBackend(task, mode, options) {
    const opts = options || {};
    if (!isServerPlanId(Store.data.id)) {
      return ensureServerPlan().then(function (id) {
        if (!id) {
          markSyncFailed(0);
          if (typeof opts.onError === "function") opts.onError(0);
          return null;
        }
        return syncTaskToBackend(task, mode, options);
      }).catch(function (error) {
        console.error("plan task sync failed", error);
        markSyncFailed(0);
        if (typeof opts.onError === "function") opts.onError(0, error);
        return null;
      });
    }
    const url = mode === "create" ? "/api/plan/task" : "/api/plan/task/update";
    return postPlanTask(url, taskPayload(Store.data.id, task), authHeaders()).then(function (result) {
      const serverTask = serverTaskFromResponse(result.data, mode, task);
      if (!serverTask) {
        throw Object.assign(new Error("application-refused"), { status: result.response.status });
      }
      const reconciled = reconcileTaskIdentity(task.id, serverTask);
      if (!reconciled) {
        throw Object.assign(new Error("malformed-response"), { status: result.response.status });
      }
      markAllSaved();
      if (typeof opts.onSuccess === "function") opts.onSuccess(reconciled);
      return reconciled;
    }).catch(function (error) {
      const status = error && typeof error.status === "number" ? error.status : 0;
      console.error("plan task sync failed", error);
      markSyncFailed(status);
      if (typeof opts.onError === "function") opts.onError(status, error);
      return null;
    });
  }

  async function onAiAssist() {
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
            start: start,
            end: end,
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
    const data = JSON.stringify(Store.data, null, 2);
    const blob = new Blob([data], { type: "application/json" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = (Store.data.title || "plan").replace(/\s+/g, "_") + ".json";
    document.body.appendChild(a);
    a.click();
    document.body.removeChild(a);
    URL.revokeObjectURL(url);
  }

  function wireToolbar() {
    const aiBtn = $("#aiAssistBtn");
    if (aiBtn && aiBtn.getAttribute("data-plan-wired") !== "1") {
      aiBtn.setAttribute("data-plan-wired", "1");
      aiBtn.addEventListener("click", function () { onAiAssist(); });
    }

    const expBtn = $("#exportBtn");
    if (expBtn && expBtn.getAttribute("data-plan-wired") !== "1") {
      expBtn.setAttribute("data-plan-wired", "1");
      expBtn.addEventListener("click", function () { onExport(); });
    }

    const impBtn = $("#importBtn");
    if (impBtn && impBtn.getAttribute("data-plan-wired") !== "1") {
      impBtn.setAttribute("data-plan-wired", "1");
      let fileInput = $("#plan-import-input");
      if (!fileInput) {
        fileInput = document.createElement("input");
        fileInput.type = "file";
        fileInput.id = "plan-import-input";
        fileInput.accept = "application/json";
        fileInput.style.display = "none";
        (app.root || document.body).appendChild(fileInput);
        fileInput.addEventListener("change", function (ev) { app.onImportFile(ev); });
      }
      impBtn.addEventListener("click", function () { fileInput.click(); });
    }
  }

  function bindPlanCommentsBadge() {
    const btn = $("#commentsBtn");
    if (btn && window.GBCollabComments) {
      window.GBCollabComments.bindBadge(btn, {
        resourceType: "plan",
        resourceId: String(Store.data.id),
        includeChildren: true
      });
    }
  }

  app._modules.editor = true;
  Object.assign(app, {
    openTaskEditor,
    promptNewTask,
    render,
    initViewTabs,
    initCollab,
    initAuth,
    ensureServerPlan,
    retryServerConnection,
    syncTaskToBackend,
    taskPayload,
    postPlanTask,
    serverTaskFromResponse,
    reconcileTaskIdentity,
    markAllSaved,
    markSyncFailed,
    onAiAssist,
    onExport,
    wireToolbar,
    bindPlanCommentsBadge,
  });
})(window.__gbPlan);
