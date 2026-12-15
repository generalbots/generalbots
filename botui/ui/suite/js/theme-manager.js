"use strict";
const ThemeManager = (() => {
  const state = window.GBThemeState;
  const translate = (key, fallback, params) => typeof window.gbT === "function"
    ? window.gbT(key, fallback, params)
    : window.GBAssistant?.t(key, fallback) || fallback;

  const themes = [
    { id: "default", name: "Default", file: "default.css", category: "recommended" },
    { id: "mindfulness", name: "Mindfulness", file: "mindfulness.css", category: "recommended" },
    { id: "aurora", name: "Aurora", file: "aurora.css", category: "fluent" },
    { id: "mica", name: "Mica", file: "mica.css", category: "fluent" },
    { id: "sonoma", name: "Sonoma", file: "sonoma.css", category: "fluent" },
    { id: "nord", name: "Nord", file: "nord.css", category: "fluent" },
    { id: "carbon", name: "Carbon", file: "carbon.css", category: "fluent" },
    { id: "high-contrast", name: "High contrast", file: "high-contrast.css", category: "accessibility" },
    { id: "paper", name: "Paper", file: "paper.css", category: "fluent" },
    { id: "light", name: "Light", file: "light.css" },
    { id: "minimal-organico", name: "Minimal Organic", file: "minimal-organico.css", category: "v15" },
    { id: "glass-premium", name: "Glass Premium", file: "glass-premium.css", category: "v15" },
    { id: "dark-glass", name: "Dark+Glass", file: "dark-glass.css", category: "v15" },
    { id: "neon-futurista", name: "Neon Futurist", file: "neon-futurista.css", category: "v15" },
    { id: "orange", name: "Orange", file: "orange.css" },
    { id: "cyberpunk", name: "Cyberpunk", file: "cyberpunk.css" },
    { id: "retrowave", name: "Retrowave", file: "retrowave.css" },
    { id: "vapordream", name: "Vapor Dream", file: "vapordream.css" },
    { id: "y2kglow", name: "Y2K", file: "y2kglow.css" },
    { id: "3dbevel", name: "3D Bevel", file: "3dbevel.css" },
    { id: "arcadeflash", name: "Arcade", file: "arcadeflash.css" },
    { id: "discofever", name: "Disco", file: "discofever.css" },
    { id: "grungeera", name: "Grunge", file: "grungeera.css" },
    { id: "jazzage", name: "Jazz", file: "jazzage.css" },
    { id: "mellowgold", name: "Mellow", file: "mellowgold.css" },
    { id: "midcenturymod", name: "Mid Century", file: "midcenturymod.css" },
    { id: "polaroidmemories", name: "Polaroid", file: "polaroidmemories.css" },
    { id: "saturdaycartoons", name: "Cartoons", file: "saturdaycartoons.css" },
    { id: "seasidepostcard", name: "Seaside", file: "seasidepostcard.css" },
    { id: "typewriter", name: "Typewriter", file: "typewriter.css" },
    { id: "xeroxui", name: "Xerox", file: "xeroxui.css" },
    { id: "xtreegold", name: "XTree", file: "xtreegold.css" },
  ];

  function label(theme) {
    if (theme.id === "default") return translate("settings-theme-default", theme.name);
    if (theme.id === "high-contrast") return translate("theme-high-contrast", theme.name);
    return theme.name;
  }

  function themeName(choice) {
    const id = state.resolve(choice).accent;
    const theme = themes.find((entry) => entry.id === id);
    return theme ? label(theme) : translate("label-custom", "Custom");
  }

  async function set(choice) {
    let ok;
    try {
      ok = await state.set(choice);
    } catch (error) {
      console.warn("Theme switch failed:", error);
      ok = false;
    }
    if (ok !== false) return ok;
    const name = themeName(choice);
    if (!window.GBToasts?.show) {
      console.warn("Theme not changed: " + name);
      return false;
    }
    window.GBToasts.show(
      translate("theme-load-failed-title", "Theme not changed"),
      translate("theme-load-failed-body", "The theme \"{theme}\" could not be loaded. The previous theme was kept.",
        { theme: name }),
      "error",
      { retry: () => set(choice) }
    );
    return false;
  }

  function updateDropdown() {
    const select = document.getElementById("themeDropdown");
    if (select) select.value = state.current();
  }

  function init() {
    if (!state) return;
    loadSavedTheme();
    const container = document.getElementById("themeSelectorContainer");
    if (!container || container.querySelector("#themeDropdown")) return;
    const select = document.createElement("select");
    select.id = "themeDropdown";
    select.className = "theme-dropdown";
    themes.forEach((theme) => select.appendChild(new Option(label(theme), theme.id)));
    select.appendChild(new Option(translate("label-custom", "Custom"), "custom", false, false));
    select.options[select.options.length - 1].disabled = true;
    select.onchange = () => {
      const accent = select.value;
      updateDropdown();
      set({ scheme: state.get().scheme, accent });
    };
    container.replaceChildren(select);
    updateDropdown();
  }

  function setThemeFromServer(data, fromCache = false) {
    if (!data) return;
    if (data.theme_base && !fromCache) {
      Promise.resolve(state.set(data.theme_base)).catch((error) => {
        console.warn("Theme from server failed:", error);
      });
    }
    if (data.logo_url) {
      const logoImg = document.querySelector(".logo-icon-img");
      const logoSvg = document.querySelector(".logo-icon-svg");
      if (logoImg && logoSvg) {
        logoImg.src = data.logo_url;
        logoImg.alt = data.title || "Logo";
        logoImg.style.display = "block";
        logoSvg.style.display = "none";
      }
      document.querySelectorAll(".assistant-avatar").forEach((el) => {
        el.style.backgroundImage = `url("${data.logo_url}")`;
        el.style.backgroundSize = "contain";
        el.style.backgroundRepeat = "no-repeat";
        el.style.backgroundPosition = "center";
      });
    }
    if (data.color1) document.documentElement.style.setProperty("--color1", data.color1);
    if (data.color2) document.documentElement.style.setProperty("--color2", data.color2);
    if (data.title) document.title = data.title;
    if (data.logo_text) {
      document.querySelectorAll(".logo span, .logo-text").forEach((el) => {
        el.textContent = data.logo_text;
      });
    }
  }

  function loadSavedTheme() {
    const botId = state.botId();
    let saved = null;
    try {
      saved = localStorage.getItem(`gb-theme-data-${botId}`);
    } catch (e) { return; }
    if (!saved) return;
    try {
      setThemeFromServer(JSON.parse(saved), true);
      gbLog.debug(`✓ Theme customizations loaded from localStorage for ${botId}`);
    } catch (e) {
      console.warn("Failed to load saved theme:", e);
    }
  }

  window.addEventListener("gb:themechange", updateDropdown);

  const api = {
    init, loadTheme: set, setThemeFromServer, loadSavedTheme,
    applyCustomizations() {},
    subscribe: (callback) => window.addEventListener("gb:themechange", (event) => callback(event.detail)),
    getAvailableThemes: () => themes,
    label,
    set,
    get: state.get,
    current: state.current,
    currentScheme: state.currentScheme,
    resolve: state.resolve,
    currentThemeId: state.current
  };

  window.ThemeManager = api;
  return api;
})();
