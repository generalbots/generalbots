"use strict";

(function () {
    var A = window.GBAssistant;
    function tr(pt, en) { return A.settingsText(pt, en); }

    /* Language names stay in their own script, exactly like the suite's
       Language page and the API's `details[].native_name`: a reader who cannot
       read English must still recognise "日本語". They are therefore labels,
       not translatable strings. */
    var LOCALE_FALLBACK = [
        ["en", "English"],
        ["pt-BR", "Português (Brasil)"],
        ["es", "Español"],
        ["fr", "Français"],
        ["de", "Deutsch"],
        ["it", "Italiano"],
        ["ru", "Русский"],
        ["ja", "日本語"],
        ["ko", "한국어"],
        ["zh-CN", "简体中文"]
    ];

    var localeList = LOCALE_FALLBACK;
    var localeRequest = null;

    function localeCode(value) {
        return typeof value === "string" ? value.trim() : "";
    }

    /* GET /api/i18n/locales answers
         { locales: [code…], details: [{ code, native_name, dir… }], default }
       `locales` carries the shipped order, `details` the name in its own
       script — the same two fields the suite reads (suite/js/i18n.js:305). */
    function localesFromPayload(data) {
        if (!data || !Array.isArray(data.locales)) { return []; }
        var names = {};
        (Array.isArray(data.details) ? data.details : []).forEach(function (detail) {
            var code = localeCode(detail && detail.code);
            if (code && typeof detail.native_name === "string" && detail.native_name) {
                names[code] = detail.native_name;
            }
        });
        var list = [];
        var seen = {};
        data.locales.forEach(function (raw) {
            var code = localeCode(raw);
            if (!code || seen[code]) { return; }
            seen[code] = true;
            list.push([code, names[code] || code]);
        });
        return list;
    }

    /* One request per page load; a failure keeps the static ten-name list. */
    function loadLocales() {
        if (localeRequest) { return localeRequest; }
        var request = typeof A.apiFetch === "function"
            ? A.apiFetch("/api/i18n/locales")
            : fetch(A.origin + "/api/i18n/locales");
        localeRequest = Promise.resolve(request).then(function (response) {
            return response && response.ok ? response.json() : null;
        }).then(function (data) {
            var list = localesFromPayload(data);
            if (list.length > 0) { localeList = list; }
            return localeList;
        }).catch(function () {
            return localeList;
        });
        return localeRequest;
    }
    A.loadLocales = loadLocales;

    /* "pt" selects "pt-BR", "zh" selects "zh-CN"; an exact code always wins. */
    function isSelected(code) {
        var selected = String(A.locale || "");
        if (selected === code) { return true; }
        return selected.split("-")[0] === code.split("-")[0];
    }

    function chooseLocale(code) {
        if (!code) { return; }
        A.locale = code;
        try { localStorage.setItem("gb-locale", code); } catch (e) {   }
        try { localStorage.removeItem("gb-language"); } catch (e) {   }
        document.documentElement.lang = code;
        var statusLang = document.getElementById("gbStatusLang");
        if (statusLang) { statusLang.textContent = code.toUpperCase(); }
        if (typeof A.translatePage === "function") { A.translatePage(); }
        if (typeof A.renderStatus === "function") { A.renderStatus(); }
        if (typeof A.renderGreeting === "function") { A.renderGreeting(); }
        if (typeof A.renderUser === "function") { A.renderUser(); }
        if (typeof A.announce === "function") {
            A.announce(A.t("settings-language-changed", "Language changed"));
        }
        A.renderSettings();
        /* A locale with no bundled catalog reads the suite catalogue; when it
           lands, the page is painted again in the new language. */
        if (typeof A.loadCatalog === "function") {
            A.loadCatalog(code).then(function () {
                if (typeof A.translatePage === "function") { A.translatePage(); }
                A.renderSettings();
                if (typeof A.announce === "function") {
                    A.announce(A.t("settings-language-changed", "Language changed"));
                }
            });
        }
    }

    A.renderLanguage = function (panel) {
        var esc = A.settingsEsc;
        paint();
        if (localeList === LOCALE_FALLBACK) {
            loadLocales().then(function () {
                if (localeList === LOCALE_FALLBACK || !panel.isConnected) { return; }
                if (panel.dataset.section !== "language") { return; }
                paint();
            });
        }

        /* Every visible string is a catalogue key (data-i18n) so the page reads
           in all ten locales the API lists; the text inside the markup is the
           English fallback the suite also carries. */
        function paint() {
            panel.innerHTML = '<header class="gb-set-heading">' +
                    '<span class="gb-set-kicker" data-i18n="settings-language">Language</span>' +
                    '<h1 data-i18n="settings-display-language">Display Language</h1>' +
                    '<p data-i18n="settings-language-desc">Choose your preferred language</p>' +
                '</header>' +
                '<div class="gb-sp-langs" role="group" data-i18n-aria-label="settings-display-language" aria-label="Display Language">' +
                localeList.map(function (entry) {
                    var on = isSelected(entry[0]);
                    return '<button type="button" class="gb-sp-lang" data-lang="' + esc(entry[0]) +
                        '" aria-pressed="' + on + '"><code>' + esc(entry[0].toUpperCase()) + '</code><span>' +
                        esc(entry[1]) + '</span>' + (on ? A.settingsIcon("M20 6 9 17l-5-5", 16, 2.2) : "") + '</button>';
                }).join("") + '</div>' +
                '<p class="gb-set-hint" data-i18n="settings-language-affects">Affects all text in the application</p>';
            panel.querySelectorAll("[data-lang]").forEach(function (button) {
                button.onclick = function () { chooseLocale(button.dataset.lang); };
            });
            if (typeof A.translatePage === "function") { A.translatePage(); }
        }
    };

    A.renderShortcuts = function (panel) {
        var esc = A.settingsEsc;
        var mod = /mac/i.test(navigator.platform || "") ? "⌘" : "Ctrl";
        var rows = [
            [tr("Nova conversa", "New conversation"), [mod, "N"]],
            [tr("Pesquisar conversas", "Search conversations"), [mod, "K"]],
            [tr("Enviar mensagem", "Send message"), ["Enter"]],
            [tr("Quebrar linha", "New line"), ["Shift", "Enter"]],
            [tr("Aumentar o texto", "Larger text"), [mod, "="]],
            [tr("Diminuir o texto", "Smaller text"), [mod, "−"]],
            [tr("Tamanho padrão do texto", "Default text size"), [mod, "0"]]
        ];
        panel.innerHTML = A.settingsHeading(tr("Atalhos de teclado", "Keyboard shortcuts"),
            tr("Mais rápido pelo teclado.", "Faster from the keyboard.")) +
            '<div class="gb-sp-card gb-sp-clip"><ul class="gb-sp-keys">' + rows.map(function (row) {
                return '<li><span>' + esc(row[0]) + '</span><span>' + row[1].map(function (key) {
                    return '<kbd>' + esc(key) + '</kbd>';
                }).join("") + '</span></li>';
            }).join("") + '</ul></div>';
    };
})();
