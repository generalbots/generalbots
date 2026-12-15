"use strict";
// #3711 — DOM mounting for the windowed thumbnail rail and slide sorter.
// The ordered records are the source of truth; only the records in the
// viewport (plus overscan) are attached, with spacers preserving scroll
// extents. Reconcile compares stable keys and preview fingerprints so a slide
// edit replaces the touched previews only.
(function (window, document) {
  var NS = (window.GBSlidesThumbWindow = window.GBSlidesThumbWindow || {});
  var SPACER = "sl-thumb-window-spacer";

  function measure(node, config) {
    if (!node) return config.itemHeight;
    if (typeof node.getBoundingClientRect === "function") {
      var rect = node.getBoundingClientRect();
      if (rect && rect.height > 0) return rect.height;
    }
    if (node.offsetHeight > 0) return node.offsetHeight;
    return config.itemHeight;
  }

  function viewportOf(host, config) {
    if (host && typeof host.getBoundingClientRect === "function") {
      var rect = host.getBoundingClientRect();
      if (rect && rect.height > 0) return rect.height;
    }
    return NS.number(host && host.clientHeight, config.viewport) || config.viewport;
  }

  function scrollTopOf(host) {
    return Math.max(0, NS.number(host && host.scrollTop, 0));
  }

  function focusIndex(state) {
    for (var i = 0; i < state.records.length; i += 1) {
      var node = state.records[i].node;
      if (node && node.classList && (node.classList.contains("active") ||
          node.classList.contains("is-selected") ||
          node.getAttribute("aria-current") === "true")) {
        return i;
      }
    }
    return -1;
  }

  function removeSpacers(state) {
    [state.before, state.after].forEach(function (node) {
      if (node && node.parentNode) node.parentNode.removeChild(node);
    });
    state.before = null;
    state.after = null;
  }

  function ensureSpacers(state) {
    var container = state.container;
    if (!container) return;
    if (!state.before) {
      state.before = document.createElement("div");
      state.before.className = SPACER + " " + SPACER + "-before";
      state.before.setAttribute("aria-hidden", "true");
    }
    if (!state.after) {
      state.after = document.createElement("div");
      state.after.className = SPACER + " " + SPACER + "-after";
      state.after.setAttribute("aria-hidden", "true");
    }
    if (!state.before.parentNode) container.insertBefore(state.before, container.firstChild);
    if (!state.after.parentNode) container.appendChild(state.after);
  }

  function setAria(node, state, index) {
    if (!node || !node.setAttribute) return;
    node.setAttribute("aria-setsize", String(state.records.length));
    node.setAttribute("aria-posinset", String(index + 1));
  }

  function mount(state) {
    if (!state || !state.container) return state;
    var config = state.config;
    var host = state.host;
    var range = NS.visibleRange(
      scrollTopOf(host),
      viewportOf(host, config),
      state.records.length,
      state.itemHeight,
      config.overscan,
    );
    var focus = focusIndex(state);
    if (focus >= 0) {
      range.start = Math.min(range.start, focus);
      range.end = Math.max(range.end, focus + 1);
      range.count = range.end - range.start;
    }
    state.internal = true;
    if (host && host.setAttribute) host.setAttribute("data-window-mutating", "1");
    NS.nodesIn(state.container, config.selector).forEach(function (node) {
      if (node.parentNode) node.parentNode.removeChild(node);
    });
    ensureSpacers(state);
    for (var index = range.start; index < range.end; index += 1) {
      var record = state.records[index];
      if (!record || !record.node) continue;
      setAria(record.node, state, index);
      state.container.insertBefore(record.node, state.after);
    }
    state.start = range.start;
    state.end = range.end;
    state.before.style.height = String(range.start * state.itemHeight) + "px";
    state.after.style.height = String((state.records.length - range.end) * state.itemHeight) + "px";
    if (host && host.setAttribute) {
      host.setAttribute("data-window-start", String(range.start));
      host.setAttribute("data-window-end", String(range.end));
      host.setAttribute("data-window-total", String(state.records.length));
    }
    state.internal = false;
    if (state.releaseTimer) window.clearTimeout(state.releaseTimer);
    state.releaseTimer = window.setTimeout(function () {
      state.releaseTimer = null;
      if (host && host.removeAttribute) host.removeAttribute("data-window-mutating");
    }, 0);
    return state;
  }
  NS.mount = mount;

  function bindScroll(state) {
    if (!state || state.scrollBound) return;
    state.scrollBound = true;
    state.onScroll = function () {
      if (state.internal) return;
      mount(state);
    };
    state.host.addEventListener("scroll", state.onScroll);
  }

  function capture(host, config) {
    if (!host) return null;
    var existing = NS.stateOf(host);
    if (existing && existing.active) {
      mount(existing);
      return existing;
    }
    var source = NS.nodesIn(host, config.selector);
    if (source.length < config.threshold) return null;
    var container = source[0].parentNode;
    if (!container || typeof container.insertBefore !== "function") return null;
    var itemHeight = measure(source[0], config) + config.gap;
    var records = source.map(function (node, index) {
      return {
        key: NS.keyOf(node, index),
        index: index,
        rev: NS.fingerprint(node),
        node: node,
      };
    });
    source.forEach(function (node) {
      if (node.parentNode) node.parentNode.removeChild(node);
    });
    var state = {
      host: host,
      container: container,
      config: config,
      records: records,
      itemHeight: itemHeight,
      active: true,
      internal: false,
      start: 0,
      end: 0,
      before: null,
      after: null,
    };
    host[NS.STATE] = state;
    if (host.classList) host.classList.add("sl-windowed");
    ensureSpacers(state);
    bindScroll(state);
    mount(state);
    return state;
  }

  NS.reset = function (host) {
    var state = NS.stateOf(host);
    if (!state) return false;
    if (state.host && state.onScroll && state.host.removeEventListener) {
      state.host.removeEventListener("scroll", state.onScroll);
    }
    removeSpacers(state);
    if (host.classList) host.classList.remove("sl-windowed");
    if (host.removeAttribute) {
      host.removeAttribute("data-window-start");
      host.removeAttribute("data-window-end");
      host.removeAttribute("data-window-total");
      host.removeAttribute("data-window-mutating");
    }
    delete host[NS.STATE];
    return true;
  };

  NS.ensure = function (host, config) {
    if (!host) return null;
    return capture(host, NS.config(config));
  };

  function copyPosition(node, fresh) {
    ["data-index", "data-slide", "data-thumb-key", "data-thumb-rev"].forEach(function (name) {
      var value = fresh.getAttribute ? fresh.getAttribute(name) : null;
      if (value === null || value === undefined) return;
      if (node.setAttribute) node.setAttribute(name, value);
    });
  }

  function copyMarks(node, fresh) {
    ["active", "is-selected"].forEach(function (name) {
      if (!fresh.classList || !node.classList) return;
      if (fresh.classList.contains(name)) node.classList.add(name);
      else node.classList.remove(name);
    });
    var selected = fresh.getAttribute ? fresh.getAttribute("aria-selected") : null;
    if (selected !== null && node.setAttribute) node.setAttribute("aria-selected", selected);
  }

  NS.reconcile = function (host, config) {
    if (!host) return { active: false, reused: 0, replaced: 0, added: 0, removed: 0 };
    var normalized = NS.config(config);
    var fresh = NS.nodesIn(host, normalized.selector);
    var state = NS.stateOf(host);
    if (fresh.length <= normalized.threshold) {
      NS.reset(host);
      return {
        active: false,
        reused: 0,
        replaced: 0,
        added: fresh.length,
        removed: state ? state.records.length : 0,
      };
    }
    var container = fresh[0].parentNode;
    if (!container || typeof container.insertBefore !== "function") {
      return { active: false, reused: 0, replaced: 0, added: fresh.length, removed: 0 };
    }
    var byKey = {};
    if (state) state.records.forEach(function (record) { byKey[record.key] = record; });
    var result = { active: true, reused: 0, replaced: 0, added: 0, removed: 0 };
    var records = fresh.map(function (node, index) {
      var key = NS.keyOf(node, index);
      var rev = NS.fingerprint(node);
      var old = byKey[key];
      if (old) delete byKey[key];
      var chosen = node;
      if (old && old.rev === rev) {
        chosen = old.node;
        copyPosition(chosen, node);
        copyMarks(chosen, node);
        result.reused += 1;
      } else if (old) {
        result.replaced += 1;
      } else {
        result.added += 1;
      }
      return { key: key, index: index, rev: rev, node: chosen };
    });
    Object.keys(byKey).forEach(function () { result.removed += 1; });
    fresh.forEach(function (node) {
      if (node.parentNode) node.parentNode.removeChild(node);
    });
    if (state) removeSpacers(state);
    var next = state || {
      host: host,
      container: container,
      config: normalized,
      itemHeight: measure(fresh[0], normalized),
      internal: false,
      start: 0,
      end: 0,
      before: null,
      after: null,
    };
    next.container = container;
    next.config = normalized;
    next.records = records;
    next.itemHeight = measure(fresh[0], normalized) + normalized.gap;
    next.active = true;
    host[NS.STATE] = next;
    if (host.classList) host.classList.add("sl-windowed");
    ensureSpacers(next);
    bindScroll(next);
    mount(next);
    result.start = next.start;
    result.end = next.end;
    return result;
  };

  function recordAt(state, keyOrIndex) {
    if (!state) return null;
    var index = NS.number(keyOrIndex, -1);
    if (index >= 0 && Math.floor(index) < state.records.length) {
      return state.records[Math.floor(index)];
    }
    var key = String(keyOrIndex);
    for (var i = 0; i < state.records.length; i += 1) {
      if (state.records[i].key === key) return state.records[i];
    }
    return null;
  }

  NS.update = function (host, keyOrIndex, node) {
    var state = NS.stateOf(host);
    if (!state || !state.active || !node) return { changed: false, active: false };
    var record = recordAt(state, keyOrIndex);
    if (!record) return { changed: false, active: true, missing: true };
    var rev = NS.fingerprint(node);
    if (record.rev === rev) {
      copyMarks(record.node, node);
      mount(state);
      return { changed: false, active: true, reused: true };
    }
    // Keep the existing element so its delegated click/drag listeners stay
    // attached; only the touched preview markup is replaced.
    if (record.node && typeof record.node.innerHTML === "string" &&
        typeof node.innerHTML === "string") {
      record.node.innerHTML = node.innerHTML;
      copyPosition(record.node, node);
      copyMarks(record.node, node);
      record.rev = rev;
      mount(state);
      return { changed: true, active: true, inPlace: true };
    }
    record.node = node;
    record.rev = rev;
    record.key = NS.keyOf(node, record.index);
    mount(state);
    return { changed: true, active: true };
  };

  NS.setOrder = function (host, orderedNodes) {
    var state = NS.stateOf(host);
    if (!state || !state.active || !orderedNodes || !orderedNodes.length) return false;
    var byNode = {};
    state.records.forEach(function (record) { byNode[record.node] = record; });
    var next = [];
    orderedNodes.forEach(function (node) {
      if (byNode[node]) {
        next.push(byNode[node]);
        delete byNode[node];
      }
    });
    state.records.forEach(function (record) {
      if (byNode[record.node]) next.push(record);
    });
    if (next.length !== state.records.length) return false;
    state.records = next;
    state.records.forEach(function (record, index) { record.index = index; });
    mount(state);
    return true;
  };

  NS.moveBefore = function (host, items, reference) {
    var state = NS.stateOf(host);
    if (!state || !state.active) return false;
    var moving = items || [];
    var ordered = state.records.map(function (record) { return record.node; });
    var rest = ordered.filter(function (node) { return moving.indexOf(node) < 0; });
    var at = reference ? rest.indexOf(reference) : -1;
    if (at < 0) at = rest.length;
    var next = rest.slice();
    next.splice.apply(next, [at, 0].concat(moving));
    return NS.setOrder(host, next);
  };

  NS.scrollToIndex = function (host, index) {
    var state = NS.stateOf(host);
    if (!state || !state.active) return null;
    var target = NS.clamp(Math.floor(NS.number(index, 0)), 0, state.records.length - 1);
    var viewport = viewportOf(host, state.config);
    var max = Math.max(0, state.records.length * state.itemHeight - viewport);
    var scrollTop = NS.clamp(target * state.itemHeight - (viewport - state.itemHeight) / 2, 0, max);
    host.scrollTop = scrollTop;
    mount(state);
    return { index: target, scrollTop: scrollTop, start: state.start, end: state.end };
  };
})(typeof window !== "undefined" ? window : globalThis,
  typeof document !== "undefined" ? document : { createElement: function () { return {}; } });
