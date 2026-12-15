"use strict";

(function (window) {
  const NOTE_KEY = "gb-slides-notes";
  const TRANS_KEY = "gb-slides-transitions";
  const ANIM_KEY = "gb-slides-animations";

  function readObj(k) { try { return gbStoreGet(k, {}); } catch (_) { return {}; } }
  function writeObj(k, obj) { try { localStorage.setItem(k, JSON.stringify(obj)); } catch (_) { window.gbLogError ? gbLogError(_, "writeObj") : console.error("writeObj", _); } }
  function escapeHtml(s) { return String(s).replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]); }

  const TRANSITIONS = ["none", "fade", "slide-left", "slide-right", "slide-up", "slide-down", "zoom-in", "zoom-out", "push-left", "push-right", "wipe-left", "wipe-right", "split-vertical", "split-horizontal", "reveal"];

  const ANIMATIONS = {
    "appear": { from: { opacity: 0 }, to: { opacity: 1 } },
    "fade-in": { from: { opacity: 0 }, to: { opacity: 1 } },
    "fade-out": { from: { opacity: 1 }, to: { opacity: 0 } },
    "fly-in-left": { from: { transform: "translateX(-100%)" }, to: { transform: "translateX(0)" } },
    "fly-in-right": { from: { transform: "translateX(100%)" }, to: { transform: "translateX(0)" } },
    "fly-in-top": { from: { transform: "translateY(-100%)" }, to: { transform: "translateY(0)" } },
    "fly-in-bottom": { from: { transform: "translateY(100%)" }, to: { transform: "translateY(0)" } },
    "zoom-in": { from: { transform: "scale(0.2)", opacity: 0 }, to: { transform: "scale(1)", opacity: 1 } },
    "zoom-out": { from: { transform: "scale(1.5)", opacity: 0 }, to: { transform: "scale(1)", opacity: 1 } },
    "spin": { from: { transform: "rotate(0deg)" }, to: { transform: "rotate(360deg)" } },
    "typewriter": { type: "typewriter" },
    "counter": { type: "counter" }
  };

  const MASTERS = {
    "title": { name: "Título", background: "var(--id-paper)", titleColor: "var(--id-ink)", bodyColor: "var(--id-text)", layout: "centered" },
    "content": { name: "Conteúdo", background: "var(--id-surface-solid)", titleColor: "var(--id-ink)", bodyColor: "var(--id-text)", layout: "header-body" },
    "two-col": { name: "Duas Colunas", background: "var(--id-surface-solid)", titleColor: "var(--id-ink)", bodyColor: "var(--id-text)", layout: "header-two-col" },
    "blank": { name: "Em Branco", background: "var(--id-paper)", titleColor: "var(--id-ink)", bodyColor: "var(--id-text)", layout: "blank" },
    "section": { name: "Seção", background: "var(--id-accent-soft)", titleColor: "var(--id-accent-text)", bodyColor: "var(--id-text)", layout: "centered" }
  };

  function init(canvas, options) {
    if (!canvas) return null;
    const self = Object.create(SlidesAdvancedProto);
    self.canvas = canvas;
    self.deckId = (options && options.deckId) || "current";
    self.timer = { start: 0, elapsed: 0, paused: true };
    self.rehearsal = null;
    self.presenterOn = false;
    self._bind();
    return self;
  }

  const SlidesAdvancedProto = {
    _bind: function () {
      const self = this;
      document.addEventListener("keydown", function (e) {
        if (e.target.tagName === "INPUT" || e.target.tagName === "TEXTAREA") return;
        if (e.key === "F5") { e.preventDefault(); self.startRehearsal(); }
        else if (e.key === "Escape") { self.stopRehearsal(); }
      });
    },
    addTransition: function (slideIndex, type, duration) {
      if (TRANSITIONS.indexOf(type) < 0) return false;
      const map = readObj(TRANS_KEY);
      if (!map[this.deckId]) map[this.deckId] = {};
      map[this.deckId][slideIndex] = { type: type, duration: duration || 600 };
      writeObj(TRANS_KEY, map);
      return true;
    },
    getTransition: function (slideIndex) {
      const map = readObj(TRANS_KEY);
      return (map[this.deckId] && map[this.deckId][slideIndex]) || { type: "none", duration: 600 };
    },
    listTransitions: function () { return TRANSITIONS.slice(); },
    addAnimation: function (slideIndex, elemId, type, opts) {
      if (!ANIMATIONS[type]) return false;
      const map = readObj(ANIM_KEY);
      if (!map[this.deckId]) map[this.deckId] = {};
      if (!map[this.deckId][slideIndex]) map[this.deckId][slideIndex] = [];
      map[this.deckId][slideIndex].push({ elemId: elemId, type: type, delay: (opts && opts.delay) || 0, duration: (opts && opts.duration) || 600, trigger: (opts && opts.trigger) || "click" });
      writeObj(ANIM_KEY, map);
      return true;
    },
    getAnimations: function (slideIndex) {
      const map = readObj(ANIM_KEY);
      return (map[this.deckId] && map[this.deckId][slideIndex]) || [];
    },
    playAnimation: function (anim, el) {
      if (!el) return;
      const def = ANIMATIONS[anim.type];
      if (!def) return;
      if (def.type === "typewriter") {
        const text = el.textContent;
        el.textContent = "";
        let i = 0;
        const tick = () => {
          if (i < text.length) { el.textContent += text.charAt(i); i++; setTimeout(tick, 30); }
        };
        tick();
        return;
      }
      if (def.type === "counter") {
        const target = parseFloat(el.textContent) || 0;
        let cur = 0;
        const tick = () => {
          cur += target / 30;
          if (cur >= target) { el.textContent = String(target); return; }
          el.textContent = String(Math.round(cur));
          setTimeout(tick, 30);
        };
        tick();
        return;
      }
      el.style.transition = "all " + anim.duration + "ms ease-out";
      el.style.transitionDelay = anim.delay + "ms";
      Object.keys(def.from).forEach(k => el.style[k] = def.from[k]);
      requestAnimationFrame(() => {
        Object.keys(def.to).forEach(k => el.style[k] = def.to[k]);
      });
    },
    setNotes: function (slideIndex, text) {
      const map = readObj(NOTE_KEY);
      if (!map[this.deckId]) map[this.deckId] = {};
      map[this.deckId][slideIndex] = text;
      writeObj(NOTE_KEY, map);
    },
    getNotes: function (slideIndex) {
      const map = readObj(NOTE_KEY);
      return (map[this.deckId] && map[this.deckId][slideIndex]) || "";
    },
    listNotes: function () {
      const map = readObj(NOTE_KEY);
      return (map && map[this.deckId]) || {};
    },
    listMasters: function () { return MASTERS; },
    getMaster: function (id) { return MASTERS[id] || MASTERS.blank; },
    applyMaster: function (slideIndex, masterId) {
      const m = this.getMaster(masterId);
      if (!this.canvas) return;
      const slides = this.canvas.querySelectorAll("[data-slide-index]");
      if (slides[slideIndex]) {
        slides[slideIndex].style.background = m.background;
        slides[slideIndex].dataset.master = masterId;
        slides[slideIndex].querySelectorAll(".slide-title").forEach(t => t.style.color = m.titleColor);
        slides[slideIndex].querySelectorAll(".slide-body, .slide-bullet").forEach(b => b.style.color = m.bodyColor);
      }
    },
    startRehearsal: function () {
      this.timer = { start: Date.now(), elapsed: 0, paused: false };
      this.rehearsal = { currentSlide: 0, autoAdvance: false, slidesCount: (this.canvas && this.canvas.querySelectorAll("[data-slide-index]").length) || 0 };
      this._renderRehearsalUI();
      if (document.documentElement.requestFullscreen) {
        document.documentElement.requestFullscreen().catch((err) => {
          console.debug("[gb-slides-advanced] Fullscreen request failed:", err);
        });
      }
    },
    stopRehearsal: function () {
      this.timer.paused = true;
      this.rehearsal = null;
      const ui = document.getElementById("gb-slides-rehearsal-ui");
      if (ui) ui.remove();
      if (document.fullscreenElement) document.exitFullscreen && document.exitFullscreen();
    },
    nextSlide: function () {
      if (this.rehearsal) {
        this.rehearsal.currentSlide = Math.min(this.rehearsal.currentSlide + 1, this.rehearsal.slidesCount - 1);
        this._renderRehearsalUI();
      }
    },
    prevSlide: function () {
      if (this.rehearsal) {
        this.rehearsal.currentSlide = Math.max(this.rehearsal.currentSlide - 1, 0);
        this._renderRehearsalUI();
      }
    },
    _renderRehearsalUI: function () {
      let ui = document.getElementById("gb-slides-rehearsal-ui");
      if (!ui) {
        ui = document.createElement("div");
        ui.id = "gb-slides-rehearsal-ui";
        ui.style.cssText = "position:fixed;top:0;left:0;right:0;bottom:0;background:var(--id-paper);z-index:var(--z-dropdown);color:var(--id-ink);display:flex;flex-direction:column;align-items:center;justify-content:center;";
        document.body.appendChild(ui);
      }
      const idx = this.rehearsal.currentSlide;
      const total = this.rehearsal.slidesCount;
      const notes = this.getNotes(idx);
      const elapsed = Math.floor((Date.now() - this.timer.start) / 1000);
      const mm = String(Math.floor(elapsed / 60)).padStart(2, "0");
      const ss = String(elapsed % 60).padStart(2, "0");
      ui.innerHTML = '<div style="text-align:center;max-width:80%;">' +
        '<div style="font-size:14px;color:var(--id-muted);margin-bottom:8px;">Slide ' + (idx + 1) + ' de ' + total + ' • ' + mm + ':' + ss + '</div>' +
        '<h1 style="font-size:48px;margin:0 0 24px 0;">Apresentação</h1>' +
        (notes ? '<div style="background:var(--id-surface-solid);border-radius:var(--id-radius-sm);padding:16px;margin:16px 0;text-align:left;font-size:14px;color:var(--id-text);"><b>Notas do apresentador:</b><br>' + escapeHtml(notes) + '</div>' : '') +
        '<div style="display:flex;gap:12px;justify-content:center;margin-top:24px;">' +
          '<button onclick="window.SlidesAdvanced && window.SlidesAdvanced._proto.prevSlide.call(window.SlidesAdvanced._instance)" style="padding:10px 24px;background:var(--id-fill);border:none;color:var(--id-ink);border-radius:var(--id-radius-sm);cursor:pointer;display:inline-flex;align-items:center;gap:6px;">' + (window.GBIcons ? window.GBIcons.html("chevronLeft", 15) : "") + ' Anterior</button>' +
          '<button onclick="window.SlidesAdvanced && window.SlidesAdvanced._proto.nextSlide.call(window.SlidesAdvanced._instance)" style="padding:10px 24px;background:var(--id-accent);border:none;color:var(--id-on-accent);border-radius:var(--id-radius-sm);cursor:pointer;display:inline-flex;align-items:center;gap:6px;">Próximo ' + (window.GBIcons ? window.GBIcons.html("chevronRight", 15) : "") + '</button>' +
          '<button onclick="window.SlidesAdvanced && window.SlidesAdvanced._proto.stopRehearsal.call(window.SlidesAdvanced._instance)" style="padding:10px 24px;background:var(--id-danger);border:none;color:var(--id-on-accent);border-radius:var(--id-radius-sm);cursor:pointer;">Sair (Esc)</button>' +
        '</div>' +
        '</div>';
    },
    showPresenterView: function (on) {
      this.presenterOn = !!on;
      let pv = document.getElementById("gb-slides-presenter-view");
      if (!on) { if (pv) pv.remove(); return; }
      if (!pv) {
        pv = document.createElement("div");
        pv.id = "gb-slides-presenter-view";
        pv.style.cssText = "position:fixed;bottom:16px;right:16px;width:480px;background:var(--id-surface-solid);border:1px solid var(--id-line);border-radius:8px;padding:12px;z-index:60;color:var(--id-ink);font-size:12px;";
        document.body.appendChild(pv);
      }
      const idx = this.rehearsal ? this.rehearsal.currentSlide : 0;
      const total = this.rehearsal ? this.rehearsal.slidesCount : 0;
      const notes = this.getNotes(idx);
      pv.innerHTML = '<h4 style="margin:0 0 8px 0;">Modo Apresentador</h4>' +
        '<div>Slide atual: ' + (idx + 1) + ' / ' + total + '</div>' +
        '<div>Próximo: ' + (idx + 2 <= total ? idx + 2 : "—") + '</div>' +
        (notes ? '<div style="margin-top:8px;border-top:1px solid var(--id-line);padding-top:8px;">' + escapeHtml(notes) + '</div>' : '');
    },
    suggestLayout: function (slideIndex) {
      const slides = this.canvas ? this.canvas.querySelectorAll("[data-slide-index]") : [];
      const slide = slides[slideIndex];
      if (!slide) return null;
      const title = slide.querySelector(".slide-title");
      const bodies = slide.querySelectorAll(".slide-body, .slide-bullet");
      const imgs = slide.querySelectorAll("img, .slide-image");
      if (imgs.length > 0 && bodies.length > 0) return "two-col";
      if (bodies.length > 5) return "content";
      if (title && bodies.length === 0) return "section";
      return "content";
    },
    applySuggestedLayout: function (slideIndex) {
      const m = this.suggestLayout(slideIndex);
      if (m) this.applyMaster(slideIndex, m);
      return m;
    },
    exportJSON: function () {
      return JSON.stringify({
        notes: this.listNotes(),
        transitions: readObj(TRANS_KEY)[this.deckId] || {},
        animations: readObj(ANIM_KEY)[this.deckId] || {}
      }, null, 2);
    },
    importJSON: function (data) {
      try {
        const obj = typeof data === "string" ? JSON.parse(data) : data;
        const nMap = readObj(NOTE_KEY);
        nMap[this.deckId] = obj.notes || {};
        writeObj(NOTE_KEY, nMap);
        const tMap = readObj(TRANS_KEY);
        tMap[this.deckId] = obj.transitions || {};
        writeObj(TRANS_KEY, tMap);
        const aMap = readObj(ANIM_KEY);
        aMap[this.deckId] = obj.animations || {};
        writeObj(ANIM_KEY, aMap);
        return true;
      } catch (_) { return false; }
    }
  };

  SlidesAdvancedProto._instance = null;
  const _origInit = init;
  function init2(canvas, options) {
    const inst = _origInit(canvas, options);
    SlidesAdvancedProto._instance = inst;
    return inst;
  }

  window.SlidesAdvanced = { init: init2, _proto: SlidesAdvancedProto, TRANSITIONS: TRANSITIONS, ANIMATIONS: ANIMATIONS, MASTERS: MASTERS };
})(window);
