"use strict";
/* Assistant workshop guide, engine comparison and machine card (#3296).
   Split from 01_workshop.js to keep each parity module under the 450-line
   budget; loaded right after it by assistant-parity/99_init.js. */
(function () {
  var P = window.GBChatAssistantParity = window.GBChatAssistantParity || {};
  var S = P.workshopShared || {};
  var T = S.T, esc = S.esc, gb = S.gb, pairText = S.pairText, mark = S.mark,
    announce = S.announce, verdict = S.verdict, facts = S.facts,
    machineFits = S.machineFits, findMode = S.findMode,
    ICONS = S.ICONS || {}, MODES = S.MODES || [], MODE_TEXT = S.MODE_TEXT || {},
    MODE_SUB = S.MODE_SUB || {}, ROWS = S.ROWS || [];

  function guide() {
    return '<section class="gb-parity-section gb-parity-guide"><div class="gb-parity-guide-head"><strong>' +
      esc(T("chat-parity-guide", "Not sure which to pick?")) + '</strong> <span class="gb-parity-hint">' +
      esc(T("chat-parity-guide-sub", "Answer two questions.")) + '</span></div><div class="gb-parity-guide-body" aria-live="polite"></div></section>';
  }
  function compare(data) {
    var active = (data.cfg && data.cfg.mode) || "", all = {};
    MODES.forEach(function (mode) { all[mode] = facts(mode, data); });
    var html = '<h3 class="gb-parity-section-title">' + esc(T("chat-parity-where", "Choose the engine")) + '</h3><p class="gb-parity-hint">' +
      esc(T("chat-parity-where-sub", "Compare the five ways to use the assistant. Select one to see what it needs.")) +
      '</p><div class="gb-parity-compare"><div class="gb-parity-grid" role="table"><div class="gb-parity-corner" role="columnheader"></div>';
    MODES.forEach(function (mode) {
      var available = findMode(data.modes, mode).available !== false;
      html += '<button type="button" class="gb-parity-head" data-mode="' + mode + '" data-col="' + mode + '"' +
        (active === mode ? ' data-inuse="1"' : "") + (available ? "" : " disabled") + ' role="columnheader">' +
        (ICONS[mode] || "") + '<span class="gb-parity-head-label">' + esc(pairText(MODE_TEXT[mode])) + '</span><span class="gb-parity-head-sub">' +
        esc(pairText(MODE_SUB[mode])) + '</span><span class="gb-parity-badges">' +
        (active === mode ? '<span class="gb-parity-badge gb-parity-badge-inuse">' + esc(T("chat-parity-in-use", "In use")) + "</span>" : "") +
        '<span class="gb-parity-badge gb-parity-badge-sugg">' + esc(T("chat-parity-suggested", "Suggested")) + "</span>" +
        (mode === "acp" ? '<span class="gb-parity-badge gb-parity-badge-soon">' + esc(T("chat-parity-coming-soon", "Coming soon")) + "</span>" : "") +
        "</span></button>";
    });
    ROWS.forEach(function (row) {
      html += '<div class="gb-parity-rowlabel" role="rowheader">' + esc(T(row[1], row[2])) + "</div>";
      MODES.forEach(function (mode) {
        var fact = all[mode][row[0]], note = row[0] === "needs" && all[mode].note
          ? '<small class="gb-parity-note">' + esc(all[mode].note) + "</small>" : "";
        html += '<div class="gb-parity-cell" data-col="' + mode + '" role="cell">' + mark(fact.k) + "<span>" +
          esc(T(fact.key, fact.fb)) + note + "</span></div>";
      });
    });
    return html + "</div></div>";
  }
  function mrow(label, value) {
    return '<div class="gb-parity-mrow"><span class="gb-parity-mkey">' + esc(label) + '</span><div class="gb-parity-mval">' + value + "</div></div>";
  }
  function machineCard(data) {
    var hw = data.hw || {}, v = data.verdict || verdict(data);
    var html = '<section class="gb-parity-section gb-parity-machine"><div class="gb-parity-mhead"><span class="gb-parity-kicker">' +
      esc(T("chat-parity-machine", "Your computer")) + '</span><span class="gb-parity-hint">' +
      esc(T("chat-parity-checked-now", "checked just now")) + "</span></div>";
    html += mrow(T("chat-parity-graphics-card", "Graphics card"), "<strong>" + esc(hw.device || T("chat-parity-none-found", "none found")) + "</strong>");
    html += mrow("CUDA", '<span class="gb-parity-inline">' + (hw.cuda_usable
      ? mark("yes") + esc(T("chat-parity-cuda-yes", "available: the model uses the card"))
      : mark("no") + esc(T("chat-parity-cuda-no", "unavailable: the model would use the processor"))) + "</span>");
    if (Number(hw.vram_gb)) { html += mrow(T("chat-parity-video-memory", "Video memory"), "<strong>" + esc(gb(hw.vram_gb)) + "</strong>"); }
    html += mrow(T("chat-parity-system-memory", "System memory"), esc(gb(hw.ram_gb)));
    if (hw.driver) { html += mrow(T("chat-parity-driver", "Driver"), esc(hw.driver)); }
    html += '<div class="gb-parity-verdict gb-parity-' + esc(v.tone) + '"><strong>' + esc(v.short) + "</strong>" +
      (v.long ? "<span>" + esc(v.long) + "</span>" : "") + "</div><p class=\"gb-parity-rule\">" +
      esc(T("chat-parity-rule", "How we measure: each model needs a minimum of video memory (the model file plus room for the conversation), from 6 GB for the smallest to 32 GB for the largest. With 25% more than the minimum it runs comfortably.")) + "</p></section>";
    return html;
  }

  function bindGuide(root, data) {
    var box = root && root.querySelector(".gb-parity-guide-body");
    if (!box) return;
    var hw = data.hw || {};
    function choice(index, icon, title, desc) {
      return '<button type="button" class="gb-parity-choice" data-a="' + index + '"><span class="gb-parity-choice-icon">' + icon +
        '</span><span class="gb-parity-choice-text"><strong>' + esc(title) + "</strong><small>" + esc(desc) + "</small></span></button>";
    }
    function ask(step, question, help, options, back) {
      box.innerHTML = '<div class="gb-parity-step"><span class="gb-parity-dots"><i class="gb-parity-on"></i><i class="' +
        (step > 1 ? "gb-parity-on" : "") + '"></i></span>' + esc(T("chat-parity-step", "Question %n of 2").replace("%n", String(step))) +
        (back ? '<button type="button" class="gb-parity-back">' + esc(T("chat-parity-back", "Back")) + "</button>" : "") +
        '</div><p class="gb-parity-q">' + esc(question) + '</p><p class="gb-parity-hint gb-parity-help">' + esc(help) +
        '</p><div class="gb-parity-choices">' + options.map(function (option, index) { return choice(index, option.icon, option.title, option.desc); }).join("") + "</div>";
      options.forEach(function (option, index) {
        var button = box.querySelector('[data-a="' + index + '"]');
        if (button) button.addEventListener("click", option.go);
      });
      if (back) { var backButton = box.querySelector(".gb-parity-back"); if (backButton) backButton.addEventListener("click", back); }
      var first = box.querySelector(".gb-parity-choice");
      if (first && step > 1) { first.focus(); }
    }
    function result(mode, text) {
      var grid = root.querySelector(".gb-parity-grid");
      if (grid) { grid.setAttribute("data-rec", mode); if (grid.scrollIntoView) { grid.scrollIntoView({ block: "nearest" }); } }
      var fact = facts(mode, data);
      var gains = ROWS.filter(function (row) { return ["privacy", "offline", "cost", "needs"].indexOf(row[0]) >= 0; })
        .map(function (row) { var value = fact[row[0]];
          return "<li>" + mark(value.k) + "<span><b>" + esc(T(row[1], row[2])) + ":</b> " + esc(T(value.key, value.fb)) + "</span></li>"; }).join("");
      box.innerHTML = '<div class="gb-parity-result"><span class="gb-parity-kicker">' +
        esc(T("chat-parity-pick", "Our suggestion for you")) + '</span><div class="gb-parity-result-name">' + (ICONS[mode] || "") +
        esc(pairText(MODE_TEXT[mode])) + '</div><p class="gb-parity-rec">' + esc(text) + '</p><p class="gb-parity-gains-title">' +
        esc(T("chat-parity-gains", "What you get with this option")) + '</p><ul class="gb-parity-gains">' + gains +
        '</ul><div class="gb-parity-actions"><button type="button" class="gb-parity-btn gb-parity-btn-accent" data-go="1">' +
        esc(T("chat-parity-show-me", "See how to turn it on")) + '</button><button type="button" class="gb-parity-btn" data-again="1">' +
        esc(T("chat-parity-restart", "Start over")) + "</button></div></div>";
      var go = box.querySelector('[data-go="1"]');
      if (go) { go.addEventListener("click", function () {
        if (grid) { grid.setAttribute("data-view", mode); }
        announce(root, pairText(MODE_TEXT[mode]) + " — " + T(fact.needs.key, fact.needs.fb));
      }); }
      var again = box.querySelector('[data-again="1"]');
      if (again) { again.addEventListener("click", start); }
      announce(root, pairText(MODE_TEXT[mode]) + " — " + T("chat-parity-pick", "Our suggestion for you"));
    }
    function secretBranch() {
      ask(2, T("chat-parity-q2-secret", "Does your organization have an AI server inside its internal network?"),
        T("chat-parity-q2-secret-help", "Ask your IT team. It is an address such as https://ai.agency.gov."), [
          { icon: ICONS.server, title: T("chat-parity-q2-yes", "Yes"), desc: T("chat-parity-q2-secret-yes-desc", "IT provides the address and the key"),
            go: function () { result("own_key", T("chat-parity-rec-own-net", "Use your organization’s server: your text stays inside the network, and IT looks after the capacity.")); } },
          { icon: ICONS.local, title: T("chat-parity-q2-no", "No, or I don’t know"), desc: T("chat-parity-q2-secret-no-desc", "Use this computer only"),
            go: function () {
              if (!machineFits(hw)) { result("own_key", T("chat-parity-rec-local-slow", "This machine has no graphics card for a local model. Use your organization’s server, inside your network.")); return; }
              result("local", Number(hw.vram_gb) >= 10
                ? T("chat-parity-rec-local", "Use On this computer: nothing leaves it, and this machine has a graphics card for it.")
                : T("chat-parity-rec-local-tight", "Use On this computer: nothing leaves it. The graphics card handles the smaller models; close other heavy programs first."));
            } }
        ], start);
    }
    function openBranch() {
      ask(2, T("chat-parity-q2-open", "Does your organization provide an AI server or key?"),
        T("chat-parity-q2-open-help", "For example an OpenAI or Azure key your organization pays for, or its own server."), [
          { icon: ICONS.server, title: T("chat-parity-q2-yes", "Yes"), desc: T("chat-parity-q2-yes-desc", "I have the address and the key"),
            go: function () { result("own_key", T("chat-parity-rec-own", "Use your organization’s server or key: the contract sets the cost and the limits.")); } },
          { icon: ICONS.none, title: T("chat-parity-q2-no", "No, or I don’t know"), desc: T("chat-parity-q2-no-desc", "I want to start without setting anything up"),
            go: function () { result("free", T("chat-parity-rec-free", "Start with the free model: nothing to set up. For confidential matters, prefer On this computer.")); } }
        ], start);
    }
    function start() {
      var grid = root.querySelector(".gb-parity-grid");
      if (grid) { grid.removeAttribute("data-rec"); }
      ask(1, T("chat-parity-q1", "Can what you write leave this computer?"),
        T("chat-parity-q1-help", "Think of case files, personal data and internal documents. If in doubt, assume they cannot."), [
          { icon: ICONS.lock, title: T("chat-parity-q1-no", "No, it must stay here"), desc: T("chat-parity-q1-no-desc", "Case files, personal data, internal documents"), go: secretBranch },
          { icon: ICONS.globe, title: T("chat-parity-q1-yes", "Yes, it can"), desc: T("chat-parity-q1-yes-desc", "Public text, drafts, research"), go: openBranch }
        ], null);
    }
    start();
  }
  function bindCompare(root, data) {
    var grid = root && root.querySelector(".gb-parity-grid");
    if (!grid) return;
    Array.prototype.forEach.call(root.querySelectorAll(".gb-parity-head"), function (button) {
      button.addEventListener("click", function () {
        var mode = button.getAttribute("data-mode");
        if (!mode) return;
        grid.setAttribute("data-view", mode);
        var need = facts(mode, data).needs;
        announce(root, pairText(MODE_TEXT[mode]) + " — " + T(need.key, need.fb));
      });
    });
  }

  P.workshopGuide = {
    guide: guide,
    compare: compare,
    machineCard: machineCard,
    bindGuide: bindGuide,
    bindCompare: bindCompare
  };
})();
