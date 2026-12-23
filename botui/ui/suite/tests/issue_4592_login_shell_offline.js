#!/usr/bin/env node
"use strict";

/*
 * #4592 — Login/signup shell uses the shared design tokens and a light/dark/
 * system theme boot without inline style blocks, bespoke palette aliases or
 * emoji toggles. Run: node botui/ui/suite/tests/issue_4592_login_shell_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const index = read("botui/ui/login/index.html");
const signup = read("botui/ui/login/signup.html");
const authCss = read("botui/ui/cloud/css/auth-shell.css");
const themeJs = read("botui/ui/login/js/login-theme.js");

for (const [name, html] of [["index.html", index], ["signup.html", signup]]) {
  assert.ok(!/<style[\s>]/i.test(html), `${name} has no inline style block`);
  assert.ok(html.includes('/cloud/css/auth-shell.css?v=1'), `${name} links shared auth CSS`);
  assert.ok(html.includes('/js/login-theme.js'), `${name} loads shared theme boot`);
  assert.ok(html.includes('class="theme-icon theme-icon-sun"'), `${name} has inline SVG sun icon`);
  assert.ok(html.includes('class="theme-icon theme-icon-moon"'), `${name} has inline SVG moon icon`);
  assert.ok(!/[\u2600\u263D\u263E\uD83C\uDF19]/u.test(html), `${name} has no emoji theme toggle`);
  assert.ok(html.includes('data-i18n="login-or-divider"'), `${name} has provider divider label`);
  assert.ok(html.includes('auth-provider-slot'), `${name} has provider-button slot scaffolding`);
  assert.ok(html.includes('method="post"'), `${name} keeps POST auth form`);
  assert.ok(html.includes('onsubmit="return on'), `${name} keeps cancelled submit handler`);
  assert.ok(html.includes('Never keep credentials'), `${name} keeps credential URL scrub`);
}

assert.ok(!/^:root\{/m.test(authCss), "auth CSS has no bespoke :root palette alias layer");
assert.ok(!/\[data-theme="dark"\]/.test(authCss), "auth CSS does not key dark styling by theme id");
for (const token of ["--id-paper", "--id-ink", "--id-surface-solid", "--id-line", "--id-accent", "--id-radius-card", "--id-shadow-card"]) {
  assert.ok(authCss.includes(token), `auth CSS uses ${token}`);
}
assert.ok(/body\{[^}]*background:var\(--id-paper\)/.test(authCss));
assert.ok(/\.card\{[^}]*background:var\(--id-surface-solid\)/.test(authCss));
assert.ok(authCss.includes("prefers-reduced-motion"));

assert.match(themeJs, /var KEY = 'gb-theme'/);
assert.match(themeJs, /data-color-scheme/);
assert.match(themeJs, /data-theme-preference/);
assert.match(themeJs, /localStorage\.setItem\(KEY, preference\)/);
assert.match(themeJs, /prefers-color-scheme: dark/);
assert.match(themeJs, /window\.toggleTheme = function/);
assert.ok(!/gb-login-theme.*setItem/.test(themeJs), "new theme writes gb-theme, not the bespoke login key");
assert.match(themeJs, /gb-theme-pref/);
assert.match(themeJs, /Domain=\.generalbots\.org/);
assert.match(themeJs, /writeSyncCookie\(preference\)/);

const suiteThemeJs = read("botui/ui/suite/identity/theme.js");
assert.match(suiteThemeJs, /SYNC_COOKIE = "gb-theme-pref"/);
assert.match(suiteThemeJs, /readSyncPreference/);
assert.match(suiteThemeJs, /writeSyncPreference\(choice\.scheme\)/);
assert.match(suiteThemeJs, /Domain=\.generalbots\.org/);

for (const locale of ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"]) {
  const catalog = read(`botlib/locales/${locale}/login.ftl`);
  assert.match(catalog, /^login-or-divider = .+/m, `${locale} has login-or-divider`);
}

console.log("issue 4592 login/signup design-system shell: PASS");
