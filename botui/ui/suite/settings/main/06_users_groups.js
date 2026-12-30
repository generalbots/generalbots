/* The directory /list routes return HTMX rows. The Settings workspace uses
   the scoped JSON collections and sends the create routes HTML form data. */
(function (window) {
  "use strict";
  const S = window.__GBSettingsMain;
  const byId = id => document.getElementById("window-settings")?.querySelector("#" + id)
    || document.getElementById(id);
  const t = (key, fallback) => window.gbT?.(key, fallback) || fallback;
  const encode = encodeURIComponent;
  const editLabel = () => t("admin-action-edit", "Edit");
  const deleteLabel = () => t("admin-action-delete", "Delete");
  const statusLabel = row => row.is_active
    ? t("admin-status-active", "Active") : t("admin-status-inactive", "Inactive");

  function add(parent, tag, text, className) {
    const node = document.createElement(tag);
    if (className) node.className = className;
    if (text != null) node.textContent = text;
    parent.append(node);
    return node;
  }
  function button(parent, text, handler, style = "btn-secondary btn-sm") {
    const node = add(parent, "button", text, style);
    node.type = "button";
    node.onclick = handler;
    return node;
  }
  function message(error, fallback) {
    if (error.status === 403) return t("admin-workspace-denied", "Administrator access required for this organization.");
    if (error.status === 401) return t("admin-workspace-sign-in", "Sign in again to continue.");
    if (error.status === 409) return t("admin-workspace-conflict", "This entry already exists. Check the details.");
    return fallback || t("admin-workspace-error", "The directory request failed. Try again.");
  }
  function csrfTokenFromCookie(cookie) {
    const match = String(cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
    if (!match) return null;
    try { return decodeURIComponent(match[1]); }
    catch (error) { return null; }
  }
  async function request(path, method = "GET", data) {
    const headers = { Accept: "application/json" };
    const opts = { method, credentials: "same-origin", headers };
    if (method !== "GET") {
      headers.Prefer = "return=minimal";
      const csrf = csrfTokenFromCookie(document.cookie);
      if (csrf !== null) headers["X-CSRF-Token"] = csrf;
      if (data instanceof URLSearchParams) opts.body = data;
      else if (data) {
        headers["Content-Type"] = "application/json";
        opts.body = JSON.stringify(data);
      }
    }
    const run = window.GBSession?.fetch?.bind(window.GBSession) || window.fetch.bind(window);
    const response = await run(S.apiUrl(path), opts);
    if (response.redirected || !response.ok) throw Object.assign(new Error(), { status: response.status });
    if (data instanceof URLSearchParams || method === "DELETE") return;
    return response.json();
  }

  function directory(kind, list, params, render, empty) {
    let page = 1, version = 0;
    const pager = list.nextElementSibling || add(list.parentElement, "div", null, "ad-pager");
    const count = add(pager, "span", "", "ad-count");
    count.setAttribute("role", "status");
    count.setAttribute("aria-live", "polite");
    const prev = button(pager, t("action-previous", "Previous"), () => load(page - 1));
    const next = button(pager, t("action-next", "Next"), () => load(page + 1));
    button(pager, t("action-refresh", "Refresh"), () => load(page));
    async function load(number = page) {
      const turn = ++version;
      page = Math.max(1, number);
      prev.disabled = next.disabled = true;
      count.textContent = t("admin-loading", "Loading…");
      list.replaceChildren();
      list.setAttribute("aria-busy", "true");
      const query = new URLSearchParams({ page });
      for (const [key, value] of Object.entries(params())) {
        if (value) query.set(key, value);
      }
      try {
        const data = await request("/workspace/" + kind + "?" + query);
        if (!list.isConnected || turn !== version) return;
        const { total, per_page: size, rows } = data;
        if (!Array.isArray(rows) || !Number.isInteger(total) || !Number.isInteger(size) || size < 1) throw new Error();
        if (!rows.length && page > 1) return load(Math.ceil(total / size));
        const start = (page - 1) * size;
        if (rows.length) render(list, rows);
        else add(list, "p", empty, "ad-empty");
        count.textContent = total ? (start + 1) + "–" + (start + rows.length) + " / " + total : "0";
        prev.disabled = page <= 1;
        next.disabled = start + rows.length >= total;
      } catch (error) {
        if (turn !== version) return;
        count.textContent = "";
        const notice = add(list, "p", message(error), "ad-empty");
        notice.setAttribute("role", "alert");
        notice.setAttribute("aria-live", "assertive");
        button(notice, t("action-retry", "Retry"), () => load(page));
      } finally {
        if (turn === version) list.setAttribute("aria-busy", "false");
      }
    }
    return { load, invalidate() { version++; } };
  }

  function confirmAction(question, action) {
    const dialog = byId("gb-confirm-dialog");
    if (!dialog || dialog.open) return;
    byId("gb-confirm-message").textContent = question;
    byId("gb-confirm-cancel").onclick = () => dialog.close();
    const ok = byId("gb-confirm-accept");
    ok.onclick = async () => {
      ok.disabled = true;
      dialog.close();
      try { await action(); }
      catch (error) { S.showToast(message(error), "error"); }
      finally { ok.disabled = false; }
    };
    dialog.showModal();
  }

  function bindCreate(kind, onSaved) {
    const singular = kind === "users" ? "user" : "group";
    const btn = byId("add-" + singular + "-btn");
    if (!btn) return;
    btn.onclick = () => {
      const form = byId("add-" + singular + "-form");
      if (!form) return S.showToast(t("app-service-unavailable", "Service unavailable"), "error");
      const dialog = form.closest("dialog");
      const submit = form.querySelector('[type="submit"]');
      if (submit.disabled || dialog.open) return;
      const notice = byId("add-" + singular + "-status");
      form.reset();
      notice.textContent = "";
      dialog.onclose = () => form.reset();
      form.onsubmit = async event => {
        event.preventDefault();
        if (submit.disabled) return;
        const data = new URLSearchParams(new FormData(form));
        submit.disabled = true;
        notice.textContent = t("admin-creating", "Creating…");
        try {
          await request("/" + kind + "/create", "POST", data);
          dialog.close();
          S.showToast(kind === "users" ? t("admin-user-created", "User created and added to organization")
            : t("admin-group-created", "Group created successfully"), "success");
          onSaved();
        } catch (error) {
          notice.textContent = message(error, kind === "users" ? t("admin-failed-create-user", "Failed to create user.")
            : t("admin-failed-create-group", "Failed to create group."));
        } finally { submit.disabled = false; }
      };
      dialog.showModal();
    };
  }

  function editor(title, fields, save, success, hint) {
    const dialog = byId("ad-editor");
    if (dialog.open) return;
    const form = dialog.querySelector("form");
    const inputs = form.querySelector(".ad-fields");
    const notice = form.querySelector('[role="status"]');
    const submit = form.querySelector('[type="submit"]');
    if (submit.disabled) return;
    byId("ad-editor-title").textContent = title;
    notice.textContent = "";
    inputs.replaceChildren();
    if (hint) add(inputs, "p", hint);
    fields.forEach(([key, label, value, required]) => {
      const item = add(inputs, "label", label);
      const input = add(item, "input");
      input.name = key;
      input.value = value || "";
      input.required = !!required;
      if (required) input.pattern = ".*\\S.*";
    });
    form.onsubmit = async event => {
      event.preventDefault();
      if (submit.disabled) return;
      submit.disabled = true;
      const values = Object.fromEntries([...new FormData(form)].map(([key, value]) => [key, value.trim()]));
      try {
        await save(values);
        dialog.close();
        S.showToast(success, "success");
      } catch (error) { notice.textContent = message(error); }
      finally { submit.disabled = false; }
    };
    dialog.showModal();
  }

  let users, rows = [];
  function initUserManagement() {
    const list = byId("users-list");
    if (!list || list.dataset.bound) return;
    list.dataset.bound = "1";
    const search = byId("user-search");
    const role = byId("ad-role");
    const status = byId("ad-status");
    users = directory("users", list,
      () => ({ q: search.value.trim(), role: role?.value || "", status: status?.value || "" }),
      renderUsers, t("admin-no-users", "No users found"));
    search.oninput = S.debounce(() => users.load(1), 220);
    for (const select of [role, status]) if (select) select.onchange = () => users.load(1);
    bindCreate("users", () => {
      for (const field of [role, status, search]) if (field) field.value = "";
      users.load(1);
    });
    const chat = byId("ad-chat");
    if (!chat) return;
    chat.hidden = !window.GBEntityChat?.open;
    chat.onclick = () => window.GBEntityChat.open({ type: "app", id: "admin", name: t("nav-admin", "Admin") });
  }

  function renderUsers(list, records) {
    rows = records;
    const table = add(list, "table", null, "ad-table");
    const header = add(add(table, "thead"), "tr");
    [t("admin-col-user", "User"), t("label-role", "Role"), t("admin-col-status", "Status"),
      t("admin-col-actions", "Actions")].forEach(label => { add(header, "th", label).scope = "col"; });
    const body = add(table, "tbody");
    for (const user of records) {
      const row = add(body, "tr");
      const profile = add(add(row, "td"), "div", null, "ad-person");
      add(profile, "span", S.getInitials(user.username.trim().replace(/\s+/g," ")), "ad-avatar").ariaHidden = "true";
      const person = add(profile, "div");
      add(person, "strong", user.username);
      add(person, "small", user.email);
      add(row, "td", user.is_admin ? t("nav-admin", "Admin") : t("start-menu-user", "User"));
      add(add(row, "td"), "span", statusLabel(user), user.is_active ? "ad-active" : "ad-inactive");
      const actions = add(add(row, "td"), "div", null, "ad-actions");
      button(actions, editLabel(), () => editUser(user.id));
      if (user.id !== S.adminActorId) {
        button(actions, deleteLabel(), () => deleteUser(user.id), "btn-secondary btn-sm ad-danger");
      }
    }
  }
  function editUser(id) {
    const user = rows.find(row => row.id === id);
    if (!user) return;
    editor(t("admin-users-edit", "Edit User"), [["username", t("dashboards-username", "Username"), user.username, true]],
      async data => { await request("/users/" + encode(id) + "/update", "PUT", data); users.load(); },
      t("admin-users-saved", "User saved successfully"), user.email);
  }
  function deleteUser(id) {
    const user = rows.find(row => row.id === id);
    if (!user || id === S.adminActorId) return;
    confirmAction(t("admin-confirm-delete-user", "Delete this user?") + " " + user.email, async () => {
      await request("/users/" + encode(id) + "/delete", "DELETE");
      S.showToast(t("admin-user-deleted", "User deleted"), "success");
      users.load();
    });
  }
  S._ugCommon = { t, byId, button, request, confirmAction, editor, directory, bindCreate, add,
    editLabel, deleteLabel, message };
  S.initUserManagement = initUserManagement;
  S.loadUsers = () => users?.load(1);
  S.editUser = editUser;
  S.deleteUser = deleteUser;
  function handleLogout() {
    var options = { method: "POST", credentials: "same-origin" };
    var leave = function () {
      localStorage.removeItem("gb-access-token");
      localStorage.removeItem("gb-refresh-token");
      localStorage.removeItem("gb-token-expires");
      localStorage.removeItem("gb-user-data");
      window.location.href = window.GB_LOGIN_URL || "/login";
    };
    // Always call the endpoint (a cookie-only session has no token) and only
    // navigate once the clearing Set-Cookie has been received.
    try {
      fetch(S.API_ENDPOINTS.LOGOUT, options)
        .catch(function (err) {
          console.debug("[gb-settings] Server logout request failed:", err);
        })
        .then(leave);
    } catch (err) {
      console.debug("[gb-settings] Server logout request failed:", err);
      leave();
    }
  }
  S.handleLogout = handleLogout;
})(window);
