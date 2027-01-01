"use strict";

// #4577 — shared publishing UI controller for Campaigns, Social and Video
// review. It resolves a scoped bot id from page context or the API, renders
// the shared capability/receipt component, enqueues per-destination outbox
// requests with idempotency keys, and retries failed destinations only.

(function (window) {
  if (window.GBPublishing) return;
  var Render = window.GBPublishingRender;
  if (!Render) throw new Error("publishing-render.js must load before publishing-client.js");
  var escapeHtml = Render.escapeHtml;
  var isUuid = Render.isUuid;

  function create(options) {
    var opts = options || {};
    var prefix = opts.prefix || "publishing";
    var tr = Render.makeTranslator(prefix);
    var requestJson = Render.makeRequester(opts, tr);
    var host = opts.container || null;
    var listenerBound = false;
    var state = {
      botId: "", botSource: "", botError: "", sourceId: "", capabilities: null,
      connections: [], receipts: [], localErrors: [], selection: {}, keys: {},
      loading: false, loaded: false, status: "", statusKind: "", error: ""
    };

    function setStatus(message, kind) {
      state.status = message || "";
      state.statusKind = kind || "";
      if (host && typeof host.querySelector === "function") {
        var node = host.querySelector("[data-publishing-status]");
        if (node) {
          node.textContent = state.status;
          node.className = "gb-publishing-status-message" + (kind === "error" ? " is-error" : "");
        }
      }
      if (typeof opts.onStatus === "function") opts.onStatus(state.status, kind || "");
    }

    function botUrl(suffix) {
      return "/api/bots/" + encodeURIComponent(state.botId) + "/publishing/" + suffix;
    }

    async function resolveBotId() {
      if (typeof opts.getBotId === "function") {
        var supplied = await opts.getBotId();
        if (isUuid(supplied)) return { id: String(supplied).trim(), source: "option" };
      } else if (isUuid(opts.botId)) {
        return { id: String(opts.botId).trim(), source: "option" };
      }
      // The suite shell can retain the default bot after a workspace switch.
      // Resolve implicit destinations through the authenticated Integrations API.
      try {
        var payload = await requestJson("/api/apps/integrations/context");
        if (isUuid(payload.bot_id)) return { id: String(payload.bot_id).trim(), source: "context" };
        return { id: "", source: "", error: tr("no-workspace", "No active workspace for publishing destinations.") };
      } catch (error) {
        return { id: "", source: "", error: error.message || tr("no-workspace", "No active workspace for publishing destinations.") };
      }
    }

    var generation = 0;
    async function loadReceipts() {
      var current = generation;
      if (!state.botId) return;
      if (!isUuid(state.sourceId)) { state.receipts = []; return; }
      var query = "?source_kind=" + encodeURIComponent(opts.sourceKind || "") +
        "&source_id=" + encodeURIComponent(state.sourceId);
      var payload = await requestJson(botUrl("outbox" + query));
      if (current !== generation) return;
      state.receipts = Array.isArray(payload.items) ? payload.items : [];
    }

    function render() {
      if (!host) return;
      var disabled = state.loading || !state.botId || !!state.botError || !isUuid(state.sourceId) || !state.capabilities;
      var queued = state.receipts.some(function (row) { return row && row.status === "queued"; });
      var content = typeof opts.mediaKind === "function" ? opts.mediaKind() : (opts.mediaKind || "text");
      var title = tr("destinations-title", "Publish to destinations");
      var html = '<div class="gb-publishing-panel">' +
        '<div class="gb-publishing-head"><h3>' + escapeHtml(title) + "</h3>" +
        '<p class="gb-publishing-hint" id="' + escapeHtml(prefix + "-hint") + '">' +
        escapeHtml(tr("destinations-hint", "No contact list required; each destination gets its own receipt.")) + "</p></div>";
      if (state.botError || state.error) {
        html += '<div class="gb-publishing-state is-error" role="alert">' + escapeHtml(state.botError || state.error) + "</div>";
      } else if (!state.capabilities) {
        html += '<p class="gb-publishing-hint">' + escapeHtml(tr("loading", "Loading destinations…")) + "</p>";
      } else {
        html += '<fieldset class="gb-publishing-destinations" aria-describedby="' + escapeHtml(prefix + "-hint") + '">' +
          "<legend>" + escapeHtml(title) + "</legend>" +
          Render.renderDestinations({ capabilities: state.capabilities, connections: state.connections,
            mediaKind: content, selection: state.selection, t: tr, idPrefix: prefix }) + "</fieldset>";
      }
      html += '<div class="gb-publishing-actions">' +
        '<button type="button" class="btn-primary gb-publishing-submit" data-publishing-submit' + (disabled ? " disabled" : "") + ">" +
        escapeHtml(tr("submit", "Publish to selected destinations")) + "</button>" +
        '<button type="button" class="btn-secondary" data-publishing-refresh' + (state.loading || !state.botId ? " disabled" : "") + ">" +
        escapeHtml(tr("refresh", "Refresh receipts")) + "</button>" +
        '<button type="button" class="btn-secondary" data-publishing-process' + (state.loading || !state.botId || !queued ? " disabled" : "") + ">" +
        escapeHtml(tr("process", "Process queued receipts")) + "</button></div>" +
        '<p class="gb-publishing-status-message' + (state.statusKind === "error" ? " is-error" : "") +
        '" id="' + escapeHtml(opts.statusId || prefix + "-status") + '" role="status" aria-live="polite">' +
        escapeHtml(state.status) + "</p>" +
        '<div class="gb-publishing-receipts" data-publishing-receipts aria-live="polite">' +
        Render.renderReceipts({ receipts: state.receipts, localErrors: state.localErrors, t: tr,
          labelFor: function (provider) {
            var cap = Render.capabilityFor(state.capabilities, provider);
            return cap ? (cap.display_name || provider) : provider;
          } }) + "</div></div>";
      host.innerHTML = html;
    }

    async function prepare(sourceId) {
      var current = ++generation;
      var nextSource = String(sourceId == null ? "" : sourceId).trim();
      state.sourceId = nextSource;
      // Recheck the authenticated workspace when a mounted picker is reused.
      state.loaded = false;
      state.capabilities = null;
      state.connections = [];
      state.selection = {};
      state.botId = "";
      state.botError = "";
      state.loading = true;
      state.error = "";
      state.localErrors = [];
      state.receipts = [];
      render();
      try {
        var resolved = await resolveBotId();
        if (current !== generation) return;
        state.botId = resolved.id || "";
        state.botSource = resolved.source || "";
        state.botError = resolved.id ? "" : (resolved.error || tr("no-workspace", "No active workspace for publishing destinations."));
        if (!state.botId) {
          state.capabilities = null;
          setStatus(state.botError, "error");
          return;
        }
        var results = await Promise.all([
          requestJson("/api/apps/integrations/publishing/capabilities"),
          requestJson(botUrl("connections"))
        ]);
        if (current !== generation) return;
        state.capabilities = results[0];
        state.connections = Array.isArray(results[1].items) ? results[1].items : [];
        state.loaded = true;
        if (isUuid(state.sourceId)) await loadReceipts();
        if (current !== generation) return;
        setStatus(tr("ready", "Pick destinations; each gets its own receipt."));
      } catch (error) {
          if (current !== generation) return;
        state.error = error.message || tr("load-error", "Could not load publishing destinations.");
        setStatus(state.error, "error");
      } finally {
        if (current === generation) {
          state.loading = false;
          render();
        }
      }
    }

    function keyFor(destination, sourceId, content) {
      var cacheKey = [state.botId, destination, sourceId, content.media_kind, content.asset_url || "",
        content.caption || "", content.link || "", JSON.stringify(content.metadata || {})].join("|");
      if (!state.keys[cacheKey]) state.keys[cacheKey] = "publish-" + Render.randomUuid();
      return state.keys[cacheKey];
    }

    async function processQueuedRequest() {
      var payload = await requestJson(botUrl("outbox/process"), { method: "POST" });
      return Array.isArray(payload.items) ? payload.items : [];
    }

    async function publishTo(destinations, contentOverride) {
      var current = generation;
      if (state.loading) return null;
      if (!state.botId || state.botError) {
        setStatus(state.botError || tr("no-workspace", "No active workspace for publishing destinations."), "error");
        render();
        return null;
      }
      if (!isUuid(state.sourceId)) {
        setStatus(tr("invalid-source", "This item has no valid source id for publishing."), "error");
        render();
        return null;
      }
      var selected = Array.from(new Set(Array.isArray(destinations) ? destinations : [])).filter(Boolean);
      if (!selected.length) {
        setStatus(tr("pick-destination", "Pick at least one publishing destination."), "error");
        render();
        return null;
      }
      var rawContent = contentOverride !== undefined ? contentOverride
        : (typeof opts.getContent === "function" ? await opts.getContent() : {});
      if (current !== generation || state.loading) return null;
      var content = Render.normalizeContent(rawContent);
      state.loading = true;
      state.localErrors = [];
      setStatus(tr("sending", "Publishing to destinations…"));
      render();
      for (var i = 0; i < selected.length; i += 1) {
        var destination = selected[i];
        var capability = Render.capabilityFor(state.capabilities, destination);
        var connection = Render.connectionFor(state.connections, destination);
        var key = keyFor(destination, state.sourceId, content);
        var localError = "";
        var charLimit = capability
          ? ((content.media_kind === "text" || content.media_kind === "link") && capability.max_text_chars
              ? capability.max_text_chars
              : capability.max_caption_chars)
          : 0;
        if (!capability) localError = tr("unsupported-destination", "Unsupported destination");
        else if (!Render.supportsKind(capability, content.media_kind)) localError = tr("unsupported-media", "Unsupported media");
        else if (content.caption && charLimit && Render.characterCount(content.caption) > charLimit) {
          localError = tr("caption-too-long", "Caption is {count} characters; {destination} allows {limit}.", {
            count: Render.characterCount(content.caption), destination: capability.display_name || destination, limit: charLimit
          });
        } else if ((content.media_kind === "image" || content.media_kind === "video") && !content.asset_url) {
          localError = tr("missing-asset", "Missing media asset.");
        } else if (content.media_kind === "link" && !content.link) {
          localError = tr("missing-asset", "Missing media asset.");
        } else if (content.media_kind === "text" && !String(content.caption || "").trim()) {
          localError = tr("content-required", "Write content before publishing.");
        }
        if (localError) {
          state.localErrors.push({ destination: destination, status: "failed", attempts: 0, error: localError, idempotency_key: key });
          continue;
        }
        var target = connection && connection.target ? connection.target : {};
        var body = {
          source_id: state.sourceId, source_kind: opts.sourceKind || "campaign", destination: destination,
          media_kind: content.media_kind, asset_url: content.asset_url, caption: content.caption,
          link: content.link, target_account: target.account_id || null, target_page: target.page_id || null,
          target_channel: target.channel_id || null, metadata: content.metadata, idempotency_key: key
        };
        try {
          var result = await requestJson(botUrl("outbox"), { method: "POST", body: JSON.stringify(body) });
          if (current !== generation) return null;
          if (result && result.receipt) {
            state.receipts = state.receipts.filter(function (row) { return row.id !== result.receipt.id; });
            state.receipts.unshift(result.receipt);
          }
        } catch (error) {
          if (current !== generation) return null;
          state.localErrors.push({ destination: destination, status: "failed", attempts: 0,
            error: error.message || tr("failed", "Publishing failed."), idempotency_key: key });
        }
      }
      var processError = "";
      try {
        await loadReceipts();
        if (current !== generation) return null;
        if (state.receipts.some(function (row) { return row && row.status === "queued"; })) {
          try {
            await processQueuedRequest();
            if (current !== generation) return null;
            await loadReceipts();
            if (current !== generation) return null;
          } catch (error) {
            if (current !== generation) return null;
            processError = error.message || tr("failed", "Publishing failed.");
          }
        }
      } catch (error) {
        if (current !== generation) return null;
        processError = error.message || tr("load-error", "Could not load publishing destinations.");
      }
      state.loading = false;
      if (processError) setStatus(tr("process-failed", "Could not process queued receipts: {error}", { error: processError }), "error");
      else if (state.localErrors.length) setStatus(state.localErrors[0].error, "error");
      else setStatus(tr("done", "Publishing finished; review each destination receipt."));
      render();
      return { receipts: state.receipts.slice(), localErrors: state.localErrors.slice() };
    }

    async function retry(receiptId) {
      var current = generation;
      if (!receiptId || !state.botId || state.loading) return null;
      state.loading = true;
      setStatus(tr("retrying", "Retrying failed destination…"));
      render();
      var processError = "";
      try {
        var payload = await requestJson(botUrl("outbox/" + encodeURIComponent(receiptId) + "/retry"), { method: "POST", body: "{}" });
        if (current !== generation) return null;
        var destination = payload && payload.receipt ? payload.receipt.destination : "";
        if (destination) {
          state.localErrors = state.localErrors.filter(function (row) { return row.destination !== destination; });
        }
        if (payload && payload.receipt) {
          state.receipts = state.receipts.filter(function (row) { return row.id !== payload.receipt.id; });
          state.receipts.unshift(payload.receipt);
        }
        await loadReceipts();
        if (current !== generation) return null;
        if (state.receipts.some(function (row) { return row && row.status === "queued"; })) {
          try {
            await processQueuedRequest();
            if (current !== generation) return null;
            await loadReceipts();
            if (current !== generation) return null;
          } catch (error) {
            if (current !== generation) return null;
            processError = error.message || tr("failed", "Publishing failed.");
          }
        }
      } catch (error) {
        if (current !== generation) return null;
        state.loading = false;
        setStatus(error.message || tr("retry-error", "Could not retry this receipt."), "error");
        render();
        return null;
      }
      state.loading = false;
      if (processError) setStatus(tr("process-failed", "Could not process queued receipts: {error}", { error: processError }), "error");
      else setStatus(tr("retried", "Retry recorded for the failed destination only."));
      render();
      return state.receipts.slice();
    }

    async function processQueued() {
      var current = generation;
      if (!state.botId || state.loading) return null;
      state.loading = true;
      setStatus(tr("processing", "Processing queued receipts…"));
      render();
      try {
        await processQueuedRequest();
        if (current !== generation) return null;
        await loadReceipts();
        if (current !== generation) return null;
        setStatus(tr("processed", "Queued receipts processed."));
      } catch (error) {
        if (current !== generation) return null;
        setStatus(tr("process-failed", "Could not process queued receipts: {error}", { error: error.message || tr("failed", "Publishing failed.") }), "error");
      } finally {
        if (current === generation) {
          state.loading = false;
          render();
        }
      }
      return state.receipts.slice();
    }

    async function refresh() {
      var current = generation;
      if (!state.botId || state.loading) return null;
      state.loading = true;
      render();
      try {
        await loadReceipts();
        if (current !== generation) return null;
        setStatus(tr("ready", "Pick destinations; each gets its own receipt."));
      } catch (error) {
        if (current !== generation) return null;
        setStatus(error.message || tr("load-error", "Could not load publishing destinations."), "error");
      } finally {
        if (current === generation) {
          state.loading = false;
          render();
        }
      }
      return state.receipts.slice();
    }

    function readSelected() {
      if (!host || typeof host.querySelectorAll !== "function") return [];
      return Array.prototype.map.call(host.querySelectorAll("[data-publishing-destination]:checked"), function (input) {
        return input.value;
      }).filter(function (value) { return value; });
    }

    function bindHost(node) {
      host = node;
      if (!host || listenerBound || typeof host.addEventListener !== "function") return;
      listenerBound = true;
      host.addEventListener("click", function (event) {
        var target = event.target;
        if (!target || typeof target.closest !== "function") return;
        if (target.closest("[data-publishing-submit]")) { event.preventDefault(); publishTo(readSelected()); return; }
        if (target.closest("[data-publishing-refresh]")) { event.preventDefault(); refresh(); return; }
        if (target.closest("[data-publishing-process]")) { event.preventDefault(); processQueued(); return; }
        var retryBtn = target.closest("[data-publishing-retry]");
        if (retryBtn) { event.preventDefault(); retry(retryBtn.getAttribute("data-publishing-retry")); }
      });
      host.addEventListener("change", function (event) {
        var target = event.target;
        if (!target || !target.getAttribute || target.getAttribute("data-publishing-destination") === null) return;
        state.selection[target.value] = !!target.checked;
      });
    }

    function mount(node) {
      bindHost(node);
      render();
      return controller;
    }

    var controller = {
      state: state, mount: mount, prepare: prepare, render: render, refresh: refresh,
      publishTo: publishTo, retry: retry, processQueued: processQueued,
      resolveBotId: resolveBotId, t: tr
    };
    if (host) bindHost(host);
    return controller;
  }

  window.GBPublishing = {
    version: 1, isUuid: isUuid, randomUuid: Render.randomUuid, escapeHtml: escapeHtml,
    resolveBotIdFromPage: Render.resolveBotIdFromPage, renderDestinations: Render.renderDestinations,
    renderReceipts: Render.renderReceipts, makeTranslator: Render.makeTranslator,
    capabilityFor: Render.capabilityFor, connectionFor: Render.connectionFor, create: create
  };
})(window);
