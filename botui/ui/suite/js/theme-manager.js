const ThemeManager = (() => {
  const STORAGE_KEY = "gb-theme";
  const LIGHT_ID = "light";
  const DARK_ID = "carbon";
  const SYSTEM = "system";
  const DEFAULT_ID = "default";
  const VALID_PREF = { light: 1, dark: 1, system: 1 };
  let currentThemeId = "default";
  let currentPreference = "default";
  let currentSchemeId = "light";
  let pendingPreference = null;
  let subscribers = [];
  let mediaQuery = null;
  const state = window.GBThemeState || null;

  const botThemeMap = { default: "default", cristo: "typewriter", salesianos: "light" };

  function getCurrentBotId() {
    const path = window.location.pathname;
    const match = path.match(/(?:\/bot\/)?([a-z0-9-]+)/i);
    return match && match[1] ? match[1].toLowerCase() : "default";
  }

  const themes = [
    { id: "default", name: "Default", file: "default.css", category: "recommended" },
    { id: "mindfulness", name: "Mindfulness", file: "mindfulness.css", category: "recommended" },
    { id: "aurora", name: "Aurora", file: "aurora.css", category: "fluent" },
    { id: "mica", name: "Mica", file: "mica.css", category: "fluent" },
    { id: "sonoma", name: "Sonoma", file: "sonoma.css", category: "fluent" },
    { id: "nord", name: "Nord", file: "nord.css", category: "fluent" },
    { id: "carbon", name: "Carbon", file: "carbon.css", category: "fluent" },
    { id: "high-contrast", name: gbT("theme-high-contrast", "High contrast"), file: "high-contrast.css", category: "accessibility" },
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

  const scheme = window.GBThemeScheme || {
    sync: () => {}, setScheme: () => {}, watch: () => {}, clearInline: () => {}, bridge: () => {},
  };
  const syncColorScheme = scheme.sync;

  function known(id) { return themes.some((t) => t.id === id); }

  function resolvePreference(value) {
    if (state && typeof state.preference === "function") return state.preference(value);
    if (VALID_PREF[value] || known(value)) return value;
    return DEFAULT_ID;
  }

  function resolveScheme(pref) {
    if (state && typeof state.scheme === "function") return state.scheme(pref, osDark());
    if (pref === SYSTEM) return osDark() ? "dark" : "light";
    if (pref === "dark") return "dark";
    return "light";
  }

  function applyThemeId(id) {
    scheme.clearInline();
    document.documentElement.setAttribute("data-theme", id);
    if (document.body) document.body.removeAttribute("data-theme");
    currentSchemeId = resolveScheme(currentPreference);
    if (typeof scheme.setScheme === "function") scheme.setScheme(currentSchemeId);
    syncColorScheme();
  }

  /* Read one key, migrate the legacy per-bot shapes, then return the
     preference in the shared "system" or named-theme-id vocabulary. */
  function storedPreference() {
    let value = null;
    try {
      value = localStorage.getItem(STORAGE_KEY);
      if (!value) {
        const botId = getCurrentBotId();
        value = localStorage.getItem(`gb-theme-${botId}`) || localStorage.getItem(`gb-theme-data-${botId}`);
        if (value && value.charAt(0) === "{") {
          try {
            const data = JSON.parse(value);
            value = data.theme_base || null;
          } catch (e) { value = null; }
        }
        if (value) localStorage.setItem(STORAGE_KEY, value);
      }
    } catch (e) {   }
    if (VALID_PREF[value] || known(value)) return value;
    return DEFAULT_ID;
  }

  function osDark() {
    if (!mediaQuery) {
      if (!window.matchMedia) return false;
      mediaQuery = window.matchMedia("(prefers-color-scheme: dark)");
    }
    return mediaQuery.matches;
  }

  function resolve(pref) {
    if (known(pref)) return pref;
    if (!VALID_PREF[pref]) return SYSTEM;
    if (pref === SYSTEM) return osDark() ? DARK_ID : LIGHT_ID;
    if (pref === "dark") return DARK_ID;
    return LIGHT_ID;
  }

  function setPreference(pref) {
    const value = resolvePreference(pref);
    try { localStorage.setItem(STORAGE_KEY, value); } catch (e) {   }
    pendingPreference = value;
    loadTheme(resolve(value));
  }

  let loadSeq = 0;
  let pendingThemeLink = null;

  function discardLink(link) {
    if (!link) return;
    link.onload = null;
    link.onerror = null;
    if (link.parentNode) link.parentNode.removeChild(link);
  }

  function themeLoadFailed(theme) {
    const translate = typeof gbT === "function" ? gbT : null;
    const title = translate ? translate("theme-load-failed-title", "Theme not changed") : "Theme not changed";
    const message = translate
      ? translate("theme-load-failed-body",
        "The theme \"{theme}\" could not be loaded. The previous theme was kept.",
        { theme: theme.name })
      : "The theme \"" + theme.name + "\" could not be loaded. The previous theme was kept.";
    console.error("✗ Theme failed:", theme.name);
    if (window.GBToasts && typeof window.GBToasts.show === "function") {
      window.GBToasts.show(title, message, "error");
    }
  }

  function loadTheme(id) {
    const preference = pendingPreference === null ? id : pendingPreference;
    pendingPreference = null;
    const previousPreference = currentPreference;
    const theme = themes.find((t) => t.id === id);
    if (!theme) {
      console.warn("Theme not found:", id);
      return;
    }
    const old = document.getElementById("theme-css");
    if (theme.file && old && old.getAttribute("data-gb-theme-id") === theme.id) {
      loadSeq += 1;
      discardLink(pendingThemeLink);
      pendingThemeLink = null;
      currentPreference = preference;
      applyThemeId(theme.id);
      currentThemeId = theme.id;
      updateDropdown();
      return;
    }
    if (!theme.file) {
      loadSeq += 1;
      discardLink(pendingThemeLink);
      pendingThemeLink = null;
      if (old) old.remove();
      currentPreference = preference;
      applyThemeId(theme.id);
      currentThemeId = theme.id;
      scheme.bridge(theme.id, theme.name, announce);
      updateDropdown();
      return;
    }
    const token = ++loadSeq;
    discardLink(pendingThemeLink);
    pendingThemeLink = null;
    const previousAttr = document.documentElement.getAttribute("data-theme");
    if (!old) currentPreference = preference;
    if (!old) applyThemeId(theme.id);
    const link = document.createElement("link");
    link.rel = "stylesheet";
    link.href = `/suite/public/themes/${theme.file}?v=3`;
    link.setAttribute("data-gb-theme-id", theme.id);
    link.media = "not all";
    pendingThemeLink = link;
    link.onload = () => {
      if (token !== loadSeq) {
        discardLink(link);
        return;
      }
      pendingThemeLink = null;
      link.media = "all";
      currentPreference = preference;
      applyThemeId(theme.id);
      if (old && old !== link) old.remove();
      link.id = "theme-css";
      currentThemeId = theme.id;
      gbLog.debug("✓ Theme loaded:", theme.name);
      scheme.bridge(theme.id, theme.name, announce);
      updateDropdown();
    };
    link.onerror = () => {
      if (token !== loadSeq) {
        discardLink(link);
        return;
      }
      pendingThemeLink = null;
      discardLink(link);
      if (!old && previousAttr && known(previousAttr) && previousAttr !== theme.id) {
        currentPreference = previousPreference;
        applyThemeId(previousAttr);
      }
      themeLoadFailed(theme);
      updateDropdown();
    };
    document.head.appendChild(link);
  }

  function announce(themeId, themeName) {
    const detail = themeId && typeof themeId === "object"
      ? { themeId: themeId.themeId, themeName: themeId.themeName }
      : { themeId: themeId, themeName: themeName };
    window.dispatchEvent(new CustomEvent("gb:themechange", { detail: detail }));
    window.dispatchEvent(new CustomEvent("gb-theme-changed", { detail: detail }));
    subscribers.forEach((cb) => cb(detail));
  }

  function updateDropdown() {
    const select = document.getElementById("themeDropdown");
    if (select) select.value = currentThemeId;
  }

  function createDropdown() {
    const select = document.createElement("select");
    select.id = "themeDropdown";
    select.className = "theme-dropdown";
    themes.forEach((t) => {
      const opt = document.createElement("option");
      opt.value = t.id;
      opt.textContent = t.name;
      select.appendChild(opt);
    });
    select.value = currentThemeId;
    select.onchange = (e) => setPreference(e.target.value);
    return select;
  }

  function init() {
    const botId = getCurrentBotId();
    loadSavedTheme();
    const pref = storedPreference();
    const saved = pref || botThemeMap[botId] || DEFAULT_ID;
    pendingPreference = saved;
    currentPreference = saved;
    currentThemeId = resolve(saved);
    loadTheme(currentThemeId);
    const container = document.getElementById("themeSelectorContainer");
    if (container) {
      container.innerHTML = "";
      container.appendChild(createDropdown());
    }
    gbLog.debug("✓ Theme Manager initialized");
  }

  function setThemeFromServer(data) {
    if (!data) return;
    if (data.theme_base) setPreference(data.theme_base);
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
    const botId = getCurrentBotId();
    let saved = null;
    try {
      saved = localStorage.getItem(`gb-theme-data-${botId}`);
    } catch (e) { return; }
    if (!saved) return;
    try {
      setThemeFromServer(JSON.parse(saved));
      gbLog.debug(`✓ Theme customizations loaded from localStorage for ${botId}`);
    } catch (e) {
      console.warn("Failed to load saved theme:", e);
    }
  }

  function applyCustomizations() {}
  function subscribe(cb) { subscribers.push(cb); }

  function watchSystem() {
    try {
      if (!mediaQuery) mediaQuery = window.matchMedia("(prefers-color-scheme: dark)");
      mediaQuery.addEventListener("change", () => {
        if (storedPreference() === SYSTEM) {
          pendingPreference = SYSTEM;
          loadTheme(resolve(SYSTEM));
        }
      });
    } catch (e) {   }
  }

  scheme.watch();
  watchSystem();

  const api = {
    init, loadTheme, setThemeFromServer, loadSavedTheme,
    applyCustomizations, subscribe,
    getAvailableThemes: () => themes,
    set: setPreference,
    get: storedPreference,
    current: () => currentThemeId,
    currentScheme: () => currentSchemeId,
    resolve,
    currentThemeId: () => currentThemeId,
  };

  window.ThemeManager = api;
  window.GBTheme = api;
  return api;
})();
