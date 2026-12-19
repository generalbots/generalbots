"use strict";
/* #3609 — shared live-view controller.

   Live surfaces must stay readable while data keeps arriving:
   * Pause stops view updates, not the feed: callers keep fetching and hand the
     latest payload to offer(); it is folded into one pending indicator.
   * Lists are rendered with withList(), which keeps the focused row/action and
     the visible anchor row in place when items are inserted or reordered.
   * Announcements are batched and deduplicated. Only critical service states
     are assertive; clocks, elapsed seconds, graph repaints and stream frames
     are never announced by themselves.
   * prefers-reduced-motion is honoured by the CSS contract and exposed here. */
(function (window, document) {
  if (window.GBLiveUpdates) return;

  var ANNOUNCER_ID = "gb-live-announcer";
  var BATCH_MS = 350;
  var DEDUPE_MS = 5000;
  var outbox = [];
  var batchTimer = null;
  var lastText = "";
  var lastAt = 0;

  function t(key, fallback, params) {
    if (typeof window.gbT === "function") {
      var value = window.gbT(key, fallback, params);
      if (value != null && value !== key) return String(value);
    }
    var text = String(fallback == null ? key : fallback);
    if (params && typeof params === "object") {
      Object.keys(params).forEach(function (name) {
        text = text.split("{" + name + "}").join(String(params[name]));
      });
    }
    return text;
  }

  function ensureAnnouncer() {
    var region = document.getElementById("gb-aria-live") || document.getElementById(ANNOUNCER_ID);
    if (region) return region;
    region = document.createElement("div");
    region.id = ANNOUNCER_ID;
    region.setAttribute("role", "status");
    region.setAttribute("aria-live", "polite");
    region.setAttribute("aria-atomic", "true");
    region.style.cssText =
      "position:absolute;width:1px;height:1px;overflow:hidden;clip:rect(0 0 0 0);" +
      "clip-path:inset(50%);white-space:nowrap;";
    document.body.appendChild(region);
    return region;
  }

  function write(text, assertive) {
    var region = ensureAnnouncer();
    region.setAttribute("aria-live", assertive ? "assertive" : "polite");
    region.textContent = "";
    window.setTimeout(function () {
      region.textContent = String(text);
    }, 30);
  }

  function flush() {
    if (batchTimer) {
      window.clearTimeout(batchTimer);
      batchTimer = null;
    }
    if (!outbox.length) return;
    var messages = outbox;
    outbox = [];
    var text;
    if (messages.length <= 2) {
      text = messages.join(" · ");
    } else {
      text = messages.slice(0, 2).join(" · ") + " · " +
        t("live-updates-more", "+{count} more", { count: messages.length - 2 });
    }
    lastText = text;
    lastAt = Date.now();
    write(text, false);
  }

  function announce(text, priority, options) {
    var value = String(text == null ? "" : text).trim();
    if (!value) return;
    var opts = options || {};
    var now = Date.now();
    var assertive = priority === "critical" || priority === "assertive";
    if (assertive) {
      if (batchTimer) {
        window.clearTimeout(batchTimer);
        batchTimer = null;
      }
      outbox = [];
      lastText = value;
      lastAt = now;
      write(value, true);
      return;
    }
    var dedupe = opts.dedupeMs == null ? DEDUPE_MS : Number(opts.dedupeMs);
    if (value === lastText && now - lastAt < dedupe) return;
    if (outbox.length && outbox[outbox.length - 1] === value) return;
    outbox.push(value);
    if (batchTimer) window.clearTimeout(batchTimer);
    batchTimer = window.setTimeout(flush, opts.batchMs == null ? BATCH_MS : Number(opts.batchMs));
  }

  function prefersReducedMotion() {
    return !!(window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches);
  }

  function firstFocusable(row) {
    if (!row) return null;
    return row.querySelector("button, a[href], input, select, textarea, [tabindex]") || row;
  }

  function findRow(list, key) {
    if (!list) return null;
    var rows = list.querySelectorAll("[data-live-key]");
    for (var i = 0; i < rows.length; i += 1) {
      if (rows[i].getAttribute("data-live-key") === String(key)) return rows[i];
    }
    return null;
  }

  function captureList(list) {
    var snapshot = {
      key: null,
      action: null,
      wantsFocus: false,
      scrollTop: list.scrollTop,
      anchorKey: null,
      anchorOffset: 0
    };
    var active = document.activeElement;
    if (active && list.contains(active)) {
      snapshot.wantsFocus = true;
      var row = active.closest ? active.closest("[data-live-key]") : null;
      if (row) {
        snapshot.key = row.getAttribute("data-live-key");
        snapshot.action = active.getAttribute("data-live-action");
      }
    }
    var box = list.getBoundingClientRect();
    var rows = list.querySelectorAll("[data-live-key]");
    for (var i = 0; i < rows.length; i += 1) {
      var rect = rows[i].getBoundingClientRect();
      if (rect.bottom > box.top + 1) {
        snapshot.anchorKey = rows[i].getAttribute("data-live-key");
        snapshot.anchorOffset = rect.top - box.top;
        break;
      }
    }
    return snapshot;
  }

  function restoreList(list, snapshot) {
    if (!list || !snapshot) return;
    if (typeof snapshot.scrollTop === "number") list.scrollTop = snapshot.scrollTop;
    if (snapshot.anchorKey) {
      var anchor = findRow(list, snapshot.anchorKey);
      if (anchor) {
        var box = list.getBoundingClientRect();
        var offset = anchor.getBoundingClientRect().top - box.top;
        list.scrollTop += offset - snapshot.anchorOffset;
      }
    }
    if (snapshot.wantsFocus && snapshot.key) {
      var row = findRow(list, snapshot.key);
      var target = row;
      if (row && snapshot.action) {
        target = row.querySelector('[data-live-action="' + String(snapshot.action).replace(/"/g, '\\"') + '"]') || row;
      } else if (row) {
        target = firstFocusable(row);
      }
      if (target && typeof target.focus === "function") {
        try {
          target.focus({ preventScroll: true });
        } catch (error) {
          target.focus();
        }
      }
    }
  }

  function withList(list, render) {
    if (!list || typeof render !== "function") return render ? render() : undefined;
    var snapshot = captureList(list);
    var result = render();
    restoreList(list, snapshot);
    return result;
  }

  function resolveNode(value) {
    if (!value) return null;
    if (typeof value === "string") return document.querySelector(value);
    return value;
  }

  function LiveView(options) {
    var opts = options || {};
    this.root = resolveNode(opts.root);
    this.list = resolveNode(opts.list);
    this.pauseButton = resolveNode(opts.pause);
    this.pendingNode = resolveNode(opts.pending);
    this.onApply = typeof opts.onApply === "function" ? opts.onApply : null;
    this.onResume = typeof opts.onResume === "function" ? opts.onResume : null;
    this.onPause = typeof opts.onPause === "function" ? opts.onPause : null;
    this.coalesce = opts.coalesce !== false;
    this.pending = 0;
    this.paused = false;
    this.queued = null;
    this.queuedItems = [];
    this.hasQueued = false;
    this._click = null;
    this.bind();
    this.sync();
  }

  LiveView.prototype.bind = function () {
    if (!this.pauseButton || this.pauseButton.dataset.gbLiveBound === "1") return;
    this.pauseButton.dataset.gbLiveBound = "1";
    var self = this;
    this._click = function (event) {
      if (event) event.preventDefault();
      self.toggle();
    };
    this.pauseButton.addEventListener("click", this._click);
  };

  LiveView.prototype.labelNode = function () {
    return this.pauseButton
      ? (this.pauseButton.querySelector("[data-live-label]") || this.pauseButton)
      : null;
  };

  LiveView.prototype.sync = function () {
    if (this.root) this.root.setAttribute("data-live-paused", this.paused ? "true" : "false");
    if (this.pauseButton) {
      this.pauseButton.setAttribute("aria-pressed", this.paused ? "true" : "false");
      var label = this.labelNode();
      if (label) {
        label.textContent = this.paused
          ? t("live-updates-resume", "Resume updates")
          : t("live-updates-pause", "Pause updates");
      }
      this.pauseButton.setAttribute("title", this.paused
        ? t("live-updates-resume", "Resume updates")
        : t("live-updates-pause", "Pause updates"));
    }
    if (this.pendingNode) {
      this.pendingNode.hidden = this.pending <= 0;
      if (this.pending > 0) {
        this.pendingNode.textContent = t("live-updates-pending", "{count} updates pending", {
          count: this.pending
        });
      }
    }
  };

  LiveView.prototype.isPaused = function () {
    return this.paused;
  };

  LiveView.prototype.apply = function (payload) {
    if (typeof this.onApply !== "function") return;
    var self = this;
    if (this.list) {
      withList(this.list, function () { self.onApply(payload); });
    } else {
      this.onApply(payload);
    }
  };

  LiveView.prototype.offer = function (payload) {
    if (!this.paused) {
      this.apply(payload);
      return true;
    }
    if (this.coalesce) {
      this.queued = payload;
    } else {
      this.queuedItems.push(payload);
    }
    this.hasQueued = true;
    this.pending += 1;
    this.sync();
    return false;
  };

  LiveView.prototype.setPaused = function (paused) {
    var next = !!paused;
    if (next === this.paused) return;
    this.paused = next;
    this.sync();
    if (this.paused) {
      announce(t("live-updates-paused", "Updates paused — new data is still being collected."), "normal");
      if (typeof this.onPause === "function") this.onPause();
      return;
    }
    var received = this.pending;
    if (this.hasQueued) {
      if (this.coalesce) {
        this.apply(this.queued);
      } else {
        var items = this.queuedItems.slice();
        var self = this;
        for (var i = 0; i < items.length; i += 1) self.apply(items[i]);
      }
    }
    this.queued = null;
    this.queuedItems = [];
    this.hasQueued = false;
    this.pending = 0;
    this.sync();
    announce(received
      ? t("live-updates-resumed-applied", "Updates resumed — {count} pending updates applied.", { count: received })
      : t("live-updates-resumed", "Updates resumed."), "normal");
    if (typeof this.onResume === "function") this.onResume(received);
  };

  LiveView.prototype.toggle = function () {
    this.setPaused(!this.paused);
  };

  LiveView.prototype.resume = function () {
    this.setPaused(false);
  };

  LiveView.prototype.pause = function () {
    this.setPaused(true);
  };

  LiveView.prototype.destroy = function () {
    if (this.pauseButton && this._click) {
      if (typeof this.pauseButton.removeEventListener === "function") {
        this.pauseButton.removeEventListener("click", this._click);
      }
      if (this.pauseButton.dataset) delete this.pauseButton.dataset.gbLiveBound;
    }
    this._click = null;
    this.paused = false;
    this.queued = null;
    this.queuedItems = [];
    this.hasQueued = false;
    this.pending = 0;
    this.onApply = null;
    this.onResume = null;
    this.onPause = null;
    this.root = null;
    this.list = null;
    this.pauseButton = null;
    this.pendingNode = null;
  };

  window.GBLiveUpdates = {
    create: function (options) { return new LiveView(options); },
    announce: announce,
    flush: flush,
    withList: withList,
    captureList: captureList,
    restoreList: restoreList,
    prefersReducedMotion: prefersReducedMotion,
    t: t
  };
})(window, document);
