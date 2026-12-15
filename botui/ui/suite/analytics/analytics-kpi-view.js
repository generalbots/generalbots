"use strict";

(function (window, document) {
  if (window.GBAnalyticsKpiView) return;

  const metrics = {
    "tickets.resolved": ["analytics-kpi-resolved", "Resolved or closed tickets"],
    "tickets.ai_origin": ["analytics-kpi-ai-origin", "Tickets created by AI"],
    "tickets.total": ["analytics-kpi-total", "All tickets created"],
  };
  const messages = {
    incompatible: ["analytics-kpi-incompatible", "Choose a ticket subset as numerator and all tickets as denominator."],
    invalid_period: ["analytics-kpi-invalid-period", "Enter a valid IANA time zone, such as America/Sao_Paulo."],
    missing_team: ["analytics-kpi-missing-team", "This team is unavailable. Choose another team and preview again."],
    source_unavailable: ["analytics-kpi-unavailable", "The source is unavailable. Refresh to try again."],
    zero_denominator: ["analytics-kpi-zero", "There were no tickets in this period."],
  };

  function t(key, fallback) {
    return window.gbT?.(key, fallback) ?? fallback;
  }

  function node(tag, text, className) {
    const element = document.createElement(tag);
    if (text != null) element.textContent = text;
    if (className) element.className = className;
    return element;
  }

  function locale() {
    return window.i18n?.getLocale?.() || document.documentElement.lang || undefined;
  }

  function num(value) {
    return new Intl.NumberFormat(locale()).format(value);
  }

  function percent(value) {
    return new Intl.NumberFormat(locale(), { style: "percent", maximumFractionDigits: 2 }).format(value);
  }

  function day(value, adjustment = 0) {
    const date = new Date(`${value}T12:00:00Z`);
    date.setUTCDate(date.getUTCDate() + adjustment);
    return new Intl.DateTimeFormat(locale(), { dateStyle: "medium", timeZone: "UTC" }).format(date);
  }

  function timestamp(value, timeZone) {
    const options = { dateStyle: "short", timeStyle: "medium", timeZone };
    const date = new Date(value);
    try {
      return new Intl.DateTimeFormat(locale(), options).format(date);
    } catch (error) {
      return new Intl.DateTimeFormat(locale(), { ...options, timeZone: "UTC" }).format(date);
    }
  }

  function metricLabel(id) {
    return t(...(metrics[id] || ["analytics-kpi-missing-source", "Unavailable metric"]));
  }

  function options(select, rows, value, unknown) {
    const choices = rows.map(([id, label]) => new Option(label, id));
    if (value && !rows.some(([id]) => id === value)) choices.push(new Option(unknown, value));
    select.replaceChildren(...choices);
    select.value = value;
  }

  function fillChoices(form, teams, input) {
    const { numerator, denominator, team } = form.elements;
    const rows = Object.keys(metrics).map((id) => [id, metricLabel(id)]);
    const unknown = t("analytics-kpi-missing-source", "Unavailable metric");
    options(numerator, rows, input.numerator, unknown);
    options(denominator, rows, input.denominator, unknown);
    options(team, [["", t("analytics-kpi-all-teams", "All teams")],
      ...(teams || []).map((row) => [row.id, row.name])], input.team_id || "",
    t("analytics-kpi-team-unavailable", "Unavailable team"));
  }

  function pair(label, value) {
    const row = node("div");
    row.append(node("dt", label), node("dd", value));
    return row;
  }

  function renderSample(target, sample, input, open = false) {
    target.replaceChildren();
    if (!sample) return;
    const { status, numerator, denominator, sampled_at, latest_update, from, until, value, days } = sample;
    if (messages[status]) target.append(node("p", t(...messages[status])));
    if (status !== "ready" && status !== "zero_denominator") return;

    if (value != null) target.append(node("p", percent(value), "analytics-kpi-value"));
    const counts = node("dl");
    counts.append(
      pair(t("analytics-kpi-numerator", "Numerator"), num(numerator)),
      pair(t("analytics-kpi-denominator", "Denominator"), num(denominator)),
      pair(t("analytics-kpi-sample-period", "Reporting period"), `${day(from)} – ${day(until, -1)}`),
      pair(t("analytics-kpi-sampled", "Last successful sample"), timestamp(sampled_at, input.timezone)),
    );
    if (latest_update) counts.append(pair(t("analytics-kpi-latest-update", "Latest ticket update"), timestamp(latest_update, input.timezone)));
    target.append(counts);
    if (!days.length) return;

    const details = node("details");
    details.open = open;
    details.dataset.kpiTrace = "";
    details.append(node("summary", t("analytics-kpi-trace", "Daily counts")));
    const rows = node("ol", null, "analytics-kpi-trace");
    for (const row of days) rows.append(node("li", `${day(row.date)} · ${num(row.numerator)} / ${num(row.denominator)}`));
    details.append(rows);
    target.append(details);
  }

  function button(action, key, fallback, disabled) {
    const element = node("button", t(key, fallback));
    element.type = "button";
    element.dataset.kpiAction = action;
    element.disabled = !!disabled;
    return element;
  }

  function card(entry, teamName, position) {
    const { definition, sample } = entry;
    const { input, pinned } = definition;
    const root = node("article", null, "analytics-kpi-card");
    root.dataset.kpiCard = definition.id;
    root.append(node("h4", definition.name));
    const definitionDetails = node("dl");
    definitionDetails.append(
      pair(t("analytics-kpi-numerator", "Numerator"), metricLabel(input.numerator)),
      pair(t("analytics-kpi-denominator", "Denominator"), metricLabel(input.denominator)),
      pair(t("analytics-kpi-team", "Team"), teamName),
      pair(t("analytics-kpi-period", "Complete days"), num(input.days)),
      pair(t("analytics-kpi-zone", "Time zone"), input.timezone),
    );
    if (definition.target != null) definitionDetails.append(pair(t("analytics-kpi-target", "Target (%)"), percent(definition.target / 100)));
    root.append(definitionDetails);
    const result = node("div");
    renderSample(result, sample, input, position.open);
    root.append(result);

    const actions = node("div", null, "analytics-kpis-actions");
    actions.append(button("edit", "action-edit", "Edit"), button("duplicate", "action-duplicate", "Duplicate"));
    if (pinned) {
      actions.append(button("unpin", "analytics-kpi-unpin", "Unpin"));
      actions.append(button("up", "analytics-kpi-up", "Move up", position.first));
      actions.append(button("down", "analytics-kpi-down", "Move down", position.last));
    } else {
      actions.append(button("pin", "analytics-kpi-pin", "Pin"));
    }
    for (const action of actions.children) action.setAttribute("aria-label", `${action.textContent} · ${definition.name}`);
    root.append(actions);
    return root;
  }

  function install(slot) {
    const template = document.createElement("template");
    template.innerHTML = `
    <section class="analytics-kpis" data-analytics-kpis>
        <div class="analytics-kpis-toolbar">
            <h3 data-i18n="analytics-kpi-title">Personal KPIs</h3>
            <button type="button" data-kpi-action="new" data-i18n="analytics-kpi-new" disabled>New KPI</button>
            <button type="button" data-kpi-action="refresh" data-i18n="action-refresh">Refresh</button>
        </div>
        <p data-kpi-status role="status" aria-live="polite" aria-atomic="true"></p>
        <form data-kpi-form hidden>
            <div class="analytics-kpis-fields">
                <label><span data-i18n="analytics-kpi-name">KPI name</span><input name="name" maxlength="100" required></label>
                <label><span data-i18n="analytics-kpi-numerator">Numerator</span><select name="numerator" required></select></label>
                <label><span data-i18n="analytics-kpi-denominator">Denominator</span><select name="denominator" required></select></label>
                <label><span data-i18n="analytics-kpi-team">Team</span><select name="team"></select></label>
                <label><span data-i18n="analytics-kpi-period">Complete days</span><select name="days">
                    <option value="7">7</option><option value="14">14</option><option value="30">30</option>
                </select></label>
                <label><span data-i18n="analytics-kpi-zone">Time zone</span><input name="timezone" required maxlength="80" autocomplete="off"></label>
                <label><span data-i18n="analytics-kpi-target">Target (%)</span><input name="target" type="number" min="0" max="100" step="any"></label>
            </div>
            <div class="analytics-kpis-actions">
                <button type="button" data-kpi-action="preview" data-i18n="analytics-kpi-preview">Preview</button>
                <button type="submit" data-kpi-save data-i18n="action-save">Save</button>
                <button type="button" data-kpi-action="cancel" data-i18n="action-cancel">Cancel</button>
            </div>
            <div data-kpi-preview role="status" aria-live="polite" aria-atomic="true"></div>
        </form>
        <div class="analytics-kpis-list" data-kpi-cards></div>
        <details data-kpi-unpinned hidden>
            <summary data-i18n="analytics-kpi-saved">Saved, unpinned KPIs</summary>
            <div class="analytics-kpis-list" data-kpi-saved-cards></div>
        </details>
    </section>
    `;
    const panel = template.content.firstElementChild;
    slot.replaceWith(panel);
    window.__gbI18nShared?.translatePage?.(panel);
  }

  window.GBAnalyticsKpiView = { t, fillChoices, renderSample, card, install };
})(window, document);
