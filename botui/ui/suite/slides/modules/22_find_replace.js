"use strict";
(function () {
  var O = window.GBSlidesOutline;
  var state = { matches: [], find: "", replace: "", cases: false, whole: false, deck: "" };
  // Whole-word boundaries follow Unicode letters, numbers and combining marks.
  // Chosen hyphen rule: "-" is a word connector, so EU-West is ONE word and a
  // whole-word query for EU does not match its first half (issue #3781 keeps
  // the standalone EU as the only preview row and the only change). The count
  // reported by Replace all is the number of spans actually rewritten, never
  // the number of preview rows.
  var WORD_CHAR = /[\p{L}\p{N}\p{M}_-]/u;

  function isWordChar(text, index) {
    if (index < 0 || index >= text.length) return false;
    return WORD_CHAR.test(String.fromCodePoint(text.codePointAt(index)));
  }
  function refs() { return O.elementRefs().concat(O.noteRefs()); }
  function keyFor(ref) {
    // Thumbnail and canvas copies of an element carry the same data-id, so
    // they share one logical field even when their list indexes differ.
    var elementKey = ref.elementId ? "id:" + ref.elementId : "index:" + ref.elementIndex;
    return [ref.kind, ref.slideIndex, elementKey, ref.field, ref.noteId].join("|");
  }
  function sameTarget(a, b) {
    return keyFor(a.ref) === keyFor(b.ref) && a.start === b.start &&
      a.end === b.end && a.ref.text === b.ref.text;
  }
  function positions(text, needle, cases, whole) {
    var out = [];
    if (!needle) return out;
    var hay = cases ? text : text.toLowerCase();
    var probe = cases ? needle : needle.toLowerCase();
    var from = 0, at;
    while ((at = hay.indexOf(probe, from)) !== -1) {
      var end = at + needle.length;
      var boundary = function (index) {
        if (!whole) return true;
        return !isWordChar(text, index);
      };
      if (boundary(at - 1) && boundary(end)) out.push({ start: at, end: end });
      from = at + needle.length;
    }
    return out;
  }

  // Read the controls at action time; never reuse the snapshot taken by find().
  // A panel that an HTMX swap or another review tool removed leaves no inputs;
  // then there is no action to take and every read is empty, never a throw.
  function readInputs() {
    var find = O.$("#slides-fr-find"), replace = O.$("#slides-fr-replace");
    var cases = O.$("#slides-fr-case"), whole = O.$("#slides-fr-whole");
    return {
      find: find ? find.value : "",
      replace: replace ? replace.value : "",
      cases: !!(cases && cases.checked),
      whole: !!(whole && whole.checked)
    };
  }
  function collect(inputs) {
    var matches = [];
    var seen = {};
    if (!inputs.find) return matches;
    refs().forEach(function (ref) {
      positions(ref.text, inputs.find, inputs.cases, inputs.whole).forEach(function (hit) {
        var key = keyFor(ref) + "|" + hit.start + "|" + hit.end;
        if (seen[key]) return;
        seen[key] = true;
        matches.push({
          ref: ref, start: hit.start, end: hit.end, key: key,
          snippet: context(ref.text, hit.start, hit.end)
        });
      });
    });
    return matches;
  }
  function applyPreview(before, spans, replacement) {
    return spans.slice().sort(function (a, b) { return b.start - a.start; })
      .reduce(function (text, hit) {
        return text.slice(0, hit.start) + replacement + text.slice(hit.end);
      }, before);
  }
  function context(text, start, end) {
    var before = text.slice(Math.max(0, start - 26), start);
    var after = text.slice(end, end + 34);
    return (start > 26 ? "…" : "") + before + text.slice(start, end) + after + (end + 34 < text.length ? "…" : "");
  }

  function find(silent) {
    var inputs = readInputs();
    state.find = inputs.find;
    state.replace = inputs.replace;
    state.cases = inputs.cases;
    state.whole = inputs.whole;
    state.deck = O.deckId();
    state.matches = collect(inputs);
    renderList();
    if (silent === true) return;
    if (!state.find) { O.status(O.t("slides-outline-fr-empty-query", "Type text to find")); return; }
    O.status(O.t("slides-outline-fr-count", "{n} match(es) found", { n: state.matches.length }));
  }

  function invalidatePreview() {
    var input = O.$("#slides-fr-find");
    state.matches = [];
    renderList();
    O.status(input && input.value
      ? O.t("slides-outline-fr-count", "{n} match(es) found", { n: 0 })
      : O.t("slides-outline-fr-empty-query", "Type text to find"));
  }

  // #3781 — the same slide index and element id may exist in another deck, so
  // a preview rendered before a deck switch must never write after it. Drop the
  // rows and ask for a fresh Find against the new deck.
  function staleDeck() {
    var deck = O.deckId();
    if (!state.deck || state.deck === deck) { state.deck = deck; return false; }
    state.deck = deck;
    state.matches = [];
    renderList();
    O.status(O.t("slides-outline-fr-count", "{n} match(es) found", { n: 0 }));
    return true;
  }

  function writeRef(ref, before, after) {
    var target = { kind: ref.kind, slideIndex: ref.slideIndex, noteId: ref.noteId,
      elementId: ref.elementId, elementIndex: ref.elementIndex, field: ref.field, before: before };
    O.writeText(target, after);
  }

  function replaceMatch(match) {
    if (staleDeck()) return;
    var inputs = readInputs();
    state.find = inputs.find;
    state.replace = inputs.replace;
    state.cases = inputs.cases;
    state.whole = inputs.whole;
    // Re-scan now: the query, flags or source text may have changed since the
    // preview row was rendered. Only an exact current match may be written.
    state.matches = collect(inputs);
    var target = null;
    state.matches.forEach(function (candidate) {
      if (!target && sameTarget(match, candidate)) target = candidate;
    });
    if (!target) {
      renderList();
      O.status(state.matches.length
        ? O.t("slides-outline-fr-count", "{n} match(es) found", { n: state.matches.length })
        : O.t("slides-outline-fr-no-matches", "No matches to replace"));
      return;
    }
    var before = target.ref.text;
    var after = before.slice(0, target.start) + inputs.replace + before.slice(target.end);
    writeRef(target.ref, before, after);
    O.pushUndo({
      label: O.t("slides-outline-fr-action-one", "replace one match"),
      undo: function () { writeRef(target.ref, after, before); },
      redo: function () { writeRef(target.ref, before, after); }
    });
    find(true);
    O.status(O.t("slides-outline-fr-replaced-one", "Replaced one match"));
  }

  function replaceAll() {
    if (staleDeck()) return;
    var inputs = readInputs();
    state.find = inputs.find;
    state.replace = inputs.replace;
    state.cases = inputs.cases;
    state.whole = inputs.whole;
    // Re-scan immediately before applying so a changed query can never write
    // text from the previous preview, and only exact current spans are edited.
    var current = collect(inputs);
    state.matches = current;
    if (!state.find) {
      renderList();
      O.status(O.t("slides-outline-fr-empty-query", "Type text to find"));
      return;
    }
    if (!current.length) {
      renderList();
      O.status(O.t("slides-outline-fr-no-matches", "No matches to replace"));
      return;
    }
    var groups = {};
    current.forEach(function (match) {
      var key = keyFor(match.ref);
      if (!groups[key]) groups[key] = { ref: match.ref, spans: [] };
      groups[key].spans.push({ start: match.start, end: match.end });
    });
    var changes = [];
    var replaced = 0;
    Object.keys(groups).forEach(function (key) {
      var group = groups[key];
      var before = group.ref.text;
      var after = applyPreview(before, group.spans, inputs.replace);
      // A span whose matched text already equals the replacement is a no-op;
      // counting it would report more replacements than the preview shows.
      var changed = group.spans.filter(function (span) {
        return before.slice(span.start, span.end) !== inputs.replace;
      }).length;
      if (changed > 0 && after !== before) {
        changes.push({ ref: group.ref, before: before, after: after });
        replaced += changed;
        writeRef(group.ref, before, after);
      }
    });
    if (!changes.length) {
      renderList();
      O.status(O.t("slides-outline-fr-no-changes", "Nothing changed"));
      return;
    }
    O.pushUndo({
      label: O.t("slides-outline-fr-action-all", "replace all matches"),
      undo: function () { changes.forEach(function (c) { writeRef(c.ref, c.after, c.before); }); },
      redo: function () { changes.forEach(function (c) { writeRef(c.ref, c.before, c.after); }); }
    });
    find(true);
    O.status(O.t("slides-outline-fr-replaced-all", "Replaced {n} item(s) — undo in one step", { n: replaced }));
  }

  function matchRow(match, list) {
    var row = O.el("div", "slides-fr-match");
    var label = O.el("span", "slides-fr-context", match.snippet);
    row.appendChild(label);
    var jump = O.el("button", "slides-tools-btn", O.t("slides-outline-jump", "Go to slide"), "slides-outline-jump");
    jump.type = "button";
    jump.addEventListener("click", function () { O.jump(match.ref.slideIndex); });
    var one = O.el("button", "slides-tools-btn", O.t("slides-outline-fr-replace-one", "Replace"), "slides-outline-fr-replace-one");
    one.type = "button";
    one.addEventListener("click", function () { replaceMatch(match); });
    row.appendChild(jump);
    row.appendChild(one);
    list.appendChild(row);
  }
  function renderList() {
    var list = O.$("#slides-fr-results");
    if (!list) return;
    list.textContent = "";
    state.matches.forEach(function (match) { matchRow(match, list); });
    if (!state.matches.length) {
      list.appendChild(O.el("p", "slides-tools-empty",
        O.t("slides-outline-fr-none", "No matches"), "slides-outline-fr-none"));
    }
  }

  function open() {
    var panel = O.openPanel("slides-find-replace-panel", function () {
      var root = O.el("section", "slides-tools-panel slides-fr-panel");
      var head = O.el("div", "slides-tools-panel-head");
      head.appendChild(O.el("h2", "", O.t("slides-outline-fr-title", "Find and replace"), "slides-outline-fr-title"));
      head.appendChild(O.localBadge());
      var close = O.el("button", "slides-tools-close", O.t("slides-outline-close", "Close"), "slides-outline-close");
      close.type = "button"; close.addEventListener("click", O.closePanels);
      head.appendChild(close);
      root.appendChild(head);

      var form = O.el("div", "slides-fr-form");
      var findInput = document.createElement("input");
      findInput.type = "search"; findInput.id = "slides-fr-find";
      findInput.setAttribute("data-i18n-placeholder", "slides-outline-fr-find");
      findInput.placeholder = O.t("slides-outline-fr-find", "Find in deck");
      findInput.setAttribute("aria-label", O.t("slides-outline-fr-find", "Find in deck"));
      var replaceInput = document.createElement("input");
      replaceInput.type = "text"; replaceInput.id = "slides-fr-replace";
      replaceInput.setAttribute("data-i18n-placeholder", "slides-outline-fr-replace");
      replaceInput.placeholder = O.t("slides-outline-fr-replace", "Replace with");
      replaceInput.setAttribute("aria-label", O.t("slides-outline-fr-replace", "Replace with"));
      form.appendChild(findInput); form.appendChild(replaceInput);

      var options = O.el("div", "slides-fr-options");
      var cases = document.createElement("input");
      cases.type = "checkbox"; cases.id = "slides-fr-case";
      var casesLabel = O.el("label");
      casesLabel.appendChild(O.el("span", "", O.t("slides-outline-fr-case", "Match case"), "slides-outline-fr-case"));
      casesLabel.appendChild(cases);
      var whole = document.createElement("input");
      whole.type = "checkbox"; whole.id = "slides-fr-whole";
      var wholeLabel = O.el("label");
      wholeLabel.appendChild(O.el("span", "", O.t("slides-outline-fr-whole", "Whole words"), "slides-outline-fr-whole"));
      wholeLabel.appendChild(whole);
      options.appendChild(casesLabel); options.appendChild(wholeLabel);
      form.appendChild(options);
      root.appendChild(form);

      var actions = O.el("div", "slides-tools-toolbar");
      var findBtn = O.el("button", "slides-tools-btn primary", O.t("slides-outline-fr-find-btn", "Find"), "slides-outline-fr-find-btn");
      findBtn.type = "button"; findBtn.addEventListener("click", find);
      var allBtn = O.el("button", "slides-tools-btn", O.t("slides-outline-fr-all", "Replace all"), "slides-outline-fr-all");
      allBtn.type = "button"; allBtn.addEventListener("click", replaceAll);
      var undoBtn = O.el("button", "slides-tools-btn slides-tools-undo", O.t("action-undo", "Undo"), "action-undo");
      undoBtn.type = "button"; undoBtn.addEventListener("click", O.undo);
      actions.appendChild(findBtn); actions.appendChild(allBtn); actions.appendChild(undoBtn);
      root.appendChild(actions);
      findInput.addEventListener("keydown", function (event) { if (event.key === "Enter") find(); });
      findInput.addEventListener("input", invalidatePreview);
      cases.addEventListener("change", invalidatePreview);
      whole.addEventListener("change", invalidatePreview);
      var results = O.el("div", "slides-fr-results"); results.id = "slides-fr-results";
      root.appendChild(results);
      return root;
    });
    // A panel reopened after a deck switch must not paint the old deck's rows.
    if (state.deck && state.deck !== O.deckId()) { state.matches = []; state.deck = O.deckId(); }
    renderList();
    O.$("#slides-fr-find").focus();
    return panel;
  }

  window.GBSlidesFindReplace = { open: open };
})();
