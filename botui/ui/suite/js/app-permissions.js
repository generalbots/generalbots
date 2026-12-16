"use strict";
/*
 * #3663 — versioned app/command → RBAC policy map.
 *
 * The server stays authoritative: `build_default_route_permissions()` in
 * `botserver/crates/botsecurity-auth/src/rbac_middleware/` decides every route,
 * and `GET /api/apps/catalog` publishes the matching rule per command. This
 * table only names the decision each surface is *expected* to follow so the
 * launcher, restored window, overflow menu, keyboard shortcut and contextual
 * action answer the same way before a request is made. A catalog rule always
 * wins (`source: "server_catalog"`); a surface with no static REST binding
 * returns `context_required` instead of inventing a grant.
 *
 * Bump VERSION when an app id, an operation or a disposition changes.
 */
(function (window) {
  if (window.GBAppPermissions) return;

  var VERSION = 1;

  var DISPOSITIONS = {
    public: "No identity check; static or catalog-only surface.",
    authenticated: "Any signed-in member; the handler still scopes object and tenant.",
    role: "The server route requires an administrator role.",
    inherited: "Availability comes from the window that opened the surface.",
    context_required: "No static REST binding; the handler checks the target record.",
    inapplicable: "The surface declares no such action, so no grant is implied."
  };

  var OPERATIONS = ["read", "add", "edit", "delete", "share", "bulk", "export", "ai"];

  // The 71 static registry ids from window-manager/01_registry.js. The offline
  // guard test compares this list with the shipped registry.
  var REGISTRY_IDS = [
    "settings", "about", "vibe", "xrm", "campaigns", "events", "approvals", "analytics",
    "attendant", "lists", "tasks", "automations", "chat", "terminal", "preview", "memory",
    "drive", "editor", "designer", "browser", "canvas", "database", "desktop", "player",
    "mail", "meet", "docs", "slides", "paper", "plan", "goals", "project", "calendar",
    "billing", "products", "research", "people", "tickets", "social", "tax", "video",
    "jukebox", "vision", "fraud", "integrations", "vault", "plugins", "hr", "banking", "pos",
    "retail", "handoff", "kyc", "clock", "timeclock", "o365", "learn", "minutes", "sheet",
    "calculator", "notepad", "store", "notes", "translation", "migration", "photos", "timer",
    "weather", "recycle", "workspace", "monitoring"
  ];

  // id → [disposition, roles, reason, parent]. Everything not listed is an
  // authenticated suite surface (read allowed, writes checked per operation).
  var APP_RULES = {
    about: ["public", [], "static-informational-surface"],
    events: ["role", ["admin"], "admin-event-stream"],
    plugins: ["role", ["admin"], "admin-plugin-console"],
    monitoring: ["role", ["admin"], "admin-monitoring-api"],
    // #3377/#3378 — host-only surfaces never own a standalone grant.
    preview: ["inherited", [], "contextual-file-viewer", "caller"],
    minutes: ["inherited", [], "meeting-detail-viewer", "meet"]
  };

  // Apps whose business-record POST/PUT/DELETE routes require Admin.
  var WRITE_ROLE_APPS = ["billing", "products", "people", "tax", "hr", "banking", "kyc", "store"];
  // Apps whose read routes require a role. Moderator is a server role the
  // client session does not receive; it is listed to document the route table.
  var READ_ROLE_APPS = { analytics: ["admin", "moderator"] };
  var SHARE_APPS = ["canvas", "docs", "notes", "plan", "project", "sheet", "slides", "tasks"];
  var BULK_APPS = ["xrm"];
  var EXPORT_APPS = ["analytics", "docs", "drive", "monitoring", "sheet", "slides"];
  var AI_APPS = ["chat", "docs", "jukebox", "learn", "memory", "research", "sheet", "slides",
    "vibe", "video", "vision"];
  // Registry ids a signed-out desktop must never launch directly. The server
  // keeps the final decision (401); this is the launcher-side sign-in gate.
  var SIGNED_OUT_GATE = ["drive", "terminal", "editor", "browser", "integrations", "admin", "migration"];

  var ALIASES = {
    clockapp: "clock", "clock-widget": "clock", crm: "xrm", sales: "xrm",
    admin: "settings", templates: "campaigns", "templates-app": "campaigns"
  };

  var LIFECYCLE = { finalize: true, error: true, ack: true, clear: true };

  function canonical(id, aliases) {
    var map = aliases || ALIASES;
    return map && map[id] || id;
  }

  function contains(list, id) {
    return list.indexOf(id) !== -1;
  }

  function appRuleOf(id) {
    return APP_RULES[id] || ["authenticated", [], "authenticated-suite-surface", null];
  }

  /* Capability verbs are grouped into the eight grant operations. Lifecycle
   * notifications are not grants. An unknown verb returns null so the mapping
   * guard fails instead of silently widening access. */
  function classifyOperation(verb) {
    if (!verb) return null;
    if (LIFECYCLE[verb]) return "lifecycle";
    if (verb === "open" || verb === "open_query" || verb === "query") return "read";
    if (verb === "download" || verb === "export") return "export";
    if (verb === "clear_rows") return "delete";
    if (/^(delete|clear)_/.test(verb) || verb === "delete") return "delete";
    if (/^(add|append|insert|create|upsert)_/.test(verb) ||
        /^(set_sheet_props|set_rows|set_formula|set_table_rows)$/.test(verb)) return "add";
    if (/^(update|patch|format|rename|reorder|set_|link|group|bring_to_front)/.test(verb)) return "edit";
    if (verb === "save" || verb === "check") return "edit";
    return null;
  }

  function operationRule(appId, operation) {
    var rule = appRuleOf(appId);
    var disposition = rule[0];
    if (disposition === "inherited") {
      return { disposition: "inherited", roles: [], reason: rule[2], parent: rule[3] || null };
    }
    if (operation === "read") {
      if (READ_ROLE_APPS[appId]) {
        return { disposition: "role", roles: READ_ROLE_APPS[appId].slice(), reason: "read-route-role" };
      }
      return { disposition: disposition, roles: rule[1].slice(), reason: rule[2] };
    }
    if (operation === "add" || operation === "edit" || operation === "delete") {
      if (disposition === "role" || contains(WRITE_ROLE_APPS, appId)) {
        return { disposition: "role", roles: ["admin"], reason: "write-route-admin" };
      }
      return { disposition: "authenticated", roles: [], reason: "write-route-authenticated" };
    }
    if (operation === "share") {
      return contains(SHARE_APPS, appId)
        ? { disposition: "authenticated", roles: [], reason: "shared-collab-surface" }
        : { disposition: "inapplicable", roles: [], reason: "app-declares-no-share-action" };
    }
    if (operation === "bulk") {
      return contains(BULK_APPS, appId)
        ? { disposition: "authenticated", roles: [], reason: "shared-bulk-selection-surface" }
        : { disposition: "inapplicable", roles: [], reason: "app-declares-no-bulk-action" };
    }
    if (operation === "export") {
      return contains(EXPORT_APPS, appId)
        ? { disposition: disposition === "role" ? "role" : "authenticated",
            roles: rule[1].slice(), reason: "read-only-export-surface" }
        : { disposition: "inapplicable", roles: [], reason: "app-declares-no-export-action" };
    }
    if (operation === "ai") {
      return contains(AI_APPS, appId)
        ? { disposition: "authenticated", roles: [], reason: "ai-assisted-surface" }
        : { disposition: "inapplicable", roles: [], reason: "app-declares-no-ai-action" };
    }
    return null;
  }

  function sessionOf(opts) {
    return opts && opts.session || window.__GB_SESSION__ || {};
  }

  function signedIn(opts) {
    var session = sessionOf(opts);
    return session.is_authenticated === true || !!(window.GBSession &&
      typeof window.GBSession.isAuthenticated === "function" && window.GBSession.isAuthenticated());
  }

  function roleOf(opts) {
    return String(sessionOf(opts).role || "").toLowerCase();
  }

  function hasRole(roles, opts) {
    var role = roleOf(opts);
    if (role === "super_admin" || role === "superadmin") role = "admin";
    if (!roles.length) return true;
    if (contains(roles, "admin") && role === "admin") return true;
    if (contains(roles, "moderator") && (role === "admin" || role === "moderator")) return true;
    return contains(roles, role);
  }

  function isLocalOwner(opts) {
    if (opts && typeof opts.localOwner === "boolean") return opts.localOwner;
    return !!(window.productConfig && window.productConfig.no_security === true);
  }

  function metadataOf(id, opts) {
    if (opts && typeof opts.metadata === "function") return opts.metadata(id) || {};
    return {};
  }

  function knownApp(id) {
    return contains(REGISTRY_IDS, id) || !!APP_RULES[id] ||
      !!(window.APP_CAPABILITIES && window.APP_CAPABILITIES[id]);
  }

  /* Returns null when the id is no registry app, so the caller can fall back. */
  function reason(id, opts) {
    var resolved = canonical(id, opts && opts.aliases);
    if (!knownApp(resolved)) return null;
    var rule = appRuleOf(resolved);
    var meta = metadataOf(resolved, opts);
    var disposition = meta.admin === true || meta.launcher_visibility === "admin" ? "role" : rule[0];
    var roles = disposition === "role" && !rule[1].length ? ["admin"] : rule[1];
    if (disposition === "public") return "";
    if (disposition === "inherited") {
      var parent = rule[3] === "caller" ? opts && opts.callerId : rule[3];
      return parent ? reason(parent, opts) : (signedIn(opts) || isLocalOwner(opts) ? "" : "login");
    }
    if (isLocalOwner(opts)) return "";
    if (disposition === "role" && !hasRole(roles, opts)) return "admin";
    if (!signedIn(opts) && contains(SIGNED_OUT_GATE, resolved)) return "login";
    return "";
  }

  function appPolicy(id, opts) {
    var resolved = canonical(id, opts && opts.aliases);
    if (!knownApp(resolved)) return null;
    var rule = appRuleOf(resolved);
    var meta = metadataOf(resolved, opts);
    var disposition = meta.admin === true || meta.launcher_visibility === "admin" ? "role" : rule[0];
    return {
      id: resolved,
      disposition: disposition,
      roles: disposition === "role" && !rule[1].length ? ["admin"] : rule[1].slice(),
      reason: rule[2],
      parent: rule[3] || null
    };
  }

  function catalogCommands(opts) {
    var apps = opts && opts.catalog;
    if (!Array.isArray(apps)) return {};
    var index = {};
    apps.forEach(function (app) {
      (app.commands || []).forEach(function (command) {
        if (command && command.name) index[command.name] = command;
      });
    });
    return index;
  }

  function serverRule(name, opts) {
    var commands = opts && opts.commandIndex;
    if (!commands) commands = catalogCommands(opts);
    var command = commands[name];
    if (!command) return null;
    if (command.admin_only === true) {
      return { disposition: "role", roles: ["admin"], reason: "catalog-admin-only-command", source: "server_catalog" };
    }
    var policy = command.access_policy || {};
    if (policy.binding === "no_static_rest_binding") {
      return { disposition: "context_required", roles: [], reason: "handler-enforces-no-static-route", source: "server_catalog" };
    }
    var rule = policy.default_route_rule;
    if (!rule) return null;
    var roles = (rule.roles || []).map(function (role) {
      var lower = String(role).toLowerCase();
      return lower === "superadmin" || lower === "super_admin" ? "admin" : lower;
    }).filter(function (role) { return role === "admin" || role === "moderator"; });
    return {
      disposition: rule.public === true ? "public" : roles.length ? "role" : "authenticated",
      roles: roles,
      reason: rule.public === true ? "catalog-public-route" : roles.length ? "catalog-role-route" : "catalog-authenticated-route",
      source: "server_catalog",
      permission: rule.permission || ""
    };
  }

  function commandOperation(name) {
    var action = String(name || "").split(".").slice(1).join(".");
    if (OPERATIONS.indexOf(action) !== -1) return action;
    return classifyOperation(action);
  }

  function grantFrom(name, appId, operation, effective, opts) {
    var disposition = effective.disposition;
    var applicable = disposition !== "inapplicable" && disposition !== "context_required";
    var allowed = false;
    if (isLocalOwner(opts)) allowed = applicable;
    else if (disposition === "public") allowed = true;
    else if (disposition === "authenticated") allowed = signedIn(opts);
    else if (disposition === "role") allowed = signedIn(opts) && hasRole(effective.roles, opts);
    return {
      name: name, app: appId, operation: operation, applicable: applicable,
      allowed: allowed, disposition: disposition, roles: effective.roles,
      reason: effective.reason, source: effective.source || "local_policy"
    };
  }

  /* Effective grant for one command. `applicable` separates a denied action
   * from an action the surface does not offer at all. */
  function commandGrant(name, opts) {
    opts = opts || {};
    var appId = canonical(String(name || "").split(".")[0], opts.aliases);
    var operation = commandOperation(name);
    if (operation === "lifecycle") {
      return { name: name, app: appId, operation: operation, applicable: false, allowed: false,
        disposition: "inapplicable", roles: [], reason: "lifecycle-notification-no-grant", source: "local_policy" };
    }
    var local = operation ? operationRule(appId, operation) : null;
    var effective = serverRule(name, opts) || local;
    if (!effective) {
      return { name: name, app: appId, operation: operation, applicable: false, allowed: false,
        disposition: "inapplicable", roles: [], reason: "unmapped-command", source: "unmapped" };
    }
    if (effective.disposition === "inherited") {
      var parent = effective.parent === "caller" ? opts.callerId : effective.parent;
      if (!parent) {
        var fallback = signedIn(opts) || isLocalOwner(opts)
          ? { disposition: "authenticated", roles: [], reason: "inherited-caller-signed-in" }
          : { disposition: "role", roles: ["admin"], reason: "inherited-caller-not-signed-in" };
        return grantFrom(name, appId, operation, fallback, opts);
      }
      var inherited = commandGrant(parent + "." + operation, opts);
      return {
        name: name, app: appId, operation: operation, applicable: inherited.applicable,
        allowed: inherited.allowed, disposition: inherited.disposition, roles: inherited.roles,
        reason: "inherited-from-" + parent, source: inherited.source, inheritedFrom: parent
      };
    }
    return grantFrom(name, appId, operation, effective, opts);
  }

  function operationGrant(appId, operation, opts) {
    return commandGrant(canonical(appId, opts && opts.aliases) + "." + operation, opts);
  }

  function mapping(opts) {
    opts = opts || {};
    var apps = {};
    var commands = {};
    var unknown = [];
    (opts.appIds || REGISTRY_IDS).forEach(function (id) {
      var policy = appPolicy(id, opts);
      if (!policy) return;
      var operations = {};
      OPERATIONS.forEach(function (operation) {
        var rule = operationRule(policy.id, operation);
        if (!rule) return;
        operations[operation] = {
          disposition: rule.disposition, roles: rule.roles, reason: rule.reason
        };
      });
      apps[policy.id] = {
        disposition: policy.disposition, roles: policy.roles,
        reason: policy.reason, parent: policy.parent, operations: operations
      };
    });
    Object.keys(window.APP_CAPABILITIES || {}).forEach(function (rawApp) {
      var appId = canonical(rawApp);
      var capability = window.APP_CAPABILITIES[rawApp] || {};
      var names = [];
      (capability.ops || []).forEach(function (verb) { names.push(appId + "." + verb); });
      (capability.api || []).forEach(function (name) { names.push(name); });
      names.forEach(function (name) {
        if (commands[name]) return;
        var operation = commandOperation(name);
        if (!operation || operation === "lifecycle") {
          commands[name] = {
            app: appId, operation: operation, disposition: "inapplicable",
            reason: operation === "lifecycle" ? "lifecycle-notification-no-grant" : "unmapped-capability-operation"
          };
          if (!operation) unknown.push(name);
          return;
        }
        var rule = operationRule(appId, operation);
        commands[name] = {
          app: appId, operation: operation,
          disposition: rule ? rule.disposition : "inapplicable",
          roles: rule ? rule.roles : [],
          reason: rule ? rule.reason : "unmapped-capability-operation"
        };
      });
    });
    return { version: VERSION, source: "suite-app-permissions", apps: apps, commands: commands, unknown: unknown };
  }

  window.GBAppPermissions = {
    VERSION: VERSION,
    REGISTRY_IDS: REGISTRY_IDS,
    DISPOSITIONS: DISPOSITIONS,
    OPERATIONS: OPERATIONS,
    SIGNED_OUT_GATE: SIGNED_OUT_GATE,
    ALIASES: ALIASES,
    classifyOperation: classifyOperation,
    appPolicy: appPolicy,
    reason: reason,
    operationGrant: operationGrant,
    commandGrant: commandGrant,
    mapping: mapping
  };
})(window);
