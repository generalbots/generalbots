(function (window) {
  "use strict";

  var T = window.__GBTour;
  if (!T || T.progressStore) return;

  var STORAGE_PREFIX = "gb-tour:";

  function storageGet(key) {
    try {
      return window.localStorage.getItem(key);
    } catch (e) {
      return null;
    }
  }

  function storageSet(key, value) {
    try {
      window.localStorage.setItem(key, value);
    } catch (e) {
    }
  }

  function storageRemove(key) {
    try {
      window.localStorage.removeItem(key);
    } catch (e) {
    }
  }

  /*
   * Progress belongs to one account and one tour version. A shared browser must
   * not hand a completed tour to the next person who signs in, and a new tour
   * version is a new walkthrough. The account id comes from the same session
   * facade the rest of the suite uses; an unresolved session is its own bucket.
   */
  function accountId() {
    var session = window.__GB_SESSION__ || null;
    if (!session && window.GBSession && window.GBSession.auth) session = window.GBSession.auth;
    var id = "";
    if (session) {
      id = session.user_id || session.userId || session.sub || "";
      if (!id && session.user) id = session.user.id || session.user.user_id || "";
    }
    return String(id || "anonymous").replace(/[^A-Za-z0-9._-]/g, "_");
  }

  function statusKey(appId, def) {
    return STORAGE_PREFIX + accountId() + ":" + appId + ":v" + T.versionOf(def);
  }

  function legacyStatusKey(appId, def) {
    return STORAGE_PREFIX + appId + ":v" + T.versionOf(def);
  }

  function parseRecord(raw) {
    if (!raw) return null;
    if (typeof raw === "string") {
      try {
        var parsed = JSON.parse(raw);
        if (typeof parsed === "string") return { status: parsed, index: 0, maxIndex: 0 };
        if (parsed && typeof parsed === "object" && parsed.status) return parsed;
      } catch (e) {
        return { status: raw, index: 0, maxIndex: 0 };
      }
    }
    return null;
  }

  function readRecord(appId) {
    var def = T.definitions[appId];
    if (!def) return null;
    return parseRecord(storageGet(statusKey(appId, def))) ||
      parseRecord(storageGet(legacyStatusKey(appId, def)));
  }

  function status(appId) {
    var record = readRecord(appId);
    return record ? record.status : null;
  }

  function progress(appId) {
    var record = readRecord(appId);
    if (!record) return null;
    return {
      status: record.status,
      index: Number(record.index) >= 0 ? Number(record.index) : 0,
      maxIndex: Number(record.maxIndex) >= 0 ? Number(record.maxIndex) : 0,
      total: T.definitions[appId] ? T.definitions[appId].steps.length : 0,
    };
  }

  /* A finished walkthrough is the only status that means "done". */
  function isComplete(appId) {
    return status(appId) === "completed";
  }

  /* Automatic prompts stay quiet after any interaction; Help can still resume. */
  function isSuppressed(appId) {
    var value = status(appId);
    return value === "completed" || value === "skipped" ||
      value === "seen" || value === "in_progress";
  }

  function mark(appId, value, detail) {
    var def = T.definitions[appId];
    if (!def) return;
    var record = readRecord(appId) || {};
    var index = detail && detail.index != null ? Number(detail.index) : Number(record.index) || 0;
    record.status = value;
    record.index = index;
    record.maxIndex = Math.max(Number(record.maxIndex) || 0, index);
    storageSet(statusKey(appId, def), JSON.stringify(record));
  }

  function reset(appId) {
    var def = T.definitions[appId];
    if (!def) return;
    storageRemove(statusKey(appId, def));
    storageRemove(legacyStatusKey(appId, def));
  }

  /*
   * The Help entries must say why a tour cannot start instead of failing
   * silently: a compiled-out app, an administrator-only app the account cannot
   * see, an app that is not open yet, or an app whose setup is incomplete each
   * need a different explanation. An app that is not open is still launchable:
   * Help opens it and resumes at the saved step (#3606).
   */
  function access(appId) {
    var spec = null;
    var apps = window.APPS_REGISTRY || [];
    for (var i = 0; i < apps.length; i += 1) {
      if (apps[i] && apps[i].id === appId) {
        spec = apps[i];
        break;
      }
    }
    if (spec) {
      if (spec.enabled === false || spec.compiled === false) {
        return {
          ok: false,
          reason: T.translate(
            "tour-unavailable-capability",
            "This app is not available in this build."
          ),
        };
      }
      var admin = spec.admin === true || spec.launcher_visibility === "admin";
      if (admin) {
        var wm = window.__GBWindowManager || window.WindowManager || {};
        var canSee = typeof wm.canSeeAdminApps === "function" ? wm.canSeeAdminApps() : false;
        if (!canSee) {
          return {
            ok: false,
            reason: T.translate(
              "tour-unavailable-role",
              "This tour needs an administrator role."
            ),
          };
        }
      }
    }
    return { ok: true, reason: "" };
  }

  /*
   * An app may declare `setup(root)` for a prerequisite that is not a role:
   * a mailbox, a connected account, an installed provider. When it returns
   * false the Help entry explains what to finish first instead of opening a
   * tour whose first control does not exist yet.
   */
  function setupStatus(appId, def) {
    if (!def || typeof def.setup !== "function") return { ok: true, reason: "" };
    var root = T.appRoot(appId);
    var ready = false;
    try {
      ready = def.setup(root) !== false;
    } catch (e) {
      ready = false;
    }
    if (ready) return { ok: true, reason: "" };
    return {
      ok: false,
      reason: T.translate(
        def.setupReasonKey || "tour-unavailable-setup",
        def.setupReason || "Finish setting up this app to start its tour."
      ),
    };
  }

  function availability(appId) {
    var allowed = access(appId);
    if (!allowed.ok) return allowed;
    if (!T.appRoot(appId)) {
      /* Launchable but closed: Help may open it, so this is not a blocker. */
      return { ok: true, reason: "", open: false, launchable: true };
    }
    var setup = setupStatus(appId, T.definitions[appId]);
    if (!setup.ok) return setup;
    return { ok: true, reason: "", open: true, launchable: true };
  }

  T.progressStore = {
    accountId: accountId,
    statusKey: statusKey,
    storageGet: storageGet,
    storageSet: storageSet,
    storageRemove: storageRemove,
    status: status,
    progress: progress,
    isComplete: isComplete,
    isSuppressed: isSuppressed,
    mark: mark,
    reset: reset,
    availability: availability,
    access: access,
    setupStatus: setupStatus,
  };
})(window);
