/*
 * Form field identity (#3592).
 *
 * A placeholder is not a name: it disappears as soon as the user types. This
 * module keeps every text field, select and textarea identifiable without
 * touching each app fragment by hand:
 *
 *  - an existing nearby <label> is associated with its control (for/id);
 *  - a field group without a label gets a small persistent label built from the
 *    already-localized accessible text (aria-label or placeholder);
 *  - a compact control (search/filter/toolbar) gets a localized aria-label, so
 *    the layout stays dense;
 *  - hidden, file and button-like inputs are left alone.
 *
 * It re-runs after HTMX swaps, dynamic inserts and locale changes, so partial
 * loading and translation keep the same identity. No user-facing literal is
 * introduced here: text comes from the DOM attributes the catalogs fill.
 */
(function () {
  "use strict";

  var MARK = "data-gb-form-identity";
  var GENERATED = "data-gb-form-generated";
  var BASE = "data-gb-form-base";
  var scheduled = false;

  var SKIP_TYPES = {
    hidden: true,
    file: true,
    submit: true,
    reset: true,
    button: true,
    image: true,
    checkbox: true,
    radio: true
  };

  function textOf(node) {
    return node && node.textContent ? node.textContent.replace(/\s+/g, " ").trim() : "";
  }

  function isControl(node) {
    if (!node || !node.tagName) return false;
    var tag = node.tagName.toLowerCase();
    return tag === "input" || tag === "select" || tag === "textarea";
  }

  function isLabelable(node) {
    if (!isControl(node) || node.disabled) return false;
    if (node.tagName.toLowerCase() === "input") {
      var type = (node.getAttribute("type") || "text").toLowerCase();
      if (SKIP_TYPES[type]) return false;
    }
    if (node.getAttribute("aria-hidden") === "true" || node.hidden) return false;
    return true;
  }

  function labelableControls(root) {
    var out = [];
    if (!root || !root.querySelectorAll) return out;
    var nodes = root.querySelectorAll("input, select, textarea");
    for (var i = 0; i < nodes.length; i++) {
      if (isLabelable(nodes[i])) out.push(nodes[i]);
    }
    return out;
  }

  function classNames(node) {
    var raw = node && node.className;
    if (typeof raw === "string") return raw.split(/\s+/);
    if (raw && typeof raw.baseVal === "string") return raw.baseVal.split(/\s+/);
    return [];
  }

  function isFieldWrapper(node) {
    if (!node || !node.getAttribute) return false;
    if (node.hasAttribute("data-gb-form-field")) return true;
    var names = classNames(node);
    for (var i = 0; i < names.length; i++) {
      var name = names[i];
      if (!name) continue;
      if (name === "form-group" || name === "gb-form-field" || name === "field") return true;
      if (/-form-group$/.test(name)) return true;
    }
    return false;
  }

  function uniqueId(control, wrapper) {
    if (control.id) return control.id;
    var seed = control.getAttribute("name") ||
      control.getAttribute("data-gb-field") ||
      (wrapper && wrapper.getAttribute("data-gb-field")) ||
      control.getAttribute("type") ||
      control.tagName.toLowerCase();
    seed = String(seed).toLowerCase().replace(/[^a-z0-9_-]+/g, "-").replace(/^-+|-+$/g, "");
    var base = "gb-form-field-" + (seed || "control");
    var id = base;
    var n = 1;
    while (document.getElementById(id)) id = base + "-" + (++n);
    control.id = id;
    return id;
  }

  function ariaLabelledByText(control) {
    var ids = (control.getAttribute("aria-labelledby") || "").split(/\s+/);
    var out = [];
    for (var i = 0; i < ids.length; i++) {
      if (!ids[i]) continue;
      var node = document.getElementById(ids[i]);
      var text = textOf(node);
      if (text) out.push(text);
    }
    return out.join(" ");
  }

  function associatedLabelText(control) {
    if (!control.labels) return "";
    var out = [];
    for (var i = 0; i < control.labels.length; i++) {
      var text = textOf(control.labels[i]);
      if (text) out.push(text);
    }
    return out.join(" ");
  }

  function accessibleName(control) {
    var label = control.getAttribute("aria-label");
    if (label && label.trim()) return label.trim();
    var labelledBy = ariaLabelledByText(control);
    if (labelledBy) return labelledBy;
    var associated = associatedLabelText(control);
    if (associated) return associated;
    var title = control.getAttribute("title");
    if (title && title.trim()) return title.trim();
    return "";
  }

  function placeholderName(control) {
    var placeholder = control.getAttribute("placeholder");
    if (placeholder && placeholder.trim()) return placeholder.trim();
    var field = control.getAttribute("data-gb-field");
    if (field && field.trim()) return field.trim();
    return "";
  }

  function nearbyLabel(control) {
    var node = control.parentElement;
    var depth = 0;
    while (node && node !== document.body && depth < 4) {
      var controls = labelableControls(node);
      if (controls.length > 1) return null;
      if (controls.length === 1 && controls[0] === control && node.querySelectorAll) {
        var labels = node.querySelectorAll("label");
        for (var i = 0; i < labels.length; i++) {
          var label = labels[i];
          if (label.contains(control)) continue;
          if (!textOf(label)) continue;
          var forId = label.getAttribute("for");
          if (forId && control.id && forId !== control.id) continue;
          if (forId && !control.id) {
            var target = document.getElementById(forId);
            if (target && target !== control) continue;
          }
          return label;
        }
      }
      node = node.parentElement;
      depth += 1;
    }
    return null;
  }

  function wrapperFor(control) {
    var node = control.parentElement;
    var depth = 0;
    while (node && node !== document.body && depth < 4) {
      var controls = labelableControls(node);
      if (controls.length > 1) return null;
      if (controls.length === 1 && controls[0] === control && isFieldWrapper(node)) return node;
      node = node.parentElement;
      depth += 1;
    }
    return null;
  }

  function setGeneratedText(label, text, required) {
    label.textContent = text;
    if (required) {
      var mark = document.createElement("span");
      mark.className = "gb-form-field-required";
      mark.setAttribute("aria-hidden", "true");
      mark.textContent = "*";
      label.appendChild(mark);
    }
  }

  function createLabel(control, wrapper, text) {
    if (!text || text.length > 90) return false;
    var label = document.createElement("label");
    label.className = "gb-form-field-label";
    label.setAttribute(GENERATED, "1");
    label.setAttribute(BASE, text);
    label.htmlFor = uniqueId(control, wrapper);
    setGeneratedText(label, text, control.required);
    control.parentNode.insertBefore(label, control);
    control.__gbGeneratedLabel = label;
    control.setAttribute(MARK, "labeled");
    return true;
  }

  function generatedLabelFor(control) {
    if (control.__gbGeneratedLabel) return control.__gbGeneratedLabel;
    if (!control.labels) return null;
    for (var i = 0; i < control.labels.length; i++) {
      if (control.labels[i].getAttribute(GENERATED) === "1") {
        control.__gbGeneratedLabel = control.labels[i];
        return control.labels[i];
      }
    }
    return null;
  }

  function refreshGeneratedLabel(control) {
    var text = placeholderName(control);
    var label = generatedLabelFor(control);
    if (label && text && label.getAttribute(BASE) !== text) {
      label.setAttribute(BASE, text);
      setGeneratedText(label, text, control.required);
    }
    if (control.getAttribute(MARK) === "compact" && text &&
        !control.hasAttribute("data-i18n-aria-label") &&
        control.getAttribute("aria-label") !== text) {
      control.setAttribute("aria-label", text);
    }
  }

  function associateExisting(control, label) {
    var id = uniqueId(control, null);
    if (label.getAttribute("for") !== id) label.htmlFor = id;
    if (!accessibleName(control)) control.setAttribute(MARK, "associated");
  }

  function identify(control) {
    if (!isLabelable(control)) return;
    if (control.hasAttribute(MARK)) {
      refreshGeneratedLabel(control);
      return;
    }
    if (accessibleName(control)) {
      control.setAttribute(MARK, "named");
      return;
    }

    var label = nearbyLabel(control);
    if (label) {
      associateExisting(control, label);
      return;
    }

    var wrapper = wrapperFor(control);
    var text = placeholderName(control);
    if (wrapper && text && createLabel(control, wrapper, text)) return;

    if (text) {
      control.setAttribute("aria-label", text);
      control.setAttribute(MARK, "compact");
    }
  }

  function disambiguate() {
    var labels = document.querySelectorAll('label[' + GENERATED + '="1"]');
    var groups = [];
    var byScope = [];
    for (var i = 0; i < labels.length; i++) {
      var label = labels[i];
      var scope = label.closest ? (label.closest("form") || label.closest('[role="dialog"]')) : null;
      var key = "scope-0";
      if (scope) {
        key = "scope-" + byScope.length;
        var known = false;
        for (var s = 0; s < byScope.length; s++) {
          if (byScope[s].node === scope) {
            key = byScope[s].key;
            known = true;
            break;
          }
        }
        if (!known) byScope.push({ node: scope, key: key });
      }
      var base = label.getAttribute(BASE) || "";
      if (!base) continue;
      var groupKey = key + "::" + base;
      var group = null;
      for (var g = 0; g < groups.length; g++) {
        if (groups[g].key === groupKey) {
          group = groups[g];
          break;
        }
      }
      if (!group) {
        group = { key: groupKey, base: base, labels: [] };
        groups.push(group);
      }
      group.labels.push(label);
    }

    for (var g2 = 0; g2 < groups.length; g2++) {
      var item = groups[g2];
      for (var n = 0; n < item.labels.length; n++) {
        var lab = item.labels[n];
        var text = item.labels.length > 1 ? item.base + " (" + (n + 1) + ")" : item.base;
        var control = lab.htmlFor ? document.getElementById(lab.htmlFor) : null;
        var required = control ? !!control.required : false;
        if (textOf(lab) !== (text + (required ? "*" : ""))) {
          setGeneratedText(lab, text, required);
        }
      }
    }
  }

  function scan(root) {
    var scope = root && root.querySelectorAll ? root : document;
    var controls = scope.querySelectorAll("input, select, textarea");
    for (var i = 0; i < controls.length; i++) identify(controls[i]);
    disambiguate();
  }

  function schedule(root) {
    if (scheduled) return;
    scheduled = true;
    var run = function () {
      scheduled = false;
      scan(root && root.isConnected ? root : document);
    };
    if (window.requestAnimationFrame) window.requestAnimationFrame(run);
    else window.setTimeout(run, 0);
  }

  function observe() {
    if (!document.body) return;
    document.addEventListener("htmx:afterSwap", function (event) {
      schedule(event && event.detail ? event.detail.target : null);
    }, true);
    document.addEventListener("htmx:afterSettle", function (event) {
      schedule(event && event.detail ? event.detail.target : null);
    }, true);
    window.addEventListener("localeChanged", function () { schedule(null); });
    window.addEventListener("i18n:localeChanged", function () { schedule(null); });

    if (window.MutationObserver) {
      var observer = new MutationObserver(function (mutations) {
        for (var i = 0; i < mutations.length; i++) {
          var mutation = mutations[i];
          if (mutation.type === "childList") {
            schedule(mutation.target);
            return;
          }
          var target = mutation.target;
          if (target && target.nodeType === 1 &&
              (isControl(target) || target.tagName.toLowerCase() === "label")) {
            schedule(target.closest ? target.closest("form") : null);
            return;
          }
        }
      });
      observer.observe(document.body, {
        childList: true,
        subtree: true,
        attributes: true,
        attributeFilter: ["placeholder", "aria-label", "aria-labelledby", "for", "id", "required"]
      });
    }
  }

  function start() {
    scan(document);
    observe();
  }

  window.GBFormFields = {
    scan: scan,
    identify: identify,
    accessibleName: accessibleName
  };

  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", start);
  else start();
})();
