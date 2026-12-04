const appsBtn = document.getElementById("apps-btn");
const appsDropdown = document.getElementById("apps-dropdown");
const settingsBtn = document.getElementById("settings-btn");
const settingsPanel = document.getElementById("settings-panel");
const userAvatarBtn = document.getElementById("userAvatar");
const userMenu = document.getElementById("userMenu");

window.productConfig = null;

async function loadProductConfig() {
  try {
    const response = await fetch("/api/product");
    if (response.ok) {
      window.productConfig = await response.json();
      if (!Array.isArray(window.productConfig.apps)) {
        window.productConfig.apps = [];
      }
      applyProductConfig(window.productConfig);
    }
  } catch (e) {
    console.warn("Failed to load product config:", e);
  }
}

function applyProductConfig(config) {
  if (!config) return;

  if (config.name && config.name !== "General Bots") {
    document.title = document.title.replace("General Bots", config.name);
    document.querySelectorAll("[data-brand]").forEach((el) => {
      el.textContent = el.textContent.replace("General Bots", config.name);
    });
  }

  if (config.theme && !localStorage.getItem("gb-theme")) {
    document.body.setAttribute("data-theme", config.theme);
    localStorage.setItem("gb-theme", config.theme);
  }

  if (config.apps && Array.isArray(config.apps)) {
    let effectiveApps = config.apps;

    if (config.compiled_features && Array.isArray(config.compiled_features)) {
      const compiledSet = new Set(
        config.compiled_features.map((f) => f.toLowerCase()),
      );
      effectiveApps = effectiveApps.filter(
        (app) =>
          compiledSet.has(app.toLowerCase()) ||
          app.toLowerCase() === "settings" ||
          app.toLowerCase() === "auth" ||
          app.toLowerCase() === "admin",  
      );

      hideNonCompiledUI(compiledSet);
    }

    filterAppsByConfig(effectiveApps);

    const hasVisibleApps = effectiveApps.length > 0;

    if (config.menu_launcher_enabled === false || !hasVisibleApps) {
      const appsButton = document.getElementById("appsButton");
      if (appsButton) {
        appsButton.style.display = "none";
      }
      const appsMenuContainer = document.querySelector(".apps-menu-container");
      if (appsMenuContainer) {
        appsMenuContainer.style.display = "none";
      }
    }
  }

  if (config.terminal_available === false) {
    document
      .querySelectorAll('[data-app-id="terminal"], [data-terminal-shortcut]')
      .forEach((el) => {
        el.style.display = "none";
        el.classList.add("hidden-uncompiled");
      });
  }

  if (config.search_enabled === false) {
    const omnibox = document.getElementById("omnibox");
    if (omnibox) {
      omnibox.style.display = "none";
    }
    const headerCenter = document.querySelector(".header-center");
    if (headerCenter) {
      headerCenter.style.display = "none";
    }
  }

  if (config.sidebar === false) {
    const sidebar = document.getElementById("chatSidebar");
    if (sidebar) {
      sidebar.style.display = "none";
    }
  }

  if (config.logo) {
    const logoEl = document.querySelector(".header-logo img, .logo img");
    if (logoEl) logoEl.src = config.logo;
  }

  if (config.primary_color) {
    document.documentElement.style.setProperty(
      "--primary",
      config.primary_color,
    );
  }

  if (config.docs_url) {
    document.querySelectorAll('a[href*="docs.pragmatismo"]').forEach((el) => {
      el.href = config.docs_url;
    });
  }

  if (config.copyright) {
    document.querySelectorAll(".copyright, .footer-copyright").forEach((el) => {
      el.textContent = config.copyright;
    });
  }

  try {
    document.dispatchEvent(new CustomEvent("gb-product-config", { detail: config }));
  } catch (e) {
    console.warn("Could not announce product config:", e);
  }
}

function hideNonCompiledUI(compiledSet) {
  document.querySelectorAll("[data-feature]").forEach((el) => {
    const feature = el.getAttribute("data-feature").toLowerCase();
    if (
      !compiledSet.has(feature) &&
      feature !== "settings" &&
      feature !== "admin"
    ) {
      el.style.display = "none";
      el.classList.add("hidden-uncompiled");
    }
  });

  compiledSet.forEach((feature) => {
  });
}

function isAppHidden(appName) {
  if (!appName) return false;
  const hidden = (window.productConfig && window.productConfig.hidden_apps) || [];
  const id = String(appName).toLowerCase();
  return hidden.some((entry) => String(entry).toLowerCase() === id);
}
window.isAppHidden = isAppHidden;

function filterAppsByConfig(enabledApps) {
  const enabledSet = new Set(
    enabledApps.map((a) => a.toLowerCase()).filter((a) => !isAppHidden(a)),
  );

  document.querySelectorAll("[data-app], [data-section]").forEach((el) => {
    const appName = (
      el.getAttribute("data-app") || el.getAttribute("data-section")
    ).toLowerCase();
    if (!enabledSet.has(appName) || isAppHidden(appName)) {
      el.style.display = "none";
    }
  });

  document.querySelectorAll(".app-item").forEach((el) => {
    const href = el.getAttribute("href") || el.getAttribute("hx-get") || "";
    const appMatch = href.match(
      /[\/#](chat|mail|calendar|drive|tasks|docs|paper|sheet|slides|meet|research|sources|analytics|admin|monitoring|settings|integrations|automations|connectors)/i,
    );
    if (appMatch) {
      const appName = appMatch[1].toLowerCase();
      const previewOn = !!(window.GBPreviewMode && window.GBPreviewMode.isOn());
      const isPreview =
        typeof window.isPreviewId === "function" && window.isPreviewId(appName);
      if (!enabledSet.has(appName) || isAppHidden(appName) || (isPreview && !previewOn)) {
        el.style.display = "none";
      }
    }
  });
}

function isAppEnabled(appName) {
  if (isAppHidden(appName)) return false;
  if (
    String(appName || "").toLowerCase() === "terminal" &&
    window.productConfig &&
    window.productConfig.terminal_available === false
  ) {
    return false;
  }
  if (!window.productConfig || !window.productConfig.apps) return true;
  return window.productConfig.apps
    .map((a) => a.toLowerCase())
    .includes(appName.toLowerCase());
}
