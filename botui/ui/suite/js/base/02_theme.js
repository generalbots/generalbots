loadProductConfig();

if (appsBtn) {
  appsBtn.addEventListener("click", (e) => {
    e.stopPropagation();
    const isOpen = appsDropdown.classList.toggle("show");
    appsBtn.setAttribute("aria-expanded", isOpen);
    settingsPanel.classList.remove("show");
  });
}

if (settingsBtn) {
  settingsBtn.addEventListener("click", (e) => {
    e.stopPropagation();
    const isOpen = settingsPanel.classList.toggle("show");
    settingsBtn.setAttribute("aria-expanded", isOpen);
    appsDropdown.classList.remove("show");
    if (userMenu) {
      userMenu.style.display = "none";
      userAvatarBtn.setAttribute("aria-expanded", "false");
    }
  });
}

if (userAvatarBtn) {
  userAvatarBtn.addEventListener("click", (e) => {
    e.stopPropagation();
    const isOpen = userMenu.style.display === "none" || userMenu.style.display === "";
    userMenu.style.display = isOpen ? "block" : "none";
    userAvatarBtn.setAttribute("aria-expanded", isOpen);
    if (appsDropdown) appsDropdown.classList.remove("show");
    if (settingsPanel) settingsPanel.classList.remove("show");
    if (appsBtn) appsBtn.setAttribute("aria-expanded", "false");
    if (settingsBtn) settingsBtn.setAttribute("aria-expanded", "false");
  });
}

document.addEventListener("click", (e) => {
  if (appsDropdown && !appsDropdown.contains(e.target) && !appsBtn.contains(e.target)) {
    appsDropdown.classList.remove("show");
    appsBtn.setAttribute("aria-expanded", "false");
  }
  if (settingsPanel && !settingsPanel.contains(e.target) && !settingsBtn.contains(e.target)) {
    settingsPanel.classList.remove("show");
    settingsBtn.setAttribute("aria-expanded", "false");
  }
  if (userMenu && !userMenu.contains(e.target) && !userAvatarBtn.contains(e.target)) {
    userMenu.style.display = "none";
    userAvatarBtn.setAttribute("aria-expanded", "false");
  }
});

document.addEventListener("keydown", (e) => {
  if (e.key === "Escape") {
    if (appsDropdown) appsDropdown.classList.remove("show");
    if (settingsPanel) settingsPanel.classList.remove("show");
    if (userMenu) userMenu.style.display = "none";
    if (appsBtn) appsBtn.setAttribute("aria-expanded", "false");
    if (settingsBtn) settingsBtn.setAttribute("aria-expanded", "false");
    if (userAvatarBtn) userAvatarBtn.setAttribute("aria-expanded", "false");
  }
});

document.addEventListener("keydown", (e) => {
  if (e.altKey && !e.ctrlKey && !e.shiftKey) {
    const shortcuts = {
      1: "chat", 2: "drive", 3: "tasks", 4: "mail", 5: "calendar", 6: "meet",
      7: "paper", 8: "research", 9: "sources", 0: "analytics",
      a: "admin", m: "monitoring",
    };
    if (shortcuts[e.key]) {
      e.preventDefault();
      const link = document.querySelector(`a[href="#${shortcuts[e.key]}"]`);
      if (link) link.click();
      if (appsDropdown) appsDropdown.classList.remove("show");
    }
    if (e.key === ",") {
      e.preventDefault();
      if (settingsPanel) settingsPanel.classList.toggle("show");
    }
    if (e.key === "s") {
      e.preventDefault();
      const settingsLink = document.querySelector(`a[href="#settings"]`);
      if (settingsLink) settingsLink.click();
    }
  }
});

document.body.addEventListener("htmx:afterSwap", (e) => {
  if (e.detail.target.id === "main-content") {
    if (settingsPanel) settingsPanel.classList.remove("show");
  }
});

const themeOptions = document.querySelectorAll(".theme-option");
function activeThemeId() {
  return document.documentElement.getAttribute("data-theme") || "sentient";
}

function themeMetaColor() {
  const style = getComputedStyle(document.documentElement);
  const primary = style.getPropertyValue("--primary").trim()
    || style.getPropertyValue("--id-accent").trim();
  if (!primary) return style.getPropertyValue("--palette-84d669").trim();
  return /^(#|hsl\(|rgb\()/i.test(primary) ? primary : `hsl(${primary})`;
}

function updateThemeColor() {
  const metaTheme = document.querySelector('meta[name="theme-color"]');
  if (metaTheme) metaTheme.setAttribute("content", themeMetaColor());
}
function reflectTheme(theme) {
  themeOptions.forEach((o) => o.classList.toggle("active", o.getAttribute("data-theme") === theme));
  document.querySelectorAll(".theme-option").forEach((opt) => {
    opt.classList.toggle("active", opt.getAttribute("data-theme") === theme);
  });
  updateThemeColor();
}
updateThemeColor();
reflectTheme(activeThemeId());

themeOptions.forEach((option) => {
  option.addEventListener("click", () => {
    const theme = option.getAttribute("data-theme");
    if (window.GBTheme && typeof window.GBTheme.set === "function") window.GBTheme.set(theme);
    else if (window.ThemeManager && typeof window.ThemeManager.loadTheme === "function") window.ThemeManager.loadTheme(theme);
  });
});

window.addEventListener("gb:themechange", () => reflectTheme(activeThemeId()));

window.setTheme = function (theme) {
  const manager = window.GBTheme || window.ThemeManager;
  if (!manager || typeof manager.set !== "function") return Promise.resolve(false);
  // Announce only a committed change; a failed sheet already reports itself
  // with a localized retry, so an unconditional success toast is a lie.
  return Promise.resolve(manager.set(theme)).then((saved) => {
    if (saved === true) {
      const message = typeof window.gbT === "function"
        ? window.gbT("theme-updated", "Theme updated")
        : "Theme updated";
      if (window.GBToasts && typeof window.GBToasts.show === "function") {
        window.GBToasts.show(message, "", "success");
      } else if (window.showNotification) {
        window.showNotification(message, "success");
      }
    }
    return saved;
  });
};

function toggleQuickSetting(el) {
  el.classList.toggle("active");
  const setting = el.id.replace("toggle-", "");
  localStorage.setItem(`gb-${setting}`, el.classList.contains("active"));
}

["notifications", "sound", "compact"].forEach((setting) => {
  const saved = localStorage.getItem(`gb-${setting}`);
  const toggle = document.getElementById(`toggle-${setting}`);
  if (toggle && saved !== null) toggle.classList.toggle("active", saved === "true");
});
