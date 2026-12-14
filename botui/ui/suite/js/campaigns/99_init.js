"use strict";

function initCampStudio() {
  var st = window.CampStudio.state;

  var channelSelect = document.getElementById("campaign-channel");
  if (channelSelect) {
    channelSelect.addEventListener("change", function () {
      var socialBtn = document.getElementById("studio-social-btn");
      st.channel = channelSelect.value;
      if (socialBtn) socialBtn.style.display = st.channel === "instagram" || st.channel === "facebook" ? "" : "none";
      window.CampStudio.events.emit("channel-changed", st.channel);
    });
  }

  var deviceToggle = document.getElementById("studio-device-toggle");
  if (deviceToggle) {
    deviceToggle.addEventListener("click", function () {
      st.device = st.device === "desktop" ? "mobile" : "desktop";
      deviceToggle.textContent = st.device === "desktop" ? "🖥 Desktop" : "📱 Mobile";
      window.CampStudio.events.emit("device-changed", st.device);
    });
  }

  var socialBtn = document.getElementById("studio-social-btn");
  if (socialBtn) {
    socialBtn.addEventListener("click", function () {
      window.CampStudio.api.createInstagram(
        window.CampStudio.preview.plainText(st.content),
        1,
        null
      ).then(function () {
        campaignsNotify(campaignsT("campaigns-instagram-scheduled",
          "Instagram campaign scheduled (AI content pipeline)."));
        window.CampStudio.monitor.load();
      }).catch(function (err) {
        campaignsNotify(campaignsT("campaigns-instagram-failed",
          "Instagram campaign failed: {message}", { message: err.message }), true);
      });
    });
  }

  var form = document.getElementById("campaign-form");
  if (form) {
    form.addEventListener("submit", function (e) { window.CampStudio.actions.save(e); });
  }

  // Keyboard equivalents for the frequent actions; Escape returns focus to the
  // control that opened the workspace (no drag-only interaction exists).
  document.addEventListener("keydown", function (event) {
    var modal = document.getElementById("campaign-modal");
    if (!modal || modal.style.display === "none") return;
    if (event.key === "Escape") {
      event.preventDefault();
      hideCampaignModal();
    } else if ((event.ctrlKey || event.metaKey) && event.key === "Enter") {
      var formEl = document.getElementById("campaign-form");
      if (!formEl) return;
      event.preventDefault();
      if (typeof formEl.requestSubmit === "function") formEl.requestSubmit();
      else formEl.dispatchEvent(new Event("submit", { cancelable: true, bubbles: true }));
    }
  });

  var newBtn = document.getElementById("campaign-new-btn");
  if (newBtn) {
    newBtn.addEventListener("click", function () { window.CampStudio.actions.showModal(); });
  }

  window.CampStudio.monitor.bindFilters();
  window.CampStudio.events.emit("content-changed", st.content);
  window.CampStudio.monitor.load();
}

function campStudioReady() {
  var cs = window.CampStudio;
  return !!cs && !!cs.state && !!cs.events && !!cs.api && !!cs.preview && !!cs.actions && !!cs.monitor;
}

function whenCampStudioReady(run) {
  if (campStudioReady()) { run(); return; }
  var attempts = 0;
  var timer = setInterval(function () {
    attempts += 1;
    if (campStudioReady()) { clearInterval(timer); run(); return; }
    if (attempts >= 100) {
      clearInterval(timer);
      console.error("Campaign Studio modules did not load");
    }
  }, 50);
}

(function(){ var __cb = function () {
  initCampStudio();
  var campaignsView = document.getElementById("campaigns-view");
  if (campaignsView) {
    var observer = new MutationObserver(function () {
      if (campaignsView.classList.contains("active")) {
        window.CampStudio.monitor.load();
      }
    });
    observer.observe(campaignsView, { attributes: true, attributeFilter: ["class"] });
  }
}; if (document.readyState === "loading") { document.addEventListener("DOMContentLoaded", function () { whenCampStudioReady(__cb); }); } else { whenCampStudioReady(__cb); } })();