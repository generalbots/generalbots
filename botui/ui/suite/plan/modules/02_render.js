
(function (app) {
  "use strict";
  if (app._modules && app._modules.render) return;
  const { STATUSES, PRIORITIES, $, el, today, addDays, fmtDate, daysBetween, timelineBounds, clamp, Store } = app;

  const promptNewTask = (...args) => app.promptNewTask(...args);
  const openTaskEditor = (...args) => app.openTaskEditor(...args);

  function iconEl(name) {
    const span = document.createElement("span");
    span.className = "gb-icon";
    span.innerHTML = window.GBIcons ? window.GBIcons.html(name, 14) : "";
    return span;
  }

  function ganttText(key, fallback, params) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
  }

  function renderKanban() {
    const root = $("#plan-content");
    if (!root) return;
    clearGanttFailure();
    root.innerHTML = "";
    const wrap = el("div", { class: "plan-kanban" });
    STATUSES.forEach(function (s) {
      const col = el("div", { class: "plan-kanban-col" });
      const tasks = Store.data.tasks.filter(function (t) { return t.status === s.id; });
      col.appendChild(el("div", { class: "plan-kanban-col-header" }, [
        el("span", { class: "plan-kanban-col-title" }, [
          el("span", { class: "plan-kanban-col-dot", style: { background: s.color } }),
          s.label
        ]),
        el("span", { class: "plan-kanban-col-count" }, String(tasks.length))
      ]));
      const list = el("div", { class: "plan-kanban-col-list" });
      list.dataset.status = s.id;
      tasks.forEach(function (t) { list.appendChild(renderKanbanCard(t)); });
      list.addEventListener("dragover", function (e) { e.preventDefault(); list.style.background = "#1e293b"; });
      list.addEventListener("dragleave", function () { list.style.background = ""; });
      list.addEventListener("drop", function (e) {
        e.preventDefault();
        list.style.background = "";
        const id = e.dataTransfer.getData("text/plain");
        if (!id) return;
        if (typeof app.previewMove === "function") {
          app.previewMove(id, { status: s.id });
          return;
        }
        const dragged = Store.data.tasks.find(function (task) { return task.id === id; });
        Store.updateTask(id, { status: s.id });
        if (dragged && typeof app.syncTaskToBackend === "function") {
          app.syncTaskToBackend(Object.assign({}, dragged, { status: s.id }), "update");
        }
        if (window.GBCollab && window.GBCollab.isConnected && window.GBCollab.isConnected()) {
          window.GBCollab.send("plan_update", { content: JSON.stringify({ type: "status", id: id, status: s.id }) });
        }
      });
      col.appendChild(list);
      col.appendChild(el("button", {
        class: "plan-kanban-add",
        onclick: function () { promptNewTask(s.id); }
      }, "+ " + ganttText("plan-add-task", "Add")));
      wrap.appendChild(col);
    });
    root.appendChild(wrap);
  }

  function renderKanbanCard(t) {
    const prio = PRIORITIES.find(function (p) { return p.id === t.priority; }) || PRIORITIES[1];
    const card = el("div", {
      class: "plan-card",
      draggable: "true",
      data: { id: t.id, type: "task" }
    }, [
      el("div", { class: "plan-card-priority-bar", style: { background: prio.color } }),
      el("div", { class: "plan-card-body" }, [
        el("div", { class: "plan-card-title" }, [
          t.title,
          el("button", {
            class: "plan-card-comment-btn",
            title: ganttText("comments-title", "Comments"),
            onclick: function (e) { e.stopPropagation(); openPlanTaskComments(t.id, t.title); }
          }, iconEl("chat"))
        ]),
        el("div", { class: "plan-card-meta" }, [
          t.assignee ? el("span", { class: "plan-card-avatar", title: t.assignee }, t.assignee.charAt(0).toUpperCase()) : null,
          t.end ? el("span", { class: "plan-card-date" }, [iconEl("calendar"), " " + fmtDate(t.end)]) : null,
          t.tags && t.tags.length ? el("span", { class: "plan-card-tags" }, t.tags.map(function (tg) { return el("span", { class: "plan-tag" }, tg); })) : null
        ].filter(Boolean)),
        t.progress != null ? el("div", { class: "plan-card-progress" }, [
          el("div", { class: "plan-card-progress-bar" }, [el("div", { class: "plan-card-progress-fill", style: { width: (t.progress || 0) + "%" } })]),
          el("span", { class: "plan-card-progress-text" }, (t.progress || 0) + "%")
        ]) : null
      ].filter(Boolean))
    ]);
    card.addEventListener("dragstart", function (e) { e.dataTransfer.setData("text/plain", t.id); });
    card.addEventListener("click", function () { openTaskEditor(t); });
    return card;
  }

  // #3992 — the day header used to pass `getDate()` (a number) to appendChild,
  // which throws and left the panel blank because the root was cleared first.
  // The timeline is built offscreen and swapped in only when it is complete;
  // a failed build keeps the last working view and offers a retry.
  function replaceContent(root, node) {
    while (root.firstChild) root.removeChild(root.firstChild);
    root.appendChild(node);
  }

  function weekdayLetter(day) {
    if (typeof window.gbFormatDate === "function") {
      try { return window.gbFormatDate(day, { weekday: "narrow", timeZone: "UTC" }); }
      catch (e) { console.error("plan gantt weekday", e); }
    }
    return ["S", "M", "T", "W", "T", "F", "S"][day.getUTCDay()];
  }

  function dayTitle(day) {
    if (typeof window.gbFormatDate === "function") {
      try { return window.gbFormatDate(day, { weekday: "long", day: "numeric", month: "long", timeZone: "UTC" }); }
      catch (e) { console.error("plan gantt day label", e); }
    }
    return day.toDateString();
  }

  function clearGanttFailure() {
    const status = $("#plan-gantt-status");
    if (status && status.parentNode) status.parentNode.removeChild(status);
  }

  function showGanttFailure(root) {
    if (!root.parentNode) return;
    let status = $("#plan-gantt-status");
    if (!status) {
      status = el("section", {
        class: "plan-gantt-status",
        id: "plan-gantt-status",
        role: "status",
        "aria-live": "polite"
      });
      status.appendChild(el("span", { class: "plan-gantt-status-message" }));
      status.appendChild(el("button", {
        type: "button",
        class: "plan-btn plan-btn-secondary",
        onclick: function () { renderGantt(); }
      }, ganttText("plan-gantt-retry", "Retry")));
      root.parentNode.insertBefore(status, root);
    }
    const message = status.querySelector(".plan-gantt-status-message");
    if (message) {
      message.textContent = ganttText("plan-gantt-render-failed",
        "The timeline could not be drawn. The previous view is still shown.");
    }
    const retry = status.querySelector("button");
    if (retry) retry.textContent = ganttText("plan-gantt-retry", "Retry");
  }

  function buildGantt() {
    const tasks = Store.data.tasks.slice().sort(function (a, b) { return (a.start || 0) - (b.start || 0); });
    if (!tasks.length) return el("p", { class: "plan-empty" }, ganttText("plan-empty-no-tasks", "No tasks."));
    const t0 = today();
    const { start: minS, totalDays } = timelineBounds(tasks, t0);
    const todayOffset = daysBetween(minS, t0);
    const dayW = 28;
    const headerH = 32;
    const rowH = 44;
    const leftW = 220;

    const scroll = el("div", {
      class: "plan-gantt-scroll",
      role: "region",
      tabindex: "0",
      "aria-label": ganttText("plan-gantt-timeline", "Timeline")
    });
    const totalW = leftW + totalDays * dayW;
    const wrap = el("div", { class: "plan-gantt-wrap", style: { width: totalW + "px" } });

    const header = el("div", { class: "plan-gantt-header", style: { height: headerH + "px" }});
    header.appendChild(el("div", { class: "plan-gantt-corner", style: { width: leftW + "px" } }));
    for (let i = 0; i < totalDays; i++) {
      const d = new Date(addDays(minS, i));
      const isWeekend = d.getUTCDay() === 0 || d.getUTCDay() === 6;
      const isToday = i === todayOffset;
      const label = dayTitle(d);
      header.appendChild(el("div", {
        class: "plan-gantt-day" + (isWeekend ? " weekend" : "") + (isToday ? " today" : ""),
        style: { width: dayW + "px" },
        title: label,
        "aria-label": label
      }, [
        el("span", { class: "plan-gantt-day-num", "aria-hidden": "true" }, String(d.getUTCDate())),
        el("span", { class: "plan-gantt-day-name", "aria-hidden": "true" }, weekdayLetter(d))
      ]));
    }
    wrap.appendChild(header);

    const todayLine = el("div", { class: "plan-gantt-today-line", style: { left: (leftW + todayOffset * dayW) + "px", top: headerH + "px", height: (tasks.length * rowH) + "px" } });
    wrap.appendChild(todayLine);

    tasks.forEach(function (t, idx) {
      const s = t.start ?? t0;
      const e = t.end ?? addDays(s, 1);
      const sOff = clamp(daysBetween(minS, s), 0, totalDays - 1);
      const len = clamp(daysBetween(s, e) + 1, 1, totalDays - sOff);
      const st = STATUSES.find(function (x) { return x.id === t.status; }) || STATUSES[0];
      const prio = PRIORITIES.find(function (p) { return p.id === t.priority; }) || PRIORITIES[1];
      const row = el("div", { class: "plan-gantt-row", style: { height: rowH + "px" } });
      row.appendChild(el("div", { class: "plan-gantt-label", style: { width: leftW + "px" } }, [
        el("div", { class: "plan-gantt-label-title" }, t.title),
        el("div", { class: "plan-gantt-label-meta" }, [
          el("span", { class: "plan-gantt-label-dates" }, fmtDate(t.start) + " – " + fmtDate(t.end)),
          t.assignee ? el("span", null, t.assignee) : null,
          t.progress != null ? el("span", null, (t.progress || 0) + "%") : null
        ].filter(Boolean))
      ]));
      const barLabel = ganttText("plan-gantt-bar-label",
        "{task} · {start} to {end} · {status}", {
          task: t.title,
          start: fmtDate(t.start),
          end: fmtDate(t.end),
          status: st.label
        });
      const bar = el("div", {
        class: "plan-gantt-bar",
        role: "button",
        tabindex: "0",
        "aria-label": barLabel,
        style: {
          left: (leftW + sOff * dayW + 2) + "px",
          width: (len * dayW - 4) + "px",
          top: ((idx * rowH) + (rowH - 22) / 2 + headerH) + "px",
          background: st.color,
          borderLeft: "3px solid " + prio.color
        },
        data: { id: t.id }
      }, [
        el("div", { class: "plan-gantt-bar-progress", style: { width: (t.progress || 0) + "%" } }),
        el("span", { class: "plan-gantt-bar-title" }, t.title)
      ]);
      bar.addEventListener("click", function (e) { e.stopPropagation(); openTaskEditor(t); });
      bar.addEventListener("keydown", function (e) {
        if (e.key === "Enter" || e.key === " ") {
          e.preventDefault();
          openTaskEditor(t);
        }
      });
      // The whole 44 px row is the touch target; the bar keeps its own handler.
      row.addEventListener("click", function (e) {
        if (e.target && e.target.closest && e.target.closest(".plan-gantt-bar")) return;
        openTaskEditor(t);
      });
      row.appendChild(bar);
      wrap.appendChild(row);
    });

    scroll.appendChild(wrap);
    return scroll;
  }

  function renderGantt() {
    const root = $("#plan-content");
    if (!root) return;
    let view;
    try {
      view = buildGantt();
    } catch (e) {
      if (window.gbLogError) gbLogError(e, "renderGantt");
      else console.error("renderGantt", e);
      showGanttFailure(root);
      return;
    }
    clearGanttFailure();
    replaceContent(root, view);
  }

  function renderList() {
    const root = $("#plan-content");
    if (!root) return;
    clearGanttFailure();
    root.innerHTML = "";
    const table = el("table", { class: "plan-list-table" }, [
      el("thead", null, el("tr", null, [
        el("th", null, ganttText("plan-list-task", "Task")),
        el("th", null, ganttText("plan-list-status", "Status")),
        el("th", null, ganttText("plan-list-priority", "Priority")),
        el("th", null, ganttText("plan-list-assignee", "Assignee")),
        el("th", null, ganttText("plan-list-start", "Start")),
        el("th", null, ganttText("plan-list-due", "Due")),
        el("th", null, ganttText("plan-list-progress", "Progress")),
        el("th", null, "")
      ])),
      el("tbody", null, Store.data.tasks.map(function (t) {
        const st = STATUSES.find(function (x) { return x.id === t.status; }) || STATUSES[0];
        const pr = PRIORITIES.find(function (x) { return x.id === t.priority; }) || PRIORITIES[1];
        return el("tr", { data: { id: t.id }, onclick: function () { openTaskEditor(t); } }, [
          el("td", null, t.title),
          el("td", null, [el("span", { class: "plan-status-pill", style: { background: st.color } }, st.label)]),
          el("td", null, [el("span", { class: "plan-prio-pill", style: { background: pr.color } }, pr.label)]),
          el("td", null, t.assignee || "—"),
          el("td", null, fmtDate(t.start)),
          el("td", null, fmtDate(t.end)),
          el("td", null, [
            el("div", { class: "plan-list-progress" }, [el("div", { class: "plan-list-progress-fill", style: { width: (t.progress || 0) + "%" } })])
          ]),
          el("td", null, [
            el("button", {
              class: "plan-row-del",
              onclick: function (ev) {
                ev.stopPropagation();
                const message = ganttText("plan-confirm-delete-task", "Delete task?");
                const run = function () {
                  Store.removeTask(t.id);
                  if (typeof app.syncTaskDelete === "function") app.syncTaskDelete(t.id);
                };
                if (typeof app.planConfirm === "function") {
                  Promise.resolve(app.planConfirm(message)).then(function (confirmed) { if (confirmed) run(); });
                } else if (window.GBModal && typeof window.GBModal.confirm === "function") {
                  Promise.resolve(window.GBModal.confirm(message)).then(function (confirmed) { if (confirmed) run(); });
                } else {
                  run();
                }
              }
            }, "×")
          ])
        ]);
      }))
    ]);
    root.appendChild(table);
  }

  app._modules.render = true;
  Object.assign(app, { renderKanban, renderKanbanCard, renderGantt, renderList });
})(window.__gbPlan);
