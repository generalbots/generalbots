/* #4101 — review plan data: keys, local dates, workspace scoping and the
 * separate planning item store. Metadata-only; no secret field is read here. */
(function (window) {
  "use strict";
  var Vault = window.Vault;
  if (!Vault) return;

  var DAY_MS = 24 * 60 * 60 * 1000;
  var HORIZON_DAYS = 30;
  // v1 mixed reviewers in one browser key. Its records have no authenticated owner.
  function storageKey() {
    var session = window.__GB_SESSION__;
    var isolation = window.GBSessionIsolation;
    var scope = isolation?.currentScope?.();
    if (state().locked || !session?.is_authenticated || !session.user_id || !scope ||
        isolation.userIdOf(scope) !== String(session.user_id)) return "";
    return "vault.reviewPlans.v2:" + JSON.stringify([session.user_id, session.bot_id, scope]);
  }

  function state() {
    return Vault.state || (Vault.state = {});
  }

  var store = {
    load: function () {
      try {
        var key = storageKey();
        if (!key) return {};
        var raw = window.localStorage?.getItem(key);
        var parsed = raw ? JSON.parse(raw) : {};
        return parsed && typeof parsed === "object" ? parsed : {};
      } catch (ignore) {
        return {};
      }
    },
    save: function (all) {
      var key = storageKey();
      if (!key || key !== state().reviewOwner || !window.localStorage) throw new Error("review_store_unavailable");
      window.localStorage.setItem(key, JSON.stringify(all));
    }
  };

  function plans() {
    var current = state();
    var key = storageKey();
    if (key !== current.reviewOwner || !current.reviewPlans || typeof current.reviewPlans !== "object") {
      current.reviewOwner = key;
      current.reviewPending = null;
      current.reviewPlans = store.load();
    }
    return current.reviewPlans;
  }

  function pad(number) {
    return number < 10 ? "0" + number : String(number);
  }

  function localDay(date) {
    return date.getFullYear() + "-" + pad(date.getMonth() + 1) + "-" + pad(date.getDate());
  }

  function parseDay(value) {
    var match = /^(\d{4})-(\d{2})-(\d{2})/.exec(String(value == null ? "" : value));
    if (!match) return null;
    var day = { y: Number(match[1]), m: Number(match[2]), d: Number(match[3]) };
    if (day.m < 1 || day.m > 12 || day.d < 1 || day.d > 31) return null;
    return day;
  }

  function dayNumber(day) {
    return Date.UTC(day.y, day.m - 1, day.d) / DAY_MS;
  }

  function dayDiff(fromDay, toDay) {
    var from = parseDay(fromDay);
    var to = parseDay(toDay);
    if (!from || !to) return 0;
    return dayNumber(to) - dayNumber(from);
  }

  function dayFromNumber(number) {
    var date = new Date(number * DAY_MS);
    return { y: date.getUTCFullYear(), m: date.getUTCMonth() + 1, d: date.getUTCDate() };
  }

  function formatDay(dayValue) {
    var day = parseDay(dayValue);
    if (!day) return String(dayValue == null ? "" : dayValue);
    try {
      return new Intl.DateTimeFormat(undefined, { dateStyle: "medium" })
        .format(new Date(day.y, day.m - 1, day.d));
    } catch (ignore) {
      return dayValue;
    }
  }

  function weekStart(dayValue) {
    var day = parseDay(dayValue);
    if (!day) return "";
    var weekDay = new Date(dayNumber(day) * DAY_MS).getUTCDay();
    return formatDay(dayFromNumber(dayNumber(day) - ((weekDay + 6) % 7)));
  }

  function meta(item) {
    return item && item.metadata && typeof item.metadata === "object" ? item.metadata : {};
  }

  function workspaceOf(item) {
    var data = meta(item);
    var workspace = data.workspace || data.workspace_id;
    return workspace ? String(workspace) : "default";
  }

  function cycleOf(item) {
    return String(meta(item).review_cycle || "current");
  }

  function seededDue(item) {
    var data = meta(item);
    var explicit = data.review_due || data.review_date;
    if (parseDay(explicit)) return String(explicit);
    // Until a review is planned or rescheduled, the record expiry is the
    // suggested due cycle. It is only a seed: the plan item is separate and
    // completing or moving it never writes back to the expiry.
    if (item && item.expires_at) {
      var date = new Date(item.expires_at);
      if (!isNaN(date.getTime())) return localDay(date);
    }
    return "";
  }

  Vault.reviewPlanner = {
    store: store,
    parseDay: parseDay,
    localDay: localDay,
    weekStart: weekStart,
    formatDay: formatDay,
    keyOf: function (workspace, recordId, cycleId) {
      return JSON.stringify([workspace, String(recordId), cycleId]);
    },
    bucket: function (row, today) {
      if (!row) return "unscheduled";
      if (row.status === "completed") return "completed";
      if (!row.dueDate) return "unscheduled";
      if (!row.owner) return "unassigned";
      var diff = dayDiff(today || localDay(new Date()), row.dueDate);
      if (diff < 0) return "overdue";
      if (diff <= HORIZON_DAYS) return "upcoming";
      return "later";
    },
    rows: function (items, today) {
      var map = {};
      var order = [];
      var saved = plans();
      (items || []).forEach(function (item) {
        if (!item || !item.id || item.status === "archived") return;
        var workspace = workspaceOf(item);
        var cycle = cycleOf(item);
        var key = Vault.reviewPlanner.keyOf(workspace, item.id, cycle);
        if (map[key]) return;
        var plan = saved[key] || null;
        var row = {
          key: key,
          workspace: workspace,
          recordId: String(item.id),
          cycleId: cycle,
          // The display label is the only record text a reviewer needs; notes,
          // URLs, usernames and secret values never enter a plan or an agenda.
          label: String(item.name || ""),
          owner: String(item.owner_username || ""),
          dueDate: plan && plan.dueDate ? String(plan.dueDate) : seededDue(item),
          expiry: item.expires_at ? String(item.expires_at) : "",
          status: plan && plan.status === "completed" ? "completed" : "open",
          completedAt: plan && plan.completedAt ? plan.completedAt : null,
          history: plan && Array.isArray(plan.history) ? plan.history.slice() : []
        };
        map[key] = row;
        order.push(row);
      });
      return { rows: order, map: map, today: today || localDay(new Date()) };
    },
    rowByKey: function (key) {
      return Vault.reviewPlanner.rows(state().items || [], localDay(new Date())).map[key] || null;
    },
    workspacesOf: function (rows) {
      var found = Object.create(null);
      var list = [];
      (rows || []).forEach(function (row) {
        if (!found[row.workspace]) {
          found[row.workspace] = true;
          list.push(row.workspace);
        }
      });
      list.sort();
      return list.length ? list : ["default"];
    }
  };

  function boot() {
    var current = state();
    plans();
    if (!current.reviewView) {
      current.reviewView = { open: false, workspace: "", groupBy: "owner", byWorkspace: {} };
    }
  }

  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", boot);
  else boot();
})(window);
