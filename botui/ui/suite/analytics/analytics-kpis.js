"use strict";

(function (window, document) {
  const view = window.GBAnalyticsKpiView;
  if (!view) return;
  if (window.GBAnalyticsKpis) {
    window.GBAnalyticsKpis.mount();
    return;
  }

  const endpoint = "/api/ui/analytics/kpis";
  const states = new WeakMap();
  let timeZoneList = 0;
  const statusMessages = {
    loading: ["status-loading", "Loading…"],
    unavailable: ["analytics-kpi-unavailable", "The source is unavailable. Refresh to try again."],
    forbidden: ["analytics-kpi-forbidden", "Personal KPIs are unavailable for the current workspace or account."],
    conflict: ["analytics-kpi-conflict", "The board changed in another window. Review the refreshed cards before saving again."],
    invalid: ["analytics-kpi-invalid", "Check the metric choices, name, time zone and target."],
    limit: ["analytics-kpi-limit", "You can save up to 12 KPIs."],
    saved: ["analytics-kpi-updated", "Personal KPIs updated."],
    empty: ["analytics-kpi-empty", "Create a KPI to track the same definition over time."],
  };

  function setStatus(state, message) {
    state.message = message;
    state.status.textContent = message ? view.t(...statusMessages[message]) : "";
  }

  function setBusy(state, busy) {
    state.busy = busy;
    state.host.querySelector("[data-kpi-action=new]").disabled = busy || !state.board;
    state.form.querySelector("[data-kpi-save]").disabled = busy || !state.board;
  }

  async function request(suffix = "", method = "GET", data, signal) {
    const headers = { Accept: "application/json" };
    if (data) headers["Content-Type"] = "application/json";
    const response = await fetch(endpoint + suffix, {
      method, cache: "no-store", credentials: "same-origin", headers, signal,
      body: data ? JSON.stringify(data) : undefined,
    });
    if (!response.ok) throw Object.assign(new Error("KPI request failed"), { status: response.status });
    return response.json();
  }

  function editorInput(form) {
    const { numerator, denominator, team, days, timezone } = form.elements;
    return {
      numerator: numerator.value, denominator: denominator.value, team_id: team.value || null,
      days: Number(days.value), timezone: timezone.value.trim(),
    };
  }

  function invalidatePreview(state) {
    state.previewRequest?.abort();
    state.previewRequest = null;
    state.latestPreview = null;
    state.preview.replaceChildren();
  }

  function cancelEditor(state, focus = false) {
    const source = state.source;
    state.form.hidden = true;
    state.editing = null;
    state.draftId = null;
    state.source = null;
    invalidatePreview(state);
    if (focus) restoreFocus(state, source);
  }

  function clearBoard(state) {
    state.operation?.abort();
    state.operation = null;
    state.board = null;
    cancelEditor(state);
    setBusy(state, false);
    render(state);
  }

  function restoreFocus(state, target) {
    const element = target && state.host.querySelector(`[data-kpi-card="${target.id}"] [data-kpi-action="${target.action}"]`);
    const card = target && state.host.querySelector(`[data-kpi-card="${target.id}"]`);
    if (element && !element.disabled) element.focus();
    else if (card) card.querySelector("[data-kpi-action=edit]")?.focus();
    else state.host.querySelector("[data-kpi-action=new]").focus();
  }

  function render(state) {
    const open = new Set(Array.from(state.host.querySelectorAll("[data-kpi-trace][open]"),
      (trace) => trace.closest("[data-kpi-card]").dataset.kpiCard));
    const allCards = state.board?.cards || [];
    const teams = state.board?.teams || [];
    const pinned = allCards.filter((entry) => entry.definition.pinned);
    function card(entry, index) {
      const { team_id: teamId } = entry.definition.input;
      const team = !teamId ? view.t("analytics-kpi-all-teams", "All teams") :
        teams.find((row) => row.id === teamId)?.name || view.t("analytics-kpi-team-unavailable", "Unavailable team");
      return view.card(entry, team, { first: index === 0, last: index === pinned.length - 1, open: open.has(entry.definition.id) });
    }
    state.cards.replaceChildren(...pinned.map(card));
    state.saved.replaceChildren(...allCards.filter((entry) => !entry.definition.pinned).map(card));
    state.unpinned.hidden = !state.saved.childElementCount;
    if (!state.form.hidden) view.fillChoices(state.form, teams, editorInput(state.form));
  }

  function adopt(state, board) {
    if (state.board && state.board.scope !== board.scope) cancelEditor(state);
    state.board = board;
    render(state);
  }

  function failed(state, error) {
    if (error.status === 401 || error.status === 403) {
      clearBoard(state);
      setStatus(state, "forbidden");
      return;
    }
    if (error.status === 422) {
      setStatus(state, "invalid");
      return;
    }
    if (state.board) {
      state.board.cards = state.board.cards.map((card) => ({ ...card, sample: { status: "source_unavailable" } }));
      render(state);
    }
    setStatus(state, "unavailable");
  }

  async function refresh(state, afterConflict = false) {
    if (state.busy) return;
    invalidatePreview(state);
    const controller = new AbortController();
    state.operation = controller;
    setBusy(state, true);
    setStatus(state, "loading");
    try {
      const board = await request("", "GET", null, controller.signal);
      if (state.operation !== controller || !state.host.isConnected) return;
      adopt(state, board);
      setStatus(state, afterConflict ? "conflict" : board.cards.length ? null : "empty");
    } catch (error) {
      if (state.operation === controller) failed(state, error);
    } finally {
      if (state.operation === controller) {
        state.operation = null;
        setBusy(state, false);
      }
    }
  }

  async function save(state, cards, focus, closeEditor = false) {
    if (!state.board || state.busy) return;
    if (cards.length > 12) {
      setStatus(state, "limit");
      return;
    }
    invalidatePreview(state);
    const { scope, revision } = state.board;
    const controller = new AbortController();
    state.operation = controller;
    setBusy(state, true);
    let conflict = false;
    try {
      const board = await request("", "PUT", { scope, revision, cards }, controller.signal);
      if (state.operation !== controller || !state.host.isConnected) return;
      if (closeEditor) cancelEditor(state);
      adopt(state, board);
      if (focus?.action === "pin" && !state.unpinned.hidden) state.unpinned.open = true;
      setStatus(state, "saved");
    } catch (error) {
      if (state.operation !== controller) return;
      conflict = error.status === 409;
      if (!conflict) failed(state, error);
    } finally {
      if (state.operation === controller) {
        state.operation = null;
        setBusy(state, false);
      }
    }
    if (conflict) await refresh(state, true);
    if ((conflict || !closeEditor || state.form.hidden) && state.host.isConnected) restoreFocus(state, focus);
  }

  async function preview(state) {
    if (!state.form.elements.timezone.reportValidity() || state.busy || !state.board) return;
    invalidatePreview(state);
    const controller = new AbortController();
    state.previewRequest = controller;
    const input = editorInput(state.form);
    state.preview.textContent = view.t("status-loading", "Loading…");
    try {
      const sample = await request("/preview", "POST", { scope: state.board.scope, input }, controller.signal);
      if (state.previewRequest !== controller || !state.host.isConnected) return;
      state.latestPreview = { sample, input };
      view.renderSample(state.preview, sample, input);
    } catch (error) {
      if (state.previewRequest === controller) {
        state.preview.replaceChildren();
        failed(state, error);
      }
    }
  }

  function openEditor(state, definition, action) {
    const localZone = Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC";
    const input = definition?.input || { numerator: "tickets.resolved", denominator: "tickets.total", team_id: null, days: 7, timezone: localZone };
    state.editing = action === "edit" ? definition : null;
    state.draftId = state.editing?.id || null;
    state.source = definition ? { id: definition.id, action } : null;
    const copy = action === "duplicate";
    const { name, days, timezone, target } = state.form.elements;
    name.value = definition?.name || "";
    days.value = String(input.days);
    timezone.value = input.timezone;
    target.value = definition?.target ?? "";
    view.fillChoices(state.form, state.board.teams, input);
    invalidatePreview(state);
    state.form.hidden = false;
    name.focus();
    if (copy) name.select();
  }

  function saveEditor(state) {
    if (!state.board || state.busy) return;
    const old = state.editing;
    const cards = state.board.cards.map((entry) => entry.definition);
    const index = cards.findIndex((card) => card.id === state.draftId);
    if (old && (index === -1 || JSON.stringify(cards[index]) !== JSON.stringify(old))) {
      setStatus(state, "conflict");
      return;
    }
    const { name, target } = state.form.elements;
    state.draftId ||= newId();
    const definition = {
      id: state.draftId, name: name.value.trim(), pinned: old?.pinned ?? true,
      target: target.value === "" ? null : Number(target.value), input: editorInput(state.form),
    };
    if (index !== -1) cards[index] = definition;
    else cards.push(definition);
    void save(state, cards, { id: definition.id, action: "edit" }, true);
  }

  function newId() {
    if (window.crypto.randomUUID) return window.crypto.randomUUID();
    const bytes = window.crypto.getRandomValues(new Uint8Array(16));
    bytes[6] = (bytes[6] & 15) | 64;
    bytes[8] = (bytes[8] & 63) | 128;
    const hex = Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
    return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20)}`;
  }

  function changeCard(state, id, action) {
    if (!state.board || state.busy) return;
    const cards = state.board.cards.map((entry) => entry.definition);
    const index = cards.findIndex((card) => card.id === id);
    const card = cards[index];
    if (!card) return;
    if (action === "edit" || action === "duplicate") return openEditor(state, card, action);
    if (action === "pin" || action === "unpin") {
      cards[index] = { ...card, pinned: action === "pin" };
      return void save(state, cards, { id, action: action === "pin" ? "unpin" : "pin" });
    }
    const pinned = cards.filter((entry) => entry.pinned);
    const position = pinned.findIndex((entry) => entry.id === id);
    const adjacent = pinned[position + (action === "up" ? -1 : 1)];
    if (position < 0 || !adjacent) return;
    const other = cards.indexOf(adjacent);
    [cards[index], cards[other]] = [cards[other], cards[index]];
    void save(state, cards, { id, action });
  }

  function addTimeZones(form) {
    const zones = ["UTC", ...(Intl.supportedValuesOf?.("timeZone") || [])];
    const list = document.createElement("datalist");
    list.id = `analytics-kpi-time-zones-${++timeZoneList}`;
    list.replaceChildren(...zones.map((zone) => new Option(zone, zone)));
    form.append(list);
    form.elements.timezone.setAttribute("list", list.id);
  }

  function mount() {
    if (!window.GBSecurity?.initialized) return;
    document.querySelectorAll("[data-analytics-kpis-slot]").forEach(view.install);
    document.querySelectorAll("[data-analytics-kpis]").forEach((host) => {
      if (states.has(host)) return;
      const state = {
        host, status: host.querySelector("[data-kpi-status]"), form: host.querySelector("[data-kpi-form]"),
        preview: host.querySelector("[data-kpi-preview]"), cards: host.querySelector("[data-kpi-cards]"),
        unpinned: host.querySelector("[data-kpi-unpinned]"), saved: host.querySelector("[data-kpi-saved-cards]"),
      };
      states.set(host, state);
      addTimeZones(state.form);
      host.addEventListener("click", (event) => {
        const button = event.target.closest("[data-kpi-action]");
        if (!button) return;
        const action = button.dataset.kpiAction;
        if (action === "new" && state.board) openEditor(state, null, action);
        else if (action === "refresh") void refresh(state);
        else if (action === "preview") void preview(state);
        else if (action === "cancel") cancelEditor(state, true);
        else changeCard(state, button.closest("[data-kpi-card]")?.dataset.kpiCard, action);
      });
      state.form.addEventListener("input", () => invalidatePreview(state));
      state.form.addEventListener("submit", (event) => { event.preventDefault(); saveEditor(state); });
      host.closest("[data-gb-app=analytics]")?.querySelector("[data-analytics-refresh]")
        ?.addEventListener("click", () => void refresh(state));
      void refresh(state);
    });
  }

  function forEachMounted(action) {
    for (const host of document.querySelectorAll("[data-analytics-kpis]")) {
      const state = states.get(host);
      if (state) action(state);
    }
  }

  window.addEventListener("i18n:localeChanged", () => forEachMounted((state) => {
    setStatus(state, state.message);
    render(state);
    const reading = state.latestPreview;
    if (reading) view.renderSample(state.preview, reading.sample, reading.input);
  }));
  for (const event of ["gb:auth:logout", "gb:auth:expired"]) {
    window.addEventListener(event, () => forEachMounted((state) => {
      clearBoard(state);
      setStatus(state, "forbidden");
    }));
  }
  window.addEventListener("gb:auth:login", () => forEachMounted((state) => {
    clearBoard(state);
    void refresh(state);
  }));
  document.addEventListener("htmx:afterSwap", mount);
  window.GBAnalyticsKpis = { mount };
  mount();
})(window, document);
