"use strict";

const fs = require("fs");
const path = require("path");

const ROOT = path.join(__dirname, "..", "..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

let passed = 0;
let failed = 0;
function check(condition, label) {
  if (condition) passed++;
  else {
    failed++;
    console.error("FAIL " + label);
  }
}

const product = read("botserver/.product.desktop-local");
const defaultProduct = read("botserver/.product");
const chatPartial = read("botui/ui/suite/partials/chat.html");
const settingsHtml = read("botui/ui/suite/settings/index.html");
const readAll = (rels) => rels.map(read).join("\n");
const settingsJs = readAll(
  ["main/01_state.js", "main/02_edition.js", "main/03_oauth.js",
   "main/04_current_user.js", "main/05_ui_bindings.js", "main/06_users_groups.js",
   "main/07_appearance.js", "main/08_preview.js", "main/99_init.js"]
    .map((file) => "botui/ui/suite/settings/" + file),
);
const catalogTypes = read("botserver/src/apps/integration_catalog/types.rs");
const llmProviders = read("botserver/src/apps/integration_catalog/providers/llm.rs");
const cargoToml = read("botserver/Cargo.toml");
const pipelineExec = readAll(
  ["mod.rs", "context.rs", "finish.rs"]
    .map((file) => "botserver/src/core/bot/pipeline/exec/" + file),
);
const desktop = read("botui/ui/suite/desktop.html");
const taskbarCss = read("botui/ui/suite/css/desktop/taskbar.css");
const baseJs = read("botui/ui/suite/js/base/01_product_config.js");
const composerCss = read("botui/ui/suite/chat/chat-composer.css");
const windowManager = readAll(
  ["01_registry.js", "02_class_core.js", "03_window_chrome.js", "04_window_state.js",
   "05_start_menu.js", "06_deeplinks.js", "07_status_a_core.js", "07_status_b_render.js",
   "07_status_c_events.js", "99_init.js"]
    .map((file) => "botui/ui/suite/js/window-manager/" + file),
);
const sidebarSections = read("botui/ui/suite/js/sidebar-sections.js");

const productApps = ((product.match(/^apps=(.*)$/m) || [])[1] || "")
  .split(",")
  .map((s) => s.trim())
  .filter(Boolean);
const expectedAlways = [
  "chat", "drive", "browser", "clock", "jukebox", "player", "calculator",
  "notes", "notepad", "photos", "timer", "weather", "integrations", "docs",
  "sheet", "slides", "paper", "xrm", "billing", "products", "tasks", "calendar",
  "mail", "translation",
];
check(expectedAlways.every((app) => productApps.indexOf(app) !== -1) &&
  productApps.every((app) => expectedAlways.indexOf(app) !== -1),
  "desktop profile always list matches the #1811 split");
check(/^hidden_apps=research,sources\s*$/m.test(product),
  "desktop profile hides Research and the sources surface");
const productPreview = ((product.match(/^preview_apps=(.*)$/m) || [])[1] || "")
  .split(",")
  .map((s) => s.trim())
  .filter(Boolean);
check(["analytics", "canvas", "automations", "goals", "people", "vibe"]
  .every((app) => productPreview.indexOf(app) !== -1),
  "desktop profile moves non-essential apps to Preview mode");
check(productPreview.indexOf("sheet") === -1,
  "sheet stays always visible, not preview");
check(baseJs.indexOf("function isAppHidden") !== -1, "hidden_apps has a client helper");
check(/!isAppHidden\(a\)/.test(baseJs), "enabled apps are filtered through hidden_apps");
check(/isAppHidden\(appName\)/.test(baseJs), "nav items are filtered through hidden_apps");
check(/if \(!Array\.isArray\(window\.productConfig\.apps\)\)/.test(baseJs),
  "a declared product app set is authoritative (no forced editor/sheet)");
check(baseJs.indexOf("coreApps") === -1,
  "the client never injects apps the product file did not list");
check(/window\.isAppHidden\(id\)/.test(windowManager),
  "the window manager refuses to open a hidden app");
check(/This application is not part of this edition/.test(windowManager),
  "hidden app shows a clear not-available message");

check(!/label:\s*"Vibe",\s*\n\s*run:/.test(sidebarSections),
  "no unconditional Vibe quick action remains");
check(/label:\s*tr\("chat-new-conversation"/.test(sidebarSections),
  "the sidebar keeps its chat quick action");

check(/data-i18n-placeholder="taskbar-search"/.test(desktop),
  "search placeholder is locale-driven through taskbar-search");
check(!/Search apps, people, products/.test(desktop), "old placeholder is gone");
check(/search_enabled === false/.test(read("botui/ui/suite/desktop-inline/06_taskbar_search.js")) &&
  /taskbarSearchWrap/.test(desktop), "search field is removed when search is disabled");

const traySection = desktop.slice(desktop.indexOf('class="taskbar-tray"'), desktop.indexOf("</footer>"));
check(traySection.indexOf("trayControlCenter") === -1, "Control Center tray button is gone");
check(traySection.indexOf("trayMissionControl") === -1, "Mission Control tray button is gone");
check(traySection.indexOf("trayVirtualDesktops") === -1, "Virtual Desktops tray button is gone");
check(traySection.indexOf("trayNotifications") !== -1, "notifications button remains");
check(traySection.indexOf("trayLock") !== -1 || read("botui/ui/suite/desktop-inline/08c_os_lock.js").indexOf("trayLock") !== -1,
  "lock button remains (injected by 08c_os_lock.js)");

const taskbarRules = taskbarCss.replace(/\/\*[\s\S]*?\*\//g, "");
check(/taskbar-shell/.test(desktop), "taskbar has a real content wrapper");
check(!/min-width:\s*420px/.test(taskbarRules), "no 420px reserved dock width");
check(/\.toolbar-v15 \.taskbar-shell/.test(taskbarRules), "dock wrapper has its own rule");

check(!/toggleControlCenter|toggleMissionControl|toggleVirtualDesktops/.test(desktop),
  "no handlers reference the removed tray buttons");

const defaultPreview = (defaultProduct.match(/^preview_apps=(.*)$/m) || [])[1] || "";
check(defaultPreview.split(",").map((s) => s.trim()).indexOf("research") === -1,
  "default product does not advertise Research, even in Preview mode");

check(chatPartial.indexOf("publicSignupCta") === -1, "chat no longer renders a signup CTA");
check(!/free account/i.test(chatPartial), "chat has no create-a-free-account copy");

check(chatPartial.indexOf("chat-composer.css") !== -1, "chat loads the composer stylesheet");
check(/border-radius:\s*(999px|var\(--id-radius-pill\))/.test(composerCss), "composer is a rounded capsule");
check(/scroll-snap-type:\s*x proximity/.test(read("botui/ui/suite/chat/chat-composer-toggle.css")),
  "suggestion chips scroll horizontally");
check(/@media \(max-width: 640px\)/.test(composerCss), "composer has a narrow-screen layout");

check(settingsHtml.indexOf("llm-providers-list") === -1, "settings no longer duplicates the LLM provider list");
check(/Category::Llm/.test(llmProviders), "LLM seeds use the dedicated LLM category");
check(/Llm => "LLM Providers"/.test(catalogTypes), "the catalog exposes an LLM Providers category");
check(/categoryOrder = \[[\s\S]*?"llm"/.test(read("botui/ui/suite/integrations/modules/01_state.js")),
  "integrations renders the LLM category first");

check(/function applyEditionVisibility/.test(settingsJs), "settings has an edition visibility filter");
check(/\["billing", "vibe"\]\.forEach\(hideSettingsSection\)/.test(settingsJs),
  "billing and vibe are hidden in the slim edition");
check(!/\["billing", "vibe", "integrations"\]\.forEach/.test(settingsJs),
  "integrations stays visible for MCP management (#1675)");
check(/data-admin-only/.test(settingsJs), "administration entries are hidden in the slim edition");

const settingsPartials = fs.readdirSync(path.join(ROOT, "botui/ui/suite/settings/partials"))
  .map((file) => read("botui/ui/suite/settings/partials/" + file)).join("\n");
const settingsAll = settingsHtml + "\n" + settingsPartials;
const navIds = [...settingsAll.matchAll(/<a href="#([a-z-]+)"[^>]*class="nav-item/g)].map((m) => m[1]);
const missingSections = navIds.filter((id) => ["integrations", "about"].indexOf(id) === -1 && settingsAll.indexOf('id="' + id + "-section\"") === -1);
check(navIds.length > 5, "settings has a navigation rail");
check(missingSections.length === 0, "every settings nav item targets a rendered section" + (missingSections.length ? ": " + missingSections.join(", ") : ""));
check(/window\.selectLanguage = function/.test(settingsJs), "language switch is wired");
check(/window\.setTheme = function/.test(settingsJs), "theme switch is wired");
check(/function bindToggles/.test(settingsJs) && /function loadSavedSettings/.test(settingsJs),
  "preference toggles load and persist");

check(/web-search = \[[^\]]*dep:botresearch/.test(cargoToml), "web-search feature compiles botresearch");
check(/desktop-local = \[[\s\S]*?"all-apps"/.test(cargoToml), "desktop-local compiles every app");
check(/any\(feature = "research", feature = "web-search"\)/.test(pipelineExec), "pipeline honours web-search without the Research app");

check(/pane\.setAttribute\("role", "region"\)/.test(read("botui/ui/suite/js/widget-registry.js")),
  "widget pane has a region role for its aria-label");
const tabsJs = read("botui/ui/suite/chat/modules/20_tabs.js");
const tabCss = read("botui/ui/suite/chat/chat-workspace-tabs.css") +
  read("botui/ui/suite/chat/chat-workspace-tabs-partials/01_gb-tab-strip.css");
check(tabsJs.indexOf('role="tablist"') !== -1, "tabs render inside a tablist");
check(!/strip\.setAttribute\("role", "tablist"\)/.test(tabsJs),
  "the strip itself is not the tablist (buttons would be illegal children)");
check(/\.gb-tab-close\s*\{[^}]*min-width:\s*24px[^}]*min-height:\s*24px/s.test(tabCss),
  "tab close target is at least 24x24 px");

const assistantShellSwitch = read("botui/ui/suite/assistant/modules/09d_settings_shell.js");
const settingsPreview = read("botui/ui/suite/settings/main/08_preview.js");
check(/preview=all/.test(assistantShellSwitch),
  "assistant Preview opens the windowed suite with all apps");
check(/gb-preview-mode",\s*"1"/.test(assistantShellSwitch),
  "assistant Preview turns Preview mode on before switching shells");
check(/WM\.previewAll = readPreviewAllFlag\(\)/.test(windowManager),
  "window manager reads the preview=all flag");
check(/if \(!previewAll && a\.hidden === true\) return/.test(windowManager),
  "preview=all bypasses the product hidden_apps list");
check(/gb-shell-override",\s*"assistant"/.test(settingsPreview),
  "suite Settings can still switch back to the assistant shell");
check(/gb-shell-override",\s*"desktop"/.test(assistantShellSwitch),
  "assistant Settings can still switch back to the windowed suite");

console.log(`desktop_surfaces: ${passed} passed, ${failed} failed`);
process.exit(failed === 0 ? 0 : 1);
