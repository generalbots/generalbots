"use strict";
(function (window) {
  var CSS_ID = "gb-slides-presenter-css";
  var laserActive = false;
  var laserDot = null;
  var laserTimer = null;
  var laserFrame = null;
  var panel = null;
  var listEl = null;
  var state = { presentationId: "current", questions: [], isPresenter: false, presenterName: null };

  function presId() {
    return (window.getSlidesPresentationId && window.getSlidesPresentationId()) || "";
  }
  function send(type, data) {
    if (window.GBCollab && window.GBCollab.send) window.GBCollab.send(type, data);
  }
  function announce(m) {
    if (window.GBCollabA11y && window.GBCollabA11y.announce) window.GBCollabA11y.announce(m);
  }
  function esc(s) {
    return String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }
  function tr(key, fallback, params) {
    var text = typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
    if (text === undefined || text === null) text = fallback;
    if (params && typeof text === "string") {
      Object.keys(params).forEach(function (name) {
        text = String(text).split("{" + name + "}").join(String(params[name]));
        text = text.split("{ $" + name + " }").join(String(params[name]));
        text = text.split("{$" + name + "}").join(String(params[name]));
      });
    }
    return String(text === undefined || text === null ? fallback : text);
  }
  function canvasHost() {
    return document.getElementById("slides-content");
  }
  function canvas() {
    var host = canvasHost();
    return host ? host.querySelector(".sl-canvas") : null;
  }

  function ensureCss() {
    if (document.getElementById(CSS_ID)) return;
    var css = [
      ".sl-laser-dot{position:fixed;width:14px;height:14px;margin:-7px 0 0 -7px;border-radius:50%;",
      "background:color-mix(in srgb, var(--id-danger) 25%, transparent);border:2px solid var(--id-danger-icon);pointer-events:none;z-index:var(--z-blocker);",
      "box-shadow:0 0 12px 3px color-mix(in srgb, var(--id-danger) 55%, transparent);transition:opacity .4s ease;opacity:0;}",
      ".sl-laser-dot.on{opacity:1;}",
      "#gb-qa-panel{position:fixed;top:0;right:0;bottom:0;width:380px;max-width:94vw;",
      "background:var(--id-ink);border-left:1px solid var(--id-ink);z-index:var(--z-blocker);display:flex;flex-direction:column;",
      "box-shadow:-8px 0 24px color-mix(in srgb, var(--id-ink) 40%, transparent);transform:translateX(100%);transition:transform .2s ease;",
      "font-family:var(--id-font-sans);}",
      "#gb-qa-panel.gqa-open{transform:translateX(0);}",
      "#gb-qa-panel .gqa-header{display:flex;align-items:center;gap:8px;padding:12px 14px;",
      "border-bottom:1px solid var(--id-ink);background:var(--id-ink);}",
      "#gb-qa-panel .gqa-title{flex:1;color:var(--id-gray-100);font-size:var(--id-text-sm);font-weight:600;}",
      "#gb-qa-panel .gqa-close{background:none;border:none;color:var(--id-gray-400);font-size:20px;",
      "line-height:1;cursor:pointer;padding:0 4px;}",
      "#gb-qa-panel .gqa-close:hover{color:var(--id-gray-100);}",
      "#gb-qa-panel .gqa-list{flex:1;overflow-y:auto;padding:12px 14px;display:flex;",
      "flex-direction:column;gap:10px;}",
      "#gb-qa-panel .gqa-empty{color:var(--id-gray-400);font-size:var(--id-text-xs);text-align:center;padding:24px 8px;}",
      "#gb-qa-panel .gqa-item{background:var(--id-ink);border:1px solid var(--id-ink);border-radius:8px;padding:10px 12px;}",
      "#gb-qa-panel .gqa-item.answered{opacity:.55;}",
      "#gb-qa-panel .gqa-meta{display:flex;align-items:center;gap:8px;margin-bottom:6px;}",
      "#gb-qa-panel .gqa-author{color:var(--id-gray-100);font-weight:600;font-size:var(--id-text-xs);flex:1;",
      "overflow:hidden;text-overflow:ellipsis;white-space:nowrap;}",
      "#gb-qa-panel .gqa-badge{font-size:var(--id-text-xs);padding:2px 8px;border-radius:999px;font-weight:600;}",
      "#gb-qa-panel .gqa-badge.answered{background:var(--id-success-soft);color:var(--id-success-text);}",
      "#gb-qa-panel .gqa-badge.open{background:var(--id-warn-soft);color:var(--id-warn-text);}",
      "#gb-qa-panel .gqa-text{color:var(--id-gray-300);font-size:var(--id-text-xs);line-height:1.5;word-break:break-word;}",
      "#gb-qa-panel .gqa-actions{display:flex;gap:6px;margin-top:8px;}",
      "#gb-qa-panel .gqa-actions button{background:var(--id-ink);border:1px solid var(--id-ink);color:var(--id-accent-light);",
      "border-radius:6px;padding:4px 10px;font-size:var(--id-text-xs);cursor:pointer;}",
      "#gb-qa-panel .gqa-actions button:hover{background:var(--id-ink);}",
      "#gb-qa-panel .gqa-compose{display:flex;gap:8px;padding:12px 14px;border-top:1px solid var(--id-ink);}",
      "#gb-qa-panel .gqa-input{flex:1;background:var(--id-ink);border:1px solid var(--id-ink);border-radius:6px;",
      "color:var(--id-gray-100);padding:8px 10px;font-size:var(--id-text-xs);resize:none;min-height:36px;}",
      "#gb-qa-panel .gqa-send{background:var(--id-accent);border:none;color:var(--id-on-accent);border-radius:6px;",
      "padding:0 14px;font-size:var(--id-text-xs);cursor:pointer;}",
      "#gb-qa-panel .gqa-send:hover{background:var(--id-hl-function);}",
      ".sl-presenter-badge{font-size:var(--id-text-xs);font-weight:600;padding:2px 8px;border-radius:999px;",
      "background:var(--id-warn-soft);color:var(--id-warn-text);display:none;}",
      ".slides-toolbar .btn-icon.active{background:var(--id-accent);color:var(--id-on-accent);border-color:var(--id-accent);}"
    ].join("");
    var style = document.createElement("style");
    style.id = CSS_ID;
    style.textContent = css;
    document.head.appendChild(style);
  }

  function ensureLaserDot() {
    if (laserDot && laserDot.parentNode) return laserDot;
    laserDot = document.createElement("div");
    laserDot.className = "sl-laser-dot";
    document.body.appendChild(laserDot);
    return laserDot;
  }

  function showLaser(msg) {
    var cv = canvas();
    if (!cv || !msg || !msg.data) return;
    var x = typeof msg.data.x === "number" ? msg.data.x : null;
    var y = typeof msg.data.y === "number" ? msg.data.y : null;
    if (x === null || y === null) { hideLaser(); return; }
    var rect = cv.getBoundingClientRect();
    var dot = ensureLaserDot();
    dot.style.left = (rect.left + x * rect.width) + "px";
    dot.style.top = (rect.top + y * rect.height) + "px";
    dot.classList.add("on");
    clearTimeout(laserTimer);
    laserTimer = setTimeout(hideLaser, 900);
  }

  function hideLaser() {
    if (laserDot) laserDot.classList.remove("on");
  }

  function onCanvasMove(e) {
    if (!laserActive) return;
    var cv = canvas();
    if (!cv) return;
    var rect = cv.getBoundingClientRect();
    if (laserFrame) return;
    laserFrame = window.requestAnimationFrame(function () {
      laserFrame = null;
      send("laser", {
        data: {
          slide_index: parseInt((cv.dataset.slideId) || "0", 10) || 0,
          x: Math.max(0, Math.min(1, (e.clientX - rect.left) / rect.width)),
          y: Math.max(0, Math.min(1, (e.clientY - rect.top) / rect.height))
        }
      });
    });
  }

  function toggleLaser() {
    laserActive = !laserActive;
    var btn = document.getElementById("laserBtn");
    if (btn) btn.classList.toggle("active", laserActive);
    var host = canvasHost();
    if (host) {
      if (laserActive) host.addEventListener("mousemove", onCanvasMove);
      else host.removeEventListener("mousemove", onCanvasMove);
    }
    announce(laserActive
      ? tr("slides-laser-on", "Laser pointer on")
      : tr("slides-laser-off", "Laser pointer off"));
  }

  function ensurePanel() {
    ensureCss();
    if (panel && panel.parentNode) return panel;
    panel = document.createElement("div");
    panel.id = "gb-qa-panel";
    panel.setAttribute("role", "dialog");
    panel.setAttribute("aria-label", tr("slides-qa-aria", "Questions"));
    panel.innerHTML =
      '<div class="gqa-header">' +
      '<span class="gqa-title" data-i18n="slides-qa-title">' + esc(tr("slides-qa-title", "Questions & answers")) + '</span>' +
      '<button class="gqa-close" title="' + esc(tr("action-close", "Close")) + '" aria-label="' + esc(tr("action-close", "Close")) + '" data-i18n-title="action-close" data-i18n-aria-label="action-close">×</button>' +
      '</div>' +
      '<div class="gqa-list"></div>' +
      '<div class="gqa-compose">' +
      '<textarea class="gqa-input" placeholder="' + esc(tr("slides-qa-placeholder", "Ask a question…")) + '" aria-label="' + esc(tr("slides-qa-question-aria", "Question")) + '" data-i18n-placeholder="slides-qa-placeholder" data-i18n-aria-label="slides-qa-question-aria"></textarea>' +
      '<button class="gqa-send" data-i18n="slides-qa-ask">' + esc(tr("slides-qa-ask", "Ask")) + '</button>' +
      '</div>';
    document.body.appendChild(panel);
    listEl = panel.querySelector(".gqa-list");
    panel.querySelector(".gqa-close").addEventListener("click", closeQa);
    var input = panel.querySelector(".gqa-input");
    var sendBtn = panel.querySelector(".gqa-send");
    function doSend() {
      var text = input.value.trim();
      if (!text) return;
      input.value = "";
      send("question", { data: { text: text } });
      state.questions.unshift({
        id: "local-" + Date.now(), author_name: tr("slides-qa-you", "You"), text: text,
        upvotes: 0, answered: false
      });
      renderQuestions();
      announce(tr("slides-qa-question-asked", "Question asked"));
    }
    sendBtn.addEventListener("click", doSend);
    input.addEventListener("keydown", function (e) {
      if (e.key === "Enter" && !e.shiftKey) { e.preventDefault(); doSend(); }
    });
    return panel;
  }

  function fetchQuestions() {
    return fetch("/api/slides/" + encodeURIComponent(presId()) + "/questions")
      .then(function (r) { return r.ok ? r.json() : { questions: [] }; })
      .catch(function () { return { questions: [] }; })
      .then(function (d) { return d.questions || []; });
  }

  function renderQuestions() {
    if (!listEl) return;
    if (!state.questions.length) {
      listEl.innerHTML = '<div class="gqa-empty">' +
        esc(tr("slides-qa-empty", "No questions yet — be the first to ask.")) + '</div>';
      return;
    }
    listEl.innerHTML = state.questions.map(function (q) {
      var answered = !!q.answered;
      return '<div class="gqa-item' + (answered ? " answered" : "") + '">' +
        '<div class="gqa-meta">' +
        '<span class="gqa-author">' + esc(q.author_name || q.author_id || tr("slides-qa-anonymous", "Anonymous")) + '</span>' +
        '<span class="gqa-badge ' + (answered ? "answered" : "open") + '">' +
        esc(answered ? tr("slides-qa-answered", "answered") : tr("slides-qa-open", "open")) + '</span>' +
        '</div>' +
        '<div class="gqa-text">' + esc(q.text) + '</div>' +
        '<div class="gqa-actions">' +
        '<button data-q="' + esc(q.id) + '" data-act="upvote">' + (window.GBIcons ? window.GBIcons.html("chevronUp", 13) : "") + ' ' + (q.upvotes || 0) + '</button>' +
        '<button data-q="' + esc(q.id) + '" data-act="answered">' +
        esc(answered ? tr("slides-qa-reopen", "Reopen") : tr("slides-qa-mark-answered", "Mark answered")) + '</button>' +
        '</div>' +
        '</div>';
    }).join("");
  }

  function bindPanelActions() {
    if (!panel) return;
    panel.querySelectorAll("[data-q][data-act]").forEach(function (btn) {
      btn.addEventListener("click", function () {
        var id = btn.dataset.q;
        var act = btn.dataset.act;
        if (act === "upvote") {
          send("question_upvote", { data: { question_id: id } });
          state.questions.forEach(function (q) { if (q.id === id) q.upvotes = (q.upvotes || 0) + 1; });
        } else {
          send("question_answered", { data: { question_id: id } });
          state.questions.forEach(function (q) { if (q.id === id) q.answered = !q.answered; });
        }
        renderQuestions();
        bindPanelActions();
      });
    });
  }

  function openQa() {
    ensurePanel();
    panel.classList.add("gqa-open");
    fetchQuestions().then(function (list) {
      state.questions = list.slice();
      renderQuestions();
      bindPanelActions();
    });
    announce(tr("slides-qa-opened", "Questions panel opened"));
  }

  function closeQa() {
    if (panel) panel.classList.remove("gqa-open");
  }

  function toggleQa() {
    if (panel && panel.classList.contains("gqa-open")) closeQa();
    else openQa();
  }

  function question(msg) {
    if (!msg || !msg.data || !msg.data.text) return;
    state.questions.unshift({
      id: msg.data.question_id || ("q-" + Date.now()),
      author_name: msg.user_name || tr("slides-qa-attendee", "Attendee"),
      text: msg.data.text,
      upvotes: 0,
      answered: false
    });
    if (panel && panel.classList.contains("gqa-open")) { renderQuestions(); bindPanelActions(); }
    announce(tr("slides-qa-asked", "{name} asked a question", {
      name: msg.user_name || tr("slides-qa-attendee", "Attendee")
    }));
  }

  function presenterBadge() {
    var b = document.getElementById("presenterBadge");
    if (!b) return;
    b.style.display = state.isPresenter ? "inline-flex" : "none";
  }

  function takePresenter() {
    send("presenter_take");
    state.isPresenter = true;
    presenterBadge();
    announce(tr("slides-qa-presenting", "You are now presenting"));
  }

  function releasePresenter() {
    send("presenter_release");
    state.isPresenter = false;
    presenterBadge();
    announce(tr("slides-qa-stopped-presenting", "You stopped presenting"));
  }

  function presenter(msg) {
    if (!msg) return;
    if (msg.msg_type === "presenter_release") {
      state.isPresenter = false;
      state.presenterName = null;
    } else {
      state.presenterName = msg.user_name || null;
    }
    presenterBadge();
  }

  function remoteNav(msg) {
    if (!msg || msg.slide_index === undefined || msg.slide_index === null) return;
    var idx = Number(msg.slide_index);
    var thumbs = window.GBSlidesThumbWindow && window.GBSlidesThumbWindow.railNodes
      ? window.GBSlidesThumbWindow.railNodes()
      : document.querySelectorAll(".sl-thumb");
    if (thumbs[idx]) thumbs[idx].click();
    announce(tr("slides-qa-moved", "{name} moved to slide {n}", {
      name: msg.user_name || tr("slides-qa-presenter", "Presenter"),
      n: idx + 1
    }));
  }

  function refreshQa() {
    if (!panel || !panel.classList.contains("gqa-open")) return;
    fetchQuestions().then(function (list) {
      state.questions = list.slice();
      renderQuestions();
      bindPanelActions();
    });
  }

  function refreshPresenterStatus() {
    fetch("/api/slides/" + encodeURIComponent(presId()) + "/presenter-control")
      .then(function (r) { return r.ok ? r.json() : {}; })
      .catch(function () { return {}; })
      .then(function (d) {
        if (d.presenter) {
          state.isPresenter = d.presenter.presenter_id === (window.GBCollab && window.GBCollab.getUser().id);
          state.presenterName = d.presenter.presenter_name;
          presenterBadge();
        }
      });
  }

  window.SlidesPresenter = {
    laser: showLaser,
    remoteNav: remoteNav,
    question: question,
    presenter: presenter,
    toggleLaser: toggleLaser,
    toggleQa: toggleQa,
    openQa: openQa,
    closeQa: closeQa,
    takePresenter: takePresenter,
    releasePresenter: releasePresenter,
    togglePresenter: function () {
      if (state.isPresenter) releasePresenter();
      else takePresenter();
    },
    isPresenter: function () { return state.isPresenter; },
    submitQuestion: function (text) {
      if (!text) return;
      send("question", { data: { text: text } });
    },
    upvote: function (id) { send("question_upvote", { data: { question_id: id } }); },
    markAnswered: function (id) { send("question_answered", { data: { question_id: id } }); },
    refreshQa: refreshQa,
    refreshPresenterStatus: refreshPresenterStatus
  };
})(window);
