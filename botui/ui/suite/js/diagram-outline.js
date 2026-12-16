"use strict";

/* #3601 — Accessible, searchable outline shared by the visual editors.
 * Adapters supply a tree model plus select/follow callbacks; the widget
 * renders a real ARIA tree and never touches the diagram pixels. Model:
 * groups/children (type "group"|"item"), selectedId, linksFor(itemId). */
(function (window) {
  function t(key, fallback, params) {
    return window.gbT ? window.gbT(key, fallback, params) : fallback;
  }

  function el(tag, className) {
    var node = document.createElement(tag);
    if (className) node.className = className;
    return node;
  }

  var instances = 0;

  function create(options) {
    var host = options.host;
    if (!host) return null;
    instances += 1;
    var ns = options.id || "gb-outline-" + instances;
    var state = {
      model: null, selectedId: null, activeId: null, collapsed: Object.create(null),
      filter: "", rows: [], byId: Object.create(null), history: [], scrollTop: 0
    };

    host.classList.add("gb-outline");
    host.setAttribute("data-gb-outline", ns);
    host.innerHTML =
      '<div class="gb-outline-head"><h3 class="gb-outline-title" id="' + ns + '-title"></h3></div>' +
      '<div class="gb-outline-search"><input type="search" class="gb-outline-input" autocomplete="off" /></div>' +
      '<div class="gb-outline-list" role="tree" tabindex="0" aria-labelledby="' + ns + '-title"></div>' +
      '<div class="gb-outline-status" role="status" aria-live="polite"></div>';

    var titleEl = host.querySelector(".gb-outline-title");
    var input = host.querySelector(".gb-outline-input");
    var list = host.querySelector(".gb-outline-list");
    var status = host.querySelector(".gb-outline-status");

    titleEl.textContent = options.title || t("outline-title", "Outline");
    input.placeholder = t("outline-search-placeholder", "Search nodes and links");
    input.setAttribute("aria-label", t("outline-search-label", "Search the diagram outline"));

    function announce(message) {
      if (!message) return;
      status.textContent = "";
      status.textContent = message;
    }

    function isExpanded(id, fallback) {
      if (state.collapsed[id] !== undefined) return !state.collapsed[id];
      return fallback !== false;
    }

    function matches(text, query) {
      return !query || String(text || "").toLowerCase().indexOf(query) !== -1;
    }

    function linkRow(link, direction, level, parentId) {
      var arrow = direction === "incoming" ? "\u2190" : "\u2192";
      return {
        id: link.id || (parentId + "::" + direction + "::" + link.targetId),
        label: arrow + " " + (link.label || t("outline-link", "link")) + " \u00b7 " +
          (link.targetLabel || link.targetId),
        kind: "link",
        direction: direction,
        level: level,
        parentId: parentId,
        targetId: link.targetId,
        available: link.available !== false
      };
    }

    function linksFor(itemId) {
      return options.linksFor ? (options.linksFor(itemId) || {}) : {};
    }

    function linksMatch(itemId, query) {
      var links = linksFor(itemId);
      return (links.incoming || []).concat(links.outgoing || []).some(function (link) {
        return matches(link.label, query) || matches(link.targetLabel || link.targetId, query);
      });
    }

    function walk(groups, parentId, level, out) {
      groups.forEach(function (group) {
        var expanded = isExpanded(group.id, group.defaultCollapsed !== true);
        out.push({ id: group.id, label: group.label, kind: "group", level: level,
          parentId: parentId, expandable: true, expanded: expanded });
        if (!expanded) return;
        (group.children || []).forEach(function (child) {
          if (child.type === "group") {
            walk([child], group.id, level + 1, out);
            return;
          }
          out.push({ id: child.id, label: child.label, kind: "item", itemKind: child.kind || "",
            level: level + 1, parentId: group.id, expandable: false });
          var links = linksFor(child.id);
          var incoming = links.incoming || [];
          var outgoing = links.outgoing || [];
          if (!incoming.length && !outgoing.length) return;
          var linksId = child.id + "::links";
          var linksOpen = isExpanded(linksId, false) || state.filter.trim() !== "";
          out.push({ id: linksId, kind: "group", level: level + 2, parentId: child.id,
            expandable: true, expanded: linksOpen,
            label: t("outline-group-links", "Links ({count})", { count: incoming.length + outgoing.length }) });
          if (!linksOpen) return;
          incoming.forEach(function (link) { out.push(linkRow(link, "incoming", level + 3, linksId)); });
          outgoing.forEach(function (link) { out.push(linkRow(link, "outgoing", level + 3, linksId)); });
        });
      });
    }

    function prune(groups) {
      var query = state.filter.trim().toLowerCase();
      var result = [];
      groups.forEach(function (group) {
        if (group.type === "item") {
          if (matches(group.label, query) || matches(group.kind, query) || linksMatch(group.id, query)) {
            result.push({ id: group.id, label: group.label, type: "item", kind: group.kind || "" });
          }
          return;
        }
        var children = prune(group.children || []);
        if (children.length) {
          result.push({ id: group.id, label: group.label, type: "group",
            defaultCollapsed: group.defaultCollapsed, children: children });
        }
      });
      return result;
    }

    function buildModel() {
      var model = state.model || {};
      if (model.selectedId !== undefined) state.selectedId = model.selectedId;
      var rows = [];
      walk(prune(model.groups || []), null, 1, rows);
      state.rows = rows;
      state.byId = Object.create(null);
      rows.forEach(function (row) { state.byId[row.id] = row; });
      var active = state.byId[state.activeId];
      if (!rows.length) state.activeId = null;
      else if (!active) {
        state.activeId = state.byId[state.selectedId] ? state.selectedId : rows[0].id;
      }
    }

    function ancestors(id) {
      var chain = [];
      var row = state.byId[id];
      while (row && row.parentId) {
        chain.push(row.parentId);
        row = state.byId[row.parentId];
      }
      return chain;
    }

    function buildRow(row) {
      var classes = ["gb-outline-row", "gb-outline-row-" + row.kind];
      if (row.id === state.selectedId) classes.push("is-selected");
      if (row.id === state.activeId) classes.push("is-active");
      if (row.available === false) classes.push("is-unavailable");
      var node = el("div", classes.join(" "));
      node.id = ns + "-row-" + row.id;
      node.setAttribute("role", "treeitem");
      node.setAttribute("aria-level", String(row.level));
      node.setAttribute("data-row-id", row.id);
      node.setAttribute("aria-selected", row.id === state.selectedId ? "true" : "false");
      if (row.kind === "group") node.setAttribute("aria-expanded", row.expanded ? "true" : "false");
      if (row.available === false) node.setAttribute("aria-disabled", "true");
      node.style.setProperty("--gb-outline-level", String(row.level));
      var caret = el("span", "gb-outline-caret");
      caret.setAttribute("aria-hidden", "true");
      caret.textContent = row.kind === "group" ? (row.expanded ? "\u25be" : "\u25b8") : "\u00b7";
      var label = el("span", "gb-outline-label");
      label.textContent = row.label;
      var noteText = row.kind === "item" ? row.itemKind : (row.available === false ? t("outline-unavailable", "unavailable") : "");
      if (noteText) {
        var note = el("span", "gb-outline-kind");
        note.textContent = noteText;
        label.appendChild(note);
      }
      node.appendChild(caret);
      node.appendChild(label);
      return node;
    }

    function renderGroup(group, parent, level) {
      var expanded = isExpanded(group.id, group.defaultCollapsed !== true);
      var node = buildRow({
        id: group.id, label: group.label, kind: "group", level: level, expandable: true, expanded: expanded
      });
      parent.appendChild(node);
      if (!expanded) return;
      var children = el("div");
      children.setAttribute("role", "group");
      node.appendChild(children);
      (group.children || []).forEach(function (child) {
        if (child.type === "group") {
          renderGroup(child, children, level + 1);
          return;
        }
        var item = buildRow({
          id: child.id, label: child.label, kind: "item", itemKind: child.kind || "",
          level: level + 1, expandable: false
        });
        children.appendChild(item);
        renderLinks(child.id, item, level + 2);
      });
    }

    function renderLinks(itemId, parent, level) {
      var links = linksFor(itemId);
      var incoming = links.incoming || [];
      var outgoing = links.outgoing || [];
      if (!incoming.length && !outgoing.length) return;
      var id = itemId + "::links";
      var expanded = isExpanded(id, false) || state.filter.trim() !== "";
      var node = buildRow({
        id: id,
        label: t("outline-group-links", "Links ({count})", { count: incoming.length + outgoing.length }),
        kind: "group", level: level, expandable: true, expanded: expanded
      });
      parent.appendChild(node);
      if (!expanded) return;
      var children = el("div");
      children.setAttribute("role", "group");
      node.appendChild(children);
      incoming.forEach(function (link) { children.appendChild(buildRow(linkRow(link, "incoming", level + 1, id))); });
      outgoing.forEach(function (link) { children.appendChild(buildRow(linkRow(link, "outgoing", level + 1, id))); });
    }

    function cssEscape(value) {
      if (window.CSS && window.CSS.escape) return window.CSS.escape(value);
      return String(value).replace(/["\\]/g, "\\$&");
    }

    function render() {
      state.model = options.getModel ? (options.getModel() || {}) : {};
      buildModel();
      list.textContent = "";
      var root = el("div");
      root.setAttribute("role", "group");
      list.appendChild(root);
      var groups = prune(state.model.groups || []);
      groups.forEach(function (group) { renderGroup(group, root, 1); });
      if (!groups.length) {
        var empty = el("div", "gb-outline-row gb-outline-row-empty");
        empty.setAttribute("role", "treeitem");
        empty.setAttribute("aria-level", "1");
        empty.textContent = state.filter.trim()
          ? t("outline-empty", "Nothing matches.")
          : t("outline-no-items", "No objects to list.");
        root.appendChild(empty);
      }
      list.setAttribute("aria-activedescendant", state.activeId ? ns + "-row-" + state.activeId : "");
      list.scrollTop = state.scrollTop;
      var active = list.querySelector('[data-row-id="' + cssEscape(state.activeId) + '"]');
      if (active) active.scrollIntoView({ block: "nearest" });
    }

    function moveActive(delta) {
      var index = state.rows.findIndex(function (row) { return row.id === state.activeId; });
      var next = Math.min(state.rows.length - 1, Math.max(0, (index === -1 ? 0 : index) + delta));
      state.activeId = state.rows[next].id;
      render();
    }

    function toggleGroup(id) {
      var row = state.byId[id];
      state.collapsed[id] = !!(row && row.expanded);
      render();
    }

    function selectRow(row) {
      if (!row || row.kind === "empty") return;
      state.activeId = row.id;
      if (row.kind === "group") {
        toggleGroup(row.id);
        return;
      }
      if (row.kind === "link") {
        if (row.available === false) {
          announce(t("outline-unavailable-target", "{name} is not available", { name: row.label }));
          return;
        }
        follow(row);
        return;
      }
      state.selectedId = row.id;
      state.collapsed[row.id + "::links"] = false;
      ancestors(row.id).forEach(function (id) { state.collapsed[id] = false; });
      if (options.onSelect) options.onSelect(row.id, "outline");
      render();
      announce(t("outline-selected", "{name} selected", { name: row.label }));
      list.focus();
    }

    function follow(row) {
      var previous = state.selectedId;
      if (previous && previous !== row.targetId) state.history.push(previous);
      if (options.onFollow) options.onFollow(row.targetId, row.id);
      state.selectedId = row.targetId;
      state.activeId = row.targetId;
      ancestors(row.targetId).forEach(function (id) { state.collapsed[id] = false; });
      render();
      announce(t("outline-followed", "Moved to {name}", { name: row.label }));
      list.focus();
    }

    function firstOutgoing(row) {
      if (!row || row.kind !== "item") return null;
      var outgoing = (linksFor(row.id).outgoing || []).filter(function (link) {
        return link.available !== false;
      });
      return outgoing.length ? outgoing[0] : null;
    }

    function goBack() {
      var previous = state.history.pop();
      if (!previous) return;
      state.selectedId = previous;
      state.activeId = previous;
      ancestors(previous).forEach(function (id) { state.collapsed[id] = false; });
      if (options.onSelect) options.onSelect(previous, "back");
      var row = state.byId[previous];
      render();
      announce(t("outline-returned", "Back to {name}", { name: row ? row.label : previous }));
      list.focus();
    }

    list.addEventListener("click", function (event) {
      var target = event.target.closest ? event.target.closest("[data-row-id]") : null;
      if (target) selectRow(state.byId[target.getAttribute("data-row-id")]);
    });

    list.addEventListener("keydown", function (event) {
      var row = state.byId[state.activeId];
      switch (event.key) {
        case "ArrowDown":
          event.preventDefault();
          moveActive(1);
          break;
        case "ArrowUp":
          event.preventDefault();
          moveActive(-1);
          break;
        case "Home":
          event.preventDefault();
          state.activeId = state.rows[0].id;
          render();
          break;
        case "End":
          event.preventDefault();
          state.activeId = state.rows[state.rows.length - 1].id;
          render();
          break;
        case "ArrowRight":
          event.preventDefault();
          if (event.altKey) {
            var link = firstOutgoing(row);
            if (link) {
              state.history.push(row.id);
              follow(link);
            } else {
              announce(t("outline-no-outgoing", "No outgoing links"));
            }
          } else if (row && row.kind === "group" && !row.expanded) {
            toggleGroup(row.id);
          } else if (row && row.kind === "group") {
            moveActive(1);
          } else if (row) {
            selectRow(row);
          }
          break;
        case "ArrowLeft":
          event.preventDefault();
          if (event.altKey) {
            goBack();
          } else if (row && row.kind === "group" && row.expanded) {
            toggleGroup(row.id);
          } else if (row && row.parentId) {
            state.activeId = row.parentId;
            render();
          }
          break;
        case "Enter":
        case " ":
          event.preventDefault();
          selectRow(row);
          break;
        case "Escape":
          if (state.filter) {
            state.filter = "";
            input.value = "";
            render();
          }
          break;
        default:
          break;
      }
    });

    input.addEventListener("input", function () {
      state.filter = input.value;
      state.scrollTop = 0;
      render();
    });

    input.addEventListener("keydown", function (event) {
      if (event.key === "ArrowDown") {
        event.preventDefault();
        list.focus();
      }
      if (event.key === "Escape") {
        state.filter = "";
        input.value = "";
        render();
      }
    });

    return {
      element: host,
      refresh: function () {
        state.scrollTop = list.scrollTop;
        render();
      },
      setSelected: function (id) {
        state.selectedId = id || null;
        state.activeId = id || state.activeId;
        if (id) {
          ancestors(id).forEach(function (parent) { state.collapsed[parent] = false; });
          state.collapsed[id + "::links"] = false;
        }
        render();
      },
      announce: announce,
      focus: function () { list.focus(); },
      filter: function (value) {
        input.value = value || "";
        state.filter = input.value;
        render();
      }
    };
  }

  window.GBDiagramOutline = { create: create };
})(window);
