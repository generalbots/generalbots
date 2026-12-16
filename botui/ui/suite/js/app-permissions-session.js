"use strict";
/*
 * #3663 — session-facing half of the suite app/command RBAC policy.
 *
 * `app-permissions.js` answers "what does this app/command need"; this module
 * turns that answer into a role refresh: it closes only the windows whose grant
 * disappeared, drops their pins and announces one localized explanation. It is
 * loaded right after `app-permissions.js` and before the window manager.
 */
(function (window) {
  "use strict";
  var policy = window.GBAppPermissions;
  if (!policy || policy.revalidateRegistryAccess) return;

  function signedIn(opts) {
    var session = opts && opts.session || window.__GB_SESSION__ || {};
    return session.is_authenticated === true || !!(window.GBSession &&
      typeof window.GBSession.isAuthenticated === "function" && window.GBSession.isAuthenticated());
  }

  /* The registry keeps its static list plus the last server catalog. Build the
   * admin/internal metadata from either so one answer serves both. */
  function registryMetadata(id, opts) {
    var embedded = opts && opts.embedded || [];
    var catalog = opts && opts.catalog || [];
    var entry = null;
    var remote = null;
    var i = 0;
    for (i = 0; i < embedded.length; i++) {
      if (embedded[i] && embedded[i].id === id) entry = embedded[i];
    }
    for (i = 0; i < catalog.length; i++) {
      if (catalog[i] && catalog[i].id === id) remote = catalog[i];
    }
    return {
      admin: !!(entry && entry.admin === true) ||
        !!(remote && remote.launcher_visibility === "admin"),
      launcher_visibility: remote ? remote.launcher_visibility : null
    };
  }

  function reasonForRegistry(id, opts) {
    var options = opts || {};
    return policy.reason(id, {
      aliases: options.aliases,
      session: options.session,
      localOwner: options.localOwner,
      callerId: options.callerId,
      metadata: function (appId) { return registryMetadata(appId, options); }
    });
  }

  function pruneRetainableState(allowed, opts) {
    var storage = opts && opts.storage || window.localStorage;
    var key = "gb-pinned-launcher";
    if (!storage || typeof storage.getItem !== "function" || typeof allowed !== "function") return [];
    var raw = null;
    try { raw = storage.getItem(key); } catch (error) { return []; }
    if (!raw) return [];
    var items = null;
    try { items = JSON.parse(raw); } catch (error) { return []; }
    if (!Array.isArray(items)) return [];
    var dropped = [];
    var kept = items.filter(function (item) {
      if (!item || item.kind !== "app" || !item.appId) return true;
      if (allowed(item.appId)) return true;
      dropped.push(item.appId);
      return false;
    });
    if (dropped.length) {
      try { storage.setItem(key, JSON.stringify(kept)); } catch (error) { /* storage full */ }
    }
    return dropped;
  }

  /* Drops revoked pins and announces one localized explanation through the
   * shared live regions. */
  function afterRoleChange(options) {
    var opts = options || {};
    var revoked = opts.revoked || [];
    var dropped = pruneRetainableState(function (id) {
      return !reasonForRegistry(id, opts);
    }, opts);
    if (!revoked.length && !dropped.length) return { revoked: [], dropped: dropped };
    var t = opts.t || window.gbT || function (key, fallback) { return fallback; };
    var role = typeof opts.role === "string" ? opts.role : String((opts.session || {}).role || "");
    var demoted = opts.priorRole === "admin" && role !== "admin" && signedIn(opts);
    var title = demoted
      ? t("app-admin-only-title", "Administrator only")
      : t("error-permission-denied", "Permission denied");
    var body = demoted
      ? t("app-admin-only-body", "This console is available to administrator accounts only.")
      : t("error-permission-denied", "You don't have permission to perform this action.");
    if (window.GBToasts && typeof window.GBToasts.show === "function") {
      window.GBToasts.show(title, body, demoted ? "info" : "error");
    } else if (window.GBAppLifecycle && typeof window.GBAppLifecycle.announce === "function") {
      window.GBAppLifecycle.announce(title + ". " + body);
    }
    return { revoked: revoked.slice(), dropped: dropped };
  }

  /* Registry-facing revalidation: closes windows whose grant disappeared,
   * drops revoked pins, announces once, and returns the role the caller stores
   * as its previous role. */
  function revalidateRegistryAccess(wm, options) {
    var opts = options || {};
    var role = opts.role || "";
    var priorRole = opts.priorRole === undefined ? null : opts.priorRole;
    var roleChanged = priorRole !== null && priorRole !== role;
    var revoked = [];
    wm.openWindows.slice().forEach(function (record) {
      var id = record.appId || record.id;
      var denied = !!reasonForRegistry(id, opts);
      if (denied === (record.accessPlaceholder === true)) return;
      if (denied) revoked.push(id);
      var host = window.document && window.document.getElementById("window-" + record.id);
      if (host) {
        host.inert = true;
        host.hidden = true;
      }
      wm._closeNow(record.id, { force: true, immediate: true });
    });
    if (revoked.length || roleChanged) {
      afterRoleChange({
        revoked: revoked, priorRole: priorRole, role: role,
        session: opts.session, t: opts.t, storage: opts.storage,
        aliases: opts.aliases, callerId: opts.callerId, embedded: opts.embedded,
        catalog: opts.catalog
      });
    }
    return role;
  }

  policy.reasonForRegistry = reasonForRegistry;
  policy.pruneRetainableState = pruneRetainableState;
  policy.afterRoleChange = afterRoleChange;
  policy.revalidateRegistryAccess = revalidateRegistryAccess;
})(window);
