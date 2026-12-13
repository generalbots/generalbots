"use strict";

window.GBMailDrafts = (function () {
  const endpoint = "/api/email/draft/auto";
  let current;

  function fields(form) {
    const data = {};
    for (const key of ["to", "cc", "bcc", "subject"]) data[key] = form.elements[key].value;
    data.body_html = form.querySelector("#compose-body").innerHTML;
    return data;
  }

  function snapshot(form) {
    return JSON.stringify([fields(form), pendingAttachments().map(f => [f.name, f.size, f.lastModified])]);
  }

  function resetFiles(form, files) {
    window.__mailPendingAttachments = [];
    form.querySelector("#compose-attachments").replaceChildren();
    appendMailFiles(files);
  }

  function allowClose() {
    if (!current || !current.form.isConnected) return true;
    if (current.busy) return false;
    return current.saved === snapshot(current.form) ||
      window.confirm(mailT("confirm-discard-changes", "You have unsaved changes. Are you sure you want to discard them?"));
  }

  function failure() {
    mailStatus(mailT("gb-state-error-desc", "The request failed. Check your connection and try again."), "error");
  }

  async function request(url, options) {
    const response = await mailFetch(url, { cache: "no-store", ...options });
    if (!response.ok) throw new Error(String(response.status));
    return response.json();
  }

  async function list(state) {
    const account = state.account.value;
    const generation = ++state.generation;
    const select = state.select;
    select.replaceChildren(new Option(mailT("mail-drafts", "Drafts"), ""));
    select.disabled = true;
    if (!account) return;
    try {
      const rows = await request(endpoint + "?account_id=" + encodeURIComponent(account));
      if (state !== current || generation !== state.generation) return;
      for (const item of rows) {
        const label = item.subject || item.to || new Date(item.updated_at).toLocaleString();
        select.add(new Option(label, item.id));
      }
      select.value = state.id || "";
      select.disabled = !rows.length || state.busy;
    } catch (_) {
      if (state === current && generation === state.generation) failure();
    }
  }

  function lock(state, busy) {
    state.busy = busy;
    state.form.inert = busy;
    state.select.disabled = busy || state.select.options.length < 2;
  }

  async function load(state) {
    const { form, select, account } = state;
    const id = select.value;
    select.value = state.id || "";
    if (!id || id === state.id || !allowClose()) return;
    lock(state, true);
    try {
      const row = await request(endpoint + "?" + new URLSearchParams({ account_id: account.value, draft_id: id }));
      if (state !== current || !form.isConnected) return;
      const clean = window.GBMailSanitize.draftHtml(row.body_html || "");
      const files = (row.attachments || []).map(item => {
        const bytes = Uint8Array.from(atob(item.content_base64), c => c.charCodeAt(0));
        return new File([bytes], item.filename, { type: item.mime });
      });
      for (const key of ["to", "cc", "bcc", "subject"]) form.elements[key].value = row[key] || "";
      form.querySelectorAll(".cc-bcc").forEach(el => { el.style.display = row.cc || row.bcc ? "flex" : "none"; });
      form.querySelector("#compose-body").innerHTML = clean;
      form.querySelector("#compose-in-reply-to").value = "";
      resetFiles(form, files);
      state.id = select.value = row.id;
      state.version = row.updated_at;
      state.saved = snapshot(form);
      form.querySelector("#compose-status").textContent = "";
    } catch (_) {
      if (state === current) failure();
    } finally { lock(state, false); }
  }

  async function save() {
    const state = current;
    if (!state || state.busy) return;
    const { form, account } = state;
    if (!account.value) return mailStatus(mailT("mail-ui-no-account", "No mail account is selected."), "error");
    const saved = snapshot(form);
    lock(state, true);
    try {
      const data = fields(form);
      data.account_id = account.value;
      data.draft_id = state.id;
      data.updated_at = state.version;
      data.body_html = window.GBMailSanitize.draftHtml(data.body_html);
      data.attachments = await pendingAttachmentPayload();
      const row = await request(endpoint, {
        method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(data)
      });
      if (state !== current || !form.isConnected) return;
      if (!row.id || !row.updated_at) throw new Error("Invalid draft response");
      state.id = row.id;
      state.version = row.updated_at;
      state.saved = saved;
      mailStatus(mailT("migration-draft-saved", "Draft saved on the server."), "success");
      list(state);
    } catch (_) {
      if (state === current) failure();
    } finally { lock(state, false); }
  }

  function start(form, modal) {
    const account = form.elements.account_id;
    let select = form.querySelector("#compose-drafts");
    if (!select) {
      select = document.createElement("select");
      select.id = "compose-drafts";
      select.className = "compose-input";
      select.setAttribute("aria-label", mailT("mail-drafts", "Drafts"));
      account.after(select);
    }
    resetFiles(form, []);
    const state = current = { form, account, select, saved: snapshot(form), generation: 0 };
    select.onchange = () => load(state);
    account.onchange = () => {
      state.id = state.version = undefined;
      state.saved = null;
      list(state);
    };
    const app = (modal.closest('[id^="window-body-"]') || document).querySelector('[data-gb-app="mail"]');
    if (app) app.gbBeforeClose = () => !modal.open || allowClose();
    modal.oncancel = event => { if (!allowClose()) event.preventDefault(); };
    loadMailAccounts().then(() => {
      if (state !== current) return;
      renderComposeAccounts();
      list(state);
    });
  }

  return { start, save, allowClose };
})();

function saveDraft() {
  return window.GBMailDrafts.save();
}
