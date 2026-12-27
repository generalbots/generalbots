"use strict";

/**
 * #4690 — renders the real Sheets save, source-update and calculation status.
 *
 * The model in `05a1_save_status_model.js` normalises the save reply and
 * `/api/sheet/save-status`; this module paints a dismissible status strip above
 * the grid, polls while a write-back is pending retry, and exposes the
 * read-only copy action without claiming a write that did not happen.
 *
 * Every user-facing string goes through `SheetI18n.t()`/`gbT()` with keys in
 * `botlib/locales/<locale>/sheet-save-status.ftl`.
 */
(function () {
  var BAR_ATTR = "data-sheet-save-status";
  var POLL_MIN_MS = 250;
  var POLL_MAX_MS = 5000;

  function model() {
    return window.SheetSaveStatusModel || null;
  }

  function t(key, fallback, params) {
    var text = fallback || key;
    if (window.SheetI18n && typeof window.SheetI18n.t === "function") {
      text = window.SheetI18n.t(key, fallback || key, params);
    } else if (typeof window.gbT === "function") {
      text = window.gbT(key, fallback || key, params);
    } else if (params) {
      Object.keys(params).forEach(function (name) {
        var pattern = new RegExp("\\{\\s*\\$?\\s*" + name + "\\s*\\}", "g");
        text = String(text).replace(pattern, String(params[name]));
      });
    }
    return String(text || key);
  }

  function bodyOf(ctx) {
    if (ctx && ctx.nodeType === 1) return ctx;
    if (!ctx) {
      var D = window.SheetDefaults;
      ctx = D && typeof D.getActiveSheetInstance === "function"
        ? D.getActiveSheetInstance()
        : null;
    }
    if (ctx && ctx.body && ctx.body.nodeType === 1) return ctx.body;
    if (ctx && ctx.inst && ctx.inst.body && ctx.inst.body.nodeType === 1) return ctx.inst.body;
    if (ctx && ctx.windowId && typeof document !== "undefined" && document.getElementById) {
      var byWindow = document.getElementById("window-body-" + ctx.windowId);
      if (byWindow) return byWindow;
    }
    return null;
  }

  function hostOf(ctx, opts) {
    if (opts && opts.host) return opts.host;
    var body = bodyOf(ctx);
    if (body && typeof body.querySelector === "function") {
      var content = body.querySelector("#sheet-content");
      if (content) return content;
    }
    if (body) return body;
    if (typeof document !== "undefined" && document.getElementById) {
      return document.getElementById("sheet-content") || document.body || null;
    }
    return null;
  }

  function el(tag, className) {
    var node = document.createElement(tag);
    if (className) node.className = className;
    return node;
  }

  function textLine(className, text) {
    var node = el("div", className);
    node.textContent = text;
    return node;
  }

  function clearChildren(node) {
    while (node.firstChild) node.removeChild(node.firstChild);
  }

  function specText(spec) {
    if (!spec) return "";
    if (spec.key) return t(spec.key, spec.fallback, spec.params);
    return spec.text || "";
  }

  function stopTimer(bar) {
    if (bar && bar.__sheetSaveStatusTimer != null) {
      clearTimeout(bar.__sheetSaveStatusTimer);
      bar.__sheetSaveStatusTimer = null;
    }
  }

  function clearHost(host) {
    if (!host) return;
    var bar = host.__sheetSaveStatusBar;
    if (bar) {
      stopTimer(bar);
      if (bar.parentNode) bar.parentNode.removeChild(bar);
    }
    host.__sheetSaveStatusBar = null;
    host.__sheetSaveStatusState = null;
  }

  function hasStatusPayload(response) {
    if (!response || typeof response !== "object") return false;
    return !!(response.source_update
      || response.write_back
      || response.calculation
      || response.model_saved === true
      || response.success === true);
  }

  function report(response, ctx, opts) {
    var options = opts || {};
    if (!hasStatusPayload(response)) return null;
    var M = model();
    if (!M) return null;
    var host = hostOf(ctx, options);
    if (!host) return null;
    var source = M.normalizeSourceUpdate(response);
    var calc = M.normalizeCalculation(response);
    var id = M.sheetIdOf(response, ctx);
    var bar = host.__sheetSaveStatusBar;
    if (!bar || !bar.parentNode) {
      bar = el("div", "sheet-save-status");
      bar.setAttribute(BAR_ATTR, "1");
      bar.setAttribute("role", "status");
      bar.setAttribute("aria-live", "polite");
      bar.setAttribute("aria-atomic", "true");
      bar.__sheetSaveStatusHost = host;
      if (typeof host.insertBefore === "function") {
        host.insertBefore(bar, host.firstChild || null);
      } else {
        host.appendChild(bar);
      }
      host.__sheetSaveStatusBar = bar;
    }
    stopTimer(bar);
    bar.className = "sheet-save-status " + M.sourceTone(source);
    bar.setAttribute("data-source-update", source.state);
    bar.setAttribute("data-calculation", calc.state);
    bar.setAttribute("data-verified-fresh", calc.verified_fresh ? "true" : "false");
    if (id) bar.setAttribute("data-sheet-id", id);
    else bar.removeAttribute("data-sheet-id");
    clearChildren(bar);

    var head = el("div", "sheet-save-status-head");
    var title = el("span", "sheet-save-status-title");
    title.textContent = specText(M.sourceTitleSpec(source));
    head.appendChild(title);
    var dismiss = el("button", "sheet-save-status-dismiss");
    dismiss.type = "button";
    dismiss.textContent = "×";
    var dismissLabel = t("sheet-save-status-dismiss", "Dismiss save status");
    dismiss.setAttribute("aria-label", dismissLabel);
    dismiss.setAttribute("title", dismissLabel);
    dismiss.addEventListener("click", function () {
      clearHost(bar.__sheetSaveStatusHost || host);
    });
    head.appendChild(dismiss);
    bar.appendChild(head);

    var body = el("div", "sheet-save-status-body");
    M.sourceLines(source).forEach(function (spec) {
      var text = specText(spec);
      if (text) body.appendChild(textLine("sheet-save-status-line", text));
    });
    var calcNode = textLine("sheet-save-status-calc", specText(M.calculationSpec(calc)));
    calcNode.setAttribute("data-calculation-state", calc.state);
    if (calc.reason) calcNode.setAttribute("data-calculation-reason", calc.reason);
    if (calc.state === "not_checked") calcNode.setAttribute("data-calculation-retryable", calc.retryable ? "true" : "false");
    calcNode.setAttribute("data-verified-fresh", calc.verified_fresh ? "true" : "false");
    body.appendChild(calcNode);
    bar.appendChild(body);

    if (source.copy_action && source.copy_action.action === "save_copy") {
      var button = el("button", "sheet-save-status-copy-action");
      button.type = "button";
      button.textContent = t("sheet-save-status-copy-action", "Save a copy…");
      button.setAttribute("aria-label", t(
        "sheet-save-status-copy-action-label",
        "Save a copy to { $path }",
        { path: source.copy_action.destination || "" },
      ));
      button.addEventListener("click", function () {
        copyAction(source, response, ctx, bar, button);
      });
      bar.appendChild(button);
    }

    host.__sheetSaveStatusState = { response: response, ctx: ctx, opts: options };
    if (source.state === "pending_retry" && options.schedule !== false) {
      schedulePoll(bar, id, source, ctx, options);
    }
    return bar;
  }

  function schedulePoll(bar, id, source, ctx, opts) {
    if (!id || typeof setTimeout !== "function") return;
    var delay = (source.retry && source.retry.next_retry_in_ms) || 1000;
    delay = Number(delay);
    if (!isFinite(delay) || delay < 0) delay = 1000;
    delay = Math.max(POLL_MIN_MS, Math.min(delay, POLL_MAX_MS));
    stopTimer(bar);
    bar.__sheetSaveStatusTimer = setTimeout(function () {
      bar.__sheetSaveStatusTimer = null;
      if (!bar.parentNode) return;
      refresh(id, ctx, opts, bar);
    }, delay);
  }

  function refresh(id, ctx, opts, expectedBar) {
    var M = model();
    if (!M || !M.isRealSheetId(id) || typeof fetch !== "function") {
      return Promise.resolve(null);
    }
    var url = "/api/sheet/save-status?id=" + encodeURIComponent(String(id));
    var requestOptions = { credentials: "same-origin" };
    var request = window.GBSession && typeof window.GBSession.fetch === "function"
      ? window.GBSession.fetch(url, requestOptions)
      : fetch(url, requestOptions);
    return Promise.resolve(request).then(function (response) {
      if (!response || !response.ok) return null;
      return response.json();
    }).then(function (body) {
      if (!body) return null;
      if (expectedBar && !expectedBar.parentNode) return null;
      // #4690 — a passive open refresh with no persisted marker answers
      // `no_target`; do not paint a misleading "no source" strip on every load.
      if (!expectedBar && body.write_back && body.write_back.state === "no_target") {
        return null;
      }
      var nextOpts = {};
      Object.keys(opts || {}).forEach(function (key) { nextOpts[key] = opts[key]; });
      if (expectedBar && expectedBar.__sheetSaveStatusHost) {
        nextOpts.host = expectedBar.__sheetSaveStatusHost;
      }
      return report(body, ctx, nextOpts);
    }).catch(function () { return null; });
  }

  function notify(message, isError) {
    if (typeof window.sheetNotify === "function") {
      window.sheetNotify(message, isError);
    }
  }

  function copyFailure(bar, reason, code, body) {
    if (bar) bar.setAttribute("data-copy-error", code || "copy_failed");
    var M = model();
    var spec = M && typeof M.copyErrorSpec === "function"
      ? M.copyErrorSpec(code, body || {}, reason)
      : { key: "sheet-save-status-copy-failed", fallback: "Could not save a copy: { $reason }", params: { reason: reason || "" } };
    var message = t(spec.key, spec.fallback, spec.params);
    if (bar) {
      var bodyNode = bar.querySelector ? bar.querySelector(".sheet-save-status-body") : null;
      if (bodyNode) {
        var old = bodyNode.querySelector ? bodyNode.querySelector(".sheet-save-status-copy-error") : null;
        if (old && old.parentNode) old.parentNode.removeChild(old);
        var line = el("div", "sheet-save-status-line is-error sheet-save-status-copy-error");
        line.textContent = message;
        bodyNode.appendChild(line);
      }
    }
    notify(message, true);
  }

  function copyAction(source, response, ctx, bar, button) {
    var action = source.copy_action || {};
    var M = model();
    var detail = {
      action: action.action || "save_copy",
      destination: action.destination || "",
      reason: action.reason || "source_read_only",
      sheetId: M ? M.sheetIdOf(response, ctx) : "",
      source_update: source,
    };
    var handled = false;
    if (typeof window.GBSheetSaveCopy === "function") {
      try {
        if (window.GBSheetSaveCopy(detail) !== false) handled = true;
      } catch (error) {
        if (typeof console !== "undefined" && console.error) {
          console.error("sheet save copy action failed", error);
        }
      }
    }
    if (!handled) {
      var event = null;
      if (typeof window.CustomEvent === "function") {
        event = new window.CustomEvent("gb-sheet-save-copy", {
          detail: detail,
          bubbles: true,
          cancelable: true,
        });
      } else if (typeof window.Event === "function") {
        event = new window.Event("gb-sheet-save-copy", { bubbles: true, cancelable: true });
        event.detail = detail;
      }
      if (event) {
        var target = bar && typeof bar.dispatchEvent === "function" ? bar : window;
        if (target && typeof target.dispatchEvent === "function") {
          target.dispatchEvent(event);
          if (event.defaultPrevented) handled = true;
        }
      }
    }
    if (handled) return Promise.resolve({ ok: true, handled: true, detail: detail });
    if (!M || !M.isRealSheetId(detail.sheetId)) {
      copyFailure(bar, "", "sheet_id_required", {});
      return Promise.resolve({ ok: false, error: "sheet_id_required" });
    }
    var hasFetch = typeof fetch === "function"
      || (window.GBSession && typeof window.GBSession.fetch === "function");
    if (!hasFetch) {
      notify(t(
        "sheet-save-status-copy-network",
        "Could not reach the server to save the copy.",
      ), true);
      return Promise.resolve({ ok: false, error: "network_error" });
    }
    if (button) {
      button.disabled = true;
      button.setAttribute("aria-busy", "true");
    }
    function restore() {
      if (!button) return;
      button.disabled = false;
      button.removeAttribute("aria-busy");
    }
    var options = {
      method: "POST",
      credentials: "same-origin",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ id: String(detail.sheetId), destination: detail.destination }),
    };
    var request = window.GBSession && typeof window.GBSession.fetch === "function"
      ? window.GBSession.fetch("/api/sheet/save-copy", options)
      : fetch("/api/sheet/save-copy", options);
    return Promise.resolve(request).then(function (res) {
      return Promise.resolve(res && typeof res.json === "function" ? res.json() : null)
        .catch(function () { return null; })
        .then(function (body) { return { res: res || {}, body: body || {} }; });
    }).then(function (outcome) {
      restore();
      var res = outcome.res;
      var body = outcome.body;
      if (!res.ok || body.success === false) {
        var reason = body.error || body.message || (res.status ? String(res.status) : "");
        copyFailure(bar, reason, body.code, body);
        return { ok: false, body: body, status: res.status };
      }
      var copy = body.copy || {};
      var destination = copy.destination || detail.destination;
      if (bar) {
        bar.removeAttribute("data-copy-error");
        bar.setAttribute("data-copy-saved", destination);
        bar.removeAttribute("data-copy-error");
        var oldErr = bar.querySelector ? bar.querySelector(".sheet-save-status-copy-error") : null;
        if (oldErr && oldErr.parentNode) oldErr.parentNode.removeChild(oldErr);
        var bodyNode = bar.querySelector ? bar.querySelector(".sheet-save-status-body") : null;
        if (bodyNode) {
          var line = el("div", "sheet-save-status-line sheet-save-status-copy-saved");
          line.textContent = t(
            "sheet-save-status-copy-saved",
            "Saved a copy to { $path }",
            { path: destination },
          );
          bodyNode.appendChild(line);
        }
      }
      notify(t(
        "sheet-save-status-copy-saved",
        "Saved a copy to { $path }",
        { path: destination },
      ), false);
      return { ok: true, body: body, destination: destination };
    }).catch(function (error) {
      restore();
      if (bar) bar.setAttribute("data-copy-error", "network_error");
      notify(t(
        "sheet-save-status-copy-network",
        "Could not reach the server to save the copy.",
      ), true);
      return { ok: false, error: error && error.message ? error.message : "network_error" };
    });
  }

  function clear(ctx, opts) {
    var options = opts || {};
    var host = options.host || hostOf(ctx, options);
    clearHost(host);
  }

  window.SheetSaveStatus = {
    report: report,
    render: report,
    refresh: function (id, ctx, opts) { return refresh(id, ctx, opts, null); },
    clear: clear,
    normalize: function (response) {
      var M = model();
      return M ? M.normalize(response) : null;
    },
  };

  if (typeof window.addEventListener === "function") {
    window.addEventListener("gb-sheet-locale", function () {
      var bars = (typeof document !== "undefined" && document.querySelectorAll)
        ? document.querySelectorAll("[" + BAR_ATTR + "]")
        : [];
      Array.prototype.forEach.call(bars, function (bar) {
        var host = bar.__sheetSaveStatusHost;
        var saved = host && host.__sheetSaveStatusState;
        if (!saved) return;
        var opts = {};
        Object.keys(saved.opts || {}).forEach(function (key) { opts[key] = saved.opts[key]; });
        opts.host = host;
        report(saved.response, saved.ctx, opts);
      });
    });
  }
})();
