(function (window) {
  "use strict";
  var S = window.__GBSettingsMain;
  var showToast = S.showToast;

window.showSection = function (sectionId, navElement) {
  document.querySelectorAll(".settings-section").forEach(function (s) {
    s.classList.remove("active");
  });
  document.querySelectorAll(".nav-item").forEach(function (i) {
    i.classList.remove("active");
  });
  var section = document.getElementById(sectionId + "-section");
  if (section) section.classList.add("active");
  if (navElement) navElement.classList.add("active");
  history.replaceState(null, "", "#" + sectionId);
  // replaceState does not emit hashchange, and compact navigation may bypass anchor clicks.
  if (sectionId === "ai-accounts" && section) window.loadAiAccounts?.();
};
if (typeof showToast === "function") window.showToast = showToast;
window.previewAvatar = function (input) {
  if (input.files && input.files[0]) {
    var reader = new FileReader();
    reader.onload = function (e) {
      var avatar = document.getElementById("current-avatar");
      if (avatar)
        avatar.innerHTML = '<img src="' + e.target.result + '" alt="Avatar">';
    };
    reader.readAsDataURL(input.files[0]);
  }
};
window.removeAvatar = function () {
  var avatar = document.getElementById("current-avatar");
  if (avatar) avatar.innerHTML = "<span>JD</span>";
  showToast("Avatar removed");
};

function initFromHash() {
  var hash = window.location.hash.slice(1);
  if (hash) {
    var navItem = document.querySelector('.nav-item[href="#' + hash + '"]');
    if (navItem) showSection(hash, navItem);
  }
}

window.togglePreviewMode = function (el) {
  if (window.GBPreviewMode) {
    GBPreviewMode.set(el.checked);
  }
};

function syncPreviewToggle() {
  var el = document.getElementById("settings-preview-toggle");
  if (el && window.GBPreviewMode) el.checked = GBPreviewMode.isOn();
}
window.addEventListener("gb-preview-changed", syncPreviewToggle);

function openAssistantShell() {
  try { localStorage.setItem("gb-shell-override", "assistant"); }
  catch (e) {   }
  window.location.replace("/suite/assistant/assistant.html");
}
function bindShellSwitch() {
  var button = document.getElementById("settings-shell-assistant-btn");
  if (!button || button.dataset.shellBound === "1") { return; }
  button.dataset.shellBound = "1";
  button.addEventListener("click", openAssistantShell);
}
document.addEventListener("htmx:load", bindShellSwitch);
document.addEventListener("htmx:afterSwap", bindShellSwitch);
bindShellSwitch();

window.toggleIndexAllDrive = function (el) {
  var enabled = !!el.checked;
  try {
    localStorage.setItem("gb-index-all-drive", enabled ? "true" : "false");
  } catch (e) { window.gbLogError ? gbLogError(e, "toggleIndexAllDrive") : console.error("toggleIndexAllDrive", e); }
  showToast(
    enabled
      ? "Drive files enabled as chat context"
      : "Drive files removed from chat context",
  );
  window.dispatchEvent(
    new CustomEvent("gb-index-all-drive-changed", {
      detail: { enabled: enabled },
    }),
  );
};
function syncIndexAllDrive() {
  var el = document.getElementById("settings-index-all-drive");
  if (!el) return;
  try {
    el.checked = localStorage.getItem("gb-index-all-drive") !== "false";
  } catch (e) {
    el.checked = true;
  }
}

function applyPreviewSimplifying() {
  if (window.GBNavRegistry) {
    window.GBNavRegistry.applyNavVisibility();
  }
  document.querySelectorAll(".settings-section").forEach(function (section) {
    var id = String(section.id || "");
    if (!/-section$/.test(id)) { return; }
    var navId = id.replace(/-section$/, "");
    var nav = document.querySelector('.settings-nav a[href="#' + navId + '"]');
    if (!nav) { return; }
    var visible = !nav.hidden;
    section.style.display = visible ? "" : "none";
    if (!visible) { section.classList.remove("active"); }
  });
  var active = document.querySelector(".settings-nav .nav-item.active");
  if (!active || active.hidden) {
    var profile = document.querySelector('.settings-nav .nav-item[href="#profile"]');
    if (profile) showSection("profile", profile);
  }
}
window.addEventListener("gb-preview-changed", applyPreviewSimplifying);
document.addEventListener("htmx:load", applyPreviewSimplifying);
document.addEventListener("htmx:afterSwap", applyPreviewSimplifying);
document.addEventListener("htmx:load", syncPreviewToggle);
  S.showSection = showSection;
  S.initFromHash = initFromHash;
  S.syncPreviewToggle = syncPreviewToggle;
  S.syncIndexAllDrive = syncIndexAllDrive;
  S.applyPreviewSimplifying = applyPreviewSimplifying;
})(window);
