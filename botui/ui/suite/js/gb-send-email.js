"use strict";

/*
 * #3487 — one Send email action for every suite record.
 *
 * Apps hand this module a recipient plus the record they are looking at. The
 * module never posts a message: it turns the record into a Mail compose draft
 * and opens Mail. The Mail app consumes the queued draft, prefills the
 * composer and stops there. Sending stays a deliberate click in Mail.
 *
 * The action is permission-gated by the RBAC permission `mail.send`. A denied
 * or unreachable permission probe fails closed (the button is hidden and a
 * direct call is refused), so a record never becomes a bypass around Mail's
 * own send path.
 */
(function (window, document) {
  if (window.GBSendEmail) return;

  var STORE_KEY = "gb-mail-record-drafts";
  var PERMISSION = "mail.send";
  var permissionPromise = null;
  var permissionState = null;

  function t(key, fallback, params) {
    if (typeof window.gbT === "function") return window.gbT(key, fallback, params);
    if (!params) return fallback;
    return String(fallback).replace(/\{\s*\$?([^{}]+?)\s*\}/g, function (token, name) {
      return Object.prototype.hasOwnProperty.call(params, name)
        ? String(params[name])
        : token;
    });
  }

  function notify(message, kind) {
    if (typeof window.showNotification === "function") {
      window.showNotification(message, kind || "info");
      return;
    }
    if (window.GBShared && window.GBShared.notify) {
      window.GBShared.notify(message, kind || "info");
      return;
    }
    if (window.console && window.console.info) window.console.info(message);
  }

  function authHeaders() {
    try {
      if (window.GBSecurity && typeof window.GBSecurity.buildAuthHeaders === "function") {
        return window.GBSecurity.buildAuthHeaders({});
      }
    } catch (error) {
      /* cookie-only sessions still work with same-origin credentials */
    }
    try {
      if (window.GBShared && window.GBShared.auth &&
          typeof window.GBShared.auth.headers === "function") {
        return window.GBShared.auth.headers();
      }
    } catch (error) {
      /* fall through to the cookie session */
    }
    return {};
  }

  function recipient(value) {
    return String(value == null ? "" : value)
      .replace(/^mailto:/i, "")
      .split(/[,;]/)
      .map(function (part) { return part.trim(); })
      .filter(Boolean)
      .join(", ");
  }

  function readQueue() {
    try {
      var raw = window.sessionStorage.getItem(STORE_KEY);
      if (!raw) return [];
      var parsed = JSON.parse(raw);
      return Array.isArray(parsed) ? parsed : [];
    } catch (error) {
      return [];
    }
  }

  function writeQueue(queue) {
    try {
      if (!queue.length) {
        window.sessionStorage.removeItem(STORE_KEY);
        return;
      }
      window.sessionStorage.setItem(STORE_KEY, JSON.stringify(queue.slice(-20)));
    } catch (error) {
      /* private mode: the in-memory handoff below still covers the same tab */
    }
  }

  function recordLabel(input) {
    var record = input.record || {};
    var label = String(record.label || input.label || input.to || "").trim();
    return label || recipient(input.to);
  }

  function buildDraft(input) {
    var source = input || {};
    var record = source.record || {};
    var label = recordLabel(source);
    var subject = String(source.subject || "").trim();
    var body = String(source.body || "").trim();
    if (!subject) {
      subject = t("mail-record-subject", "About { $label }", { label: label });
    }
    if (!body) {
      body = t("mail-record-context", "Regarding { $label }", { label: label }) + "\n\n";
    }
    return {
      to: recipient(source.to),
      subject: subject,
      body: body,
      record: {
        app: String(record.app || source.app || ""),
        entity: String(record.entity || source.entity || ""),
        id: String(record.id || source.id || ""),
        label: label
      },
      created_at: new Date().toISOString()
    };
  }

  function enqueue(draft) {
    var token = Date.now().toString(36) + "-" + Math.random().toString(36).slice(2, 8);
    var queue = readQueue();
    queue.push({ token: token, draft: draft });
    writeQueue(queue);
    window.__gbMailPendingDraft = draft;
    return token;
  }

  function permissionGranted(data) {
    if (!data || typeof data !== "object") return false;
    var permissions = Array.isArray(data.permissions) ? data.permissions : [];
    var granted = permissions.some(function (permission) {
      var name = String((permission && permission.name) || "").toLowerCase();
      return name === PERMISSION || name === "mail:send:*" || name === "mail.send";
    });
    if (granted) return true;
    var roles = [].concat(data.direct_roles || [], data.group_roles || []);
    var adminRole = roles.some(function (role) {
      var text = String((role && role.name) || "") + " " +
        String((role && role.display_name) || "");
      return /admin/i.test(text);
    });
    if (adminRole) return true;
    try {
      return !!(window.GBAuth && typeof window.GBAuth.isAdmin === "function" &&
        window.GBAuth.isAdmin());
    } catch (error) {
      return false;
    }
  }

  function markPermission(allowed) {
    if (!document.documentElement) return;
    document.documentElement.setAttribute(
      "data-gb-mail-send",
      allowed ? "granted" : "denied"
    );
    window.dispatchEvent(new CustomEvent("gb:mail-send-permission", {
      detail: { allowed: allowed }
    }));
    var buttons = document.querySelectorAll("[data-gb-send-email]");
    if (allowed) {
      Array.prototype.forEach.call(buttons, function (button) {
        if (button.dataset.gbSendEmailHidden !== "1") return;
        delete button.dataset.gbSendEmailHidden;
        button.hidden = false;
        button.setAttribute("aria-disabled", "false");
      });
      return;
    }
    Array.prototype.forEach.call(buttons, function (button) {
      // A record without an address is hidden by its own app; mark only the
      // buttons this gate hides so a late session can restore them.
      if (button.hidden) return;
      button.dataset.gbSendEmailHidden = "1";
      button.hidden = true;
      button.setAttribute("aria-disabled", "true");
    });
  }

  function canSend(force) {
    if (window.__BOT_IS_PUBLIC__ === true) return Promise.resolve(true);
    if (!force && permissionState !== null) return Promise.resolve(permissionState);
    if (!force && permissionPromise) return permissionPromise;
    var ready = window.GBSession && window.GBSession.ready &&
      typeof window.GBSession.ready.then === "function"
      ? window.GBSession.ready.catch(function () { return null; })
      : Promise.resolve(null);
    permissionPromise = ready.then(function () {
      return window.fetch("/api/rbac/my-permissions", {
        method: "GET",
        credentials: "same-origin",
        cache: "no-store",
        headers: authHeaders()
      });
    })
      .then(function (response) {
        if (!response.ok) return false;
        return response.json().then(permissionGranted).catch(function () { return false; });
      })
      .catch(function () { return false; })
      .then(function (allowed) {
        permissionState = allowed;
        permissionPromise = null;
        markPermission(allowed);
        return allowed;
      });
    return permissionPromise;
  }

  function openMail(draft) {
    var token = enqueue(draft);
    var params = { compose: "1", draft: token };
    if (window.WindowManager && typeof window.WindowManager.openDeepLink === "function") {
      window.WindowManager.openDeepLink("mail", params);
      return token;
    }
    if (typeof window.openDeepLink === "function") {
      window.openDeepLink("mail", params);
      return token;
    }
    try {
      window.location.href = "/mail?compose=1&draft=" + encodeURIComponent(token);
    } catch (error) {
      if (window.console && window.console.warn) {
        window.console.warn("[gb-send-email] Mail navigation failed:", error);
      }
    }
    return token;
  }

  function compose(input) {
    var draft = buildDraft(input || {});
    if (!draft.to) {
      notify(t("mail-record-no-recipient", "This record has no email address."), "error");
      return Promise.resolve(false);
    }
    return canSend().then(function (allowed) {
      if (!allowed) {
        notify(t("mail-record-draft-denied", "You do not have permission to send email."), "error");
        return false;
      }
      openMail(draft);
      return true;
    });
  }

  function fromElement(button) {
    if (!button || !button.getAttribute) return null;
    return {
      to: button.getAttribute("data-to") || "",
      subject: button.getAttribute("data-subject") || "",
      record: {
        app: button.getAttribute("data-app") || "",
        entity: button.getAttribute("data-entity") || "",
        id: button.getAttribute("data-record-id") || "",
        label: button.getAttribute("data-record-label") || ""
      }
    };
  }

  document.addEventListener("click", function (event) {
    var target = event.target;
    if (!target || typeof target.closest !== "function") return;
    var button = target.closest("[data-gb-send-email]");
    if (!button) return;
    event.preventDefault();
    if (event.stopPropagation) event.stopPropagation();
    compose(fromElement(button));
  }, true);

  function watchButtons() {
    if (!document.body || !window.MutationObserver) return;
    var observer = new window.MutationObserver(function () {
      if (permissionState === false) markPermission(false);
    });
    observer.observe(document.body, { childList: true, subtree: true });
  }

  window.GBSendEmail = {
    permission: PERMISSION,
    canSend: canSend,
    compose: compose,
    fromElement: fromElement
  };
  window.gbSendRecordEmail = function (button) {
    return compose(fromElement(button) || {});
  };

  // The RBAC probe can race the first `/api/auth` call. A late session answer
  // clears the cached denial and re-evaluates once.
  window.addEventListener("gb:session:ready", function () {
    if (permissionState === true) return;
    permissionState = null;
    canSend(true);
  });

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", function () {
      canSend();
      watchButtons();
    });
  } else {
    canSend();
    watchButtons();
  }
})(window, document);
