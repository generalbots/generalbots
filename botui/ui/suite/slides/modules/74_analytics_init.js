"use strict";
(function (window) {
  var A = window.GBSlidesAnalytics = window.GBSlidesAnalytics || {};
  var bound = false;

  A.open = A.open || {};

  A.open.console = function () {
    var state = A.init();
    var dialog = A.openDialog({
      titleKey: "slides-analytics-console-title",
      titleFallback: "Audience console (local preview)",
      onBuild: function (api) { A.panels.console(api, state); }
    });
    return dialog;
  };

  A.open.report = function () { return openPanel("slides-analytics-report-title",
    "Presentation analytics (local report)", A.panels.report); };
  A.open.qa = function () { return openPanel("slides-analytics-qa-title",
    "Audience Q&A (local)", A.panels.qa); };
  A.open.polls = function () { return openPanel("slides-analytics-polls-title",
    "Polls (local)", A.panels.polls); };
  A.open.follow = function () { return openPanel("slides-analytics-follow-title",
    "Follow-along (simulated)", A.panels.follow); };
  A.open.export = function () { return openPanel("slides-analytics-export-title",
    "Export and retention", A.panels.export); };

  function openPanel(titleKey, titleFallback, render) {
    var state = A.init();
    return A.openDialog({
      titleKey: titleKey,
      titleFallback: titleFallback,
      onBuild: function (api) { render(api, state); }
    });
  }

  A.open.tools = function () {
    var dialog = A.openDialog({
      titleKey: "slides-analytics-tools",
      titleFallback: "Audience tools",
      onBuild: function (api) {
        api.body.appendChild(A.localNote());
        [["slides-analytics-section-report", "Analytics report", "report"],
          ["slides-analytics-section-qa", "Q&A", "qa"],
          ["slides-analytics-section-polls", "Polls", "polls"],
          ["slides-analytics-section-follow", "Follow-along", "follow"],
          ["slides-analytics-section-export", "Export", "export"]].forEach(function (entry) {
          api.body.appendChild(A.button(entry[0], entry[1], function () {
            dialog.close();
            A.open[entry[2]]();
          }, "menu"));
        });
        api.addButton("slides-analytics-close", "Close", function () { dialog.close(); });
      }
    });
    return dialog;
  };

  function markSimulated(state) {
    // #3505 — a local follow-along preview is not a live audience. Never seed
    // devices on boot: until a real feed answers, the console must report
    // unavailable/disconnected rather than inventing a connected audience.
    if (!state.follow) state.follow = { presenterSlide: 0, devices: [] };
    state.follow.mode = "simulated";
    state.follow.liveFeed = false;
    return state.follow;
  }

  var verifiedSeq = 0;

  function unavailableState(reason, deckId, error) {
    return {
      status: "unavailable",
      items: [],
      pages: 0,
      partial: false,
      error: error || "",
      reason: reason || "unavailable",
      deckId: deckId || "",
      fetchedAt: Date.now(),
      aggregate: null,
      summary: null,
      sourceMode: ""
    };
  }

  var verifiedClient = null;
  function ensureVerifiedClient() {
    if (verifiedClient) return verifiedClient;
    if (typeof window.Worker !== "function" || !window.GBSlidesAnalyticsClient ||
        typeof window.GBSlidesAnalyticsClient.createWorker !== "function") {
      return null;
    }
    try {
      verifiedClient = window.GBSlidesAnalyticsClient.createWorker({
        workerUrl: A.VERIFIED_ANALYTICS_WORKER
      });
    } catch (error) {
      verifiedClient = null;
    }
    A.verifiedClient = verifiedClient;
    return verifiedClient;
  }

  function scheduleVerifiedSummary(seq, deckId, aggregate) {
    if (!aggregate) return;
    var client = ensureVerifiedClient();
    if (!client) {
      if (A.verified && seq === verifiedSeq) A.verified.sourceMode = "native";
      return;
    }
    var record = client.summarize(aggregate, seq, function (done) {
      if (!done || done.stale || seq !== verifiedSeq) return;
      if (!A.verified || A.verified.deckId !== deckId) return;
      if (!done.summary || !done.summary.ok) return;
      A.verified.summary = done.summary;
      A.verified.sourceMode = done.mode || done.source || "worker";
      renderVerifiedHosts();
    });
    if (seq === verifiedSeq && A.verified) {
      A.verified.sourceMode = record.mode || record.source || "native";
    }
  }

  function fetchJson(url, fetchFn) {
    var opts = {
      headers: { Accept: "application/json" },
      credentials: "same-origin",
      cache: "no-store"
    };
    var call = fetchFn;
    if (typeof call !== "function") {
      if (window.GBSession && typeof window.GBSession.fetch === "function") {
        call = function (target, options) { return window.GBSession.fetch(target, options); };
      } else {
        call = function (target, options) { return window.fetch(target, options); };
      }
    }
    var request;
    try {
      request = call(url, opts);
    } catch (error) {
      request = Promise.reject(error);
    }
    return Promise.resolve(request).then(function (res) {
      var status = A.num(res && res.status, 0);
      if (status === 400 || status === 401 || status === 403 || status === 404) {
        return { ok: false, status: status, body: null };
      }
      return Promise.resolve(res && typeof res.json === "function" ? res.json() : res)
        .catch(function () { return null; })
        .then(function (body) {
          return { ok: !!(res && res.ok), status: status, body: body };
        });
    });
  }

  // #4853 — only successful server readings populate verified counts. A local
  // demo event, a client-authored activity row or a failed request is never
  // converted into a verified share-link view.
  A.fetchVerified = function (options) {
    options = options || {};
    var deckId = A.validVerifiedDeckId(
      options.deckId === undefined ? A.deckId() : options.deckId);
    var seq = ++verifiedSeq;
    if (!deckId) {
      A.verified = unavailableState("no-deck", "", "");
      renderVerifiedHosts();
      return Promise.resolve(A.verified);
    }
    A.verified = {
      status: "loading",
      items: [],
      pages: 0,
      partial: false,
      error: "",
      reason: "",
      deckId: deckId,
      fetchedAt: 0,
      aggregate: null,
      summary: null,
      sourceMode: ""
    };
    renderVerifiedHosts();
    var items = [];
    var maxPages = A.VERIFIED_MAX_PAGES || 50;

    function done(pages, partial) {
      if (seq !== verifiedSeq) return A.verified;
      A.verified = {
        status: "ready",
        items: items,
        pages: pages,
        partial: partial,
        error: "",
        reason: "",
        deckId: deckId,
        fetchedAt: Date.now(),
        aggregate: null,
        summary: null,
        sourceMode: "native"
      };
      renderVerifiedHosts();
      return A.verified;
    }

    function doneAggregate(aggregate, pages, partial) {
      if (seq !== verifiedSeq) return A.verified;
      var status = aggregate.status === "disabled" ? "disabled" :
        (aggregate.status === "unavailable" ? "unavailable" : "ready");
      A.verified = {
        status: status,
        items: [],
        pages: pages,
        partial: partial || !!aggregate.partial,
        error: "",
        reason: aggregate.reason || "",
        deckId: deckId,
        fetchedAt: Date.now(),
        aggregate: aggregate,
        summary: null,
        sourceMode: "native"
      };
      scheduleVerifiedSummary(seq, deckId, aggregate);
      renderVerifiedHosts();
      return A.verified;
    }

    function unavailable(response, error) {
      if (seq !== verifiedSeq) return A.verified;
      var status = response ? response.status : 0;
      var reason = status === 401 ? "signin" :
        (status === 403 ? "restricted" : (status === 400 || status === 404 ? "no-deck" : "unavailable"));
      A.verified = unavailableState(reason, deckId, error || "");
      renderVerifiedHosts();
      return A.verified;
    }

    function page(before, pages) {
      if (seq !== verifiedSeq) return Promise.resolve(A.verified);
      return fetchJson(A.verifiedActivityUrl(deckId, before), options.fetch).then(function (response) {
        if (seq !== verifiedSeq) return A.verified;
        if (!response || !response.ok || !response.body ||
            (typeof response.body !== "object")) {
          return unavailable(response, "");
        }
        if (!Array.isArray(response.body)) {
          var aggregate = A.buildVerifiedAggregate(response.body);
          if (!aggregate) return unavailable(response, "");
          pages += 1;
          return doneAggregate(aggregate, pages, !!response.body.partial);
        }
        var batch = response.body;
        items = items.concat(batch);
        pages += 1;
        var last = batch.length ? batch[batch.length - 1] : null;
        var cursor = last && last.created_at ? String(last.created_at) : "";
        var fullPage = batch.length >= A.VERIFIED_ACTIVITY_PAGE;
        if (fullPage && cursor && cursor !== before && pages < maxPages) {
          return page(cursor, pages);
        }
        return done(pages, fullPage && !!cursor && pages >= maxPages);
      }, function (error) {
        return unavailable(null, error && error.message ? error.message : "");
      });
    }

    return page("", 0);
  };

  function verifiedReason(key) {
    if (key.reason === "signin") {
      return ["slides-analytics-verified-signin",
        "Sign in to see verified share-link views."];
    }
    if (key.reason === "restricted") {
      return ["slides-analytics-verified-restricted",
        "Only this deck's owner or collaborators can see verified share-link views."];
    }
    if (key.reason === "no-deck") {
      return ["slides-analytics-verified-no-deck",
        "Open a saved deck to see verified share-link views."];
    }
    return ["slides-analytics-verified-unavailable",
      "Verified share-link views are unavailable right now."];
  }

  A.renderVerifiedHost = function (host) {
    if (!host) return;
    var source = A.verified || A.freshVerified();
    var summary = A.summarizeVerified(source);
    host.textContent = "";
    var section = A.section("slides-analytics-verified-title", "Verified share-link views");
    section.setAttribute("role", "status");
    section.setAttribute("aria-live", "polite");
    section.setAttribute("data-sa-verified-state", source.status || "idle");
    section.appendChild(A.el("p", "sa-hint", "slides-analytics-verified-note",
      "Recorded by the server when a shared link opens this deck; kept separate from the local demo analytics."));
    if (source.status === "idle" || source.status === "loading") {
      section.appendChild(A.el("p", "sa-hint", "slides-analytics-verified-loading",
        "Loading verified share-link views…"));
    } else if (source.status === "disabled") {
      section.appendChild(A.el("p", "sa-hint", "slides-analytics-verified-disabled",
        "Measurement is off for this deck. No verified views are being recorded."));
    } else if (source.status === "ready" || source.status === "empty") {
      section.appendChild(A.metric("slides-analytics-verified-views",
        "Verified share-link views", summary.views));
      section.appendChild(A.metric("slides-analytics-verified-sessions",
        "Verified sessions", summary.sessions));
      section.appendChild(A.metric("slides-analytics-verified-slide-entries",
        "Slide entries", summary.slideEntries));
      var none = A.tr("slides-analytics-verified-none", "None");
      section.appendChild(A.metric("slides-analytics-verified-first",
        "First verified view", summary.firstView || none));
      section.appendChild(A.metric("slides-analytics-verified-last",
        "Last verified view", summary.lastView || none));
      if (Array.isArray(summary.perSlide) && summary.perSlide.length &&
          typeof A.listRow === "function") {
        var perSlide = A.section("slides-analytics-verified-per-slide",
          "Entries by slide");
        summary.perSlide.forEach(function (row) {
          perSlide.appendChild(A.listRow([
            A.text("sa-list-cell", A.tr("slides-analytics-follow-slide",
              "Slide { $n }", { n: row.order + 1 })),
            A.text("sa-list-cell", A.tr("slides-analytics-verified-slide-entries",
              "Slide entries") + ": " + row.entries),
            A.text("sa-list-cell", A.tr("slides-analytics-verified-sessions",
              "Verified sessions") + ": " + row.sessions)
          ]));
        });
        section.appendChild(perSlide);
      }
      if (!summary.views) {
        section.appendChild(A.el("p", "sa-hint", "slides-analytics-verified-empty",
          "No verified share-link views yet."));
      }
      if (summary.partial) {
        section.appendChild(A.el("p", "sa-hint", "slides-analytics-verified-partial",
          "More activity exists than could be counted; the total may be incomplete."));
      }
    } else {
      var fallback = verifiedReason(source);
      section.appendChild(A.el("p", "sa-hint", fallback[0], fallback[1]));
      section.appendChild(A.button("slides-analytics-verified-retry", "Retry", function () {
        A.fetchVerified();
      }));
    }
    host.appendChild(section);
  };

  function renderVerifiedHosts() {
    if (typeof document === "undefined" || typeof document.querySelectorAll !== "function") return;
    var hosts = document.querySelectorAll("[data-sa-verified-host]");
    for (var i = 0; i < hosts.length; i += 1) A.renderVerifiedHost(hosts[i]);
  }

  function appendVerified(api, state) {
    var host = document.createElement("div");
    host.className = "sa-verified";
    host.setAttribute("data-sa-verified-host", "1");
    api.body.appendChild(host);
    A.renderVerifiedHost(host);
    var deckId = A.verifiedDeckId();
    var age = Date.now() - A.num(A.verified && A.verified.fetchedAt, 0);
    var sameDeck = !!deckId && A.verified && A.verified.deckId === deckId;
    var staleReady = A.verified && A.verified.status === "ready" && age > 15000;
    var retryUnavailable = A.verified && A.verified.status === "unavailable" && age > 5000;
    if (A.verified.status === "idle" || !sameDeck || staleReady || retryUnavailable) {
      A.fetchVerified();
    }
  }

  function wrapVerifiedPanel(name) {
    var base = A.panels && A.panels[name];
    if (typeof base !== "function" || base.__saVerifiedWrapped) return;
    var wrapped = function (api, state) {
      base(api, state);
      appendVerified(api, state);
    };
    wrapped.__saVerifiedWrapped = true;
    A.panels[name] = wrapped;
  }

  wrapVerifiedPanel("console");
  wrapVerifiedPanel("report");

  function bind() {
    if (bound) return;
    var consoleButton = document.getElementById("slAnalyticsConsoleBtn");
    var toolsButton = document.getElementById("slAnalyticsToolsBtn");
    if (!consoleButton && !toolsButton) return;
    bound = true;
    if (consoleButton) {
      consoleButton.addEventListener("click", function () { A.open.console(); });
    }
    if (toolsButton) {
      toolsButton.addEventListener("click", function () { A.open.tools(); });
    }
  }

  A.initUI = function () {
    var state = A.init();
    if (state.console && state.console.startedAt === A.BASE_TS) {
      state.console.startedAt = Date.now();
    }
    markSimulated(state);
    A.save(state);
    bind();
  };

  if (typeof document !== "undefined") {
    if (document.readyState === "loading") {
      document.addEventListener("DOMContentLoaded", A.initUI);
    } else {
      A.initUI();
    }
  }
})(typeof window !== "undefined" ? window : globalThis);
