    document.addEventListener('DOMContentLoaded', function () {
        const hash = window.location.hash.substring(1);
        if (hash) {
            const navItem = document.querySelector(`a[href="#${hash}"]`);
            if (navItem) {
                showSection(hash, navItem);
            }
        }
    });

    (function () {
        var params = new URLSearchParams(window.location.search);
        var appParams = window.__gbAppParams__ || {};
        // The generic admin shortcut belongs to Users, even when model
        // settings appear earlier in the navigation. Reuse open windows.
        async function openAdminView() {
            await window.GBNavRegistry?.identity;
            if (!currentUserIsAdmin()) return;
            applySettingsRbac();
            var target = document.querySelector('.settings-nav .nav-item[href="#users"]');
            if (target && target.style.display !== "none") target.click();
        }
        if (params.get('view') === 'admin' || appParams.view === 'admin') {
            if (document.readyState === 'loading') {
                document.addEventListener('DOMContentLoaded', openAdminView, {once: true});
            } else {
                setTimeout(openAdminView, 0);
            }
        }
        window.gbAdminNav?.abort();
        window.gbAdminNav = new AbortController();
        document.addEventListener('gb:deep-link', function (event) {
            if (event.detail?.appId === 'settings' && event.detail.params?.view === 'admin') openAdminView();
        }, {signal: window.gbAdminNav.signal});
    })();

    function currentUserIsAdmin() {
        if (typeof window !== "undefined" && window.GBNavRegistry) return window.GBNavRegistry.isAdmin();
        try {
            var user = JSON.parse(localStorage.getItem("gb-user") || "{}");
            return Array.isArray(user.roles) && user.roles.some(function (role) {
                return typeof role === "string" &&
                    /^(?:role[_-])?(?:super|(?:super[_-]?)?admin(?:istrator)?)$/i.test(role.trim());
            });
        } catch (error) { return false; }
    }

    function applySettingsRbac() {
        var admin = currentUserIsAdmin();
        document.querySelectorAll('[data-admin-only="true"]').forEach(function (el) {
            el.style.display = admin ? '' : 'none';
        });
        if (!admin) {
            var active = document.querySelector('.settings-section.active');
            if (active && active.dataset.adminOnly === 'true') {
                var first = document.querySelector('.nav-item[href="#profile"]');
                if (first) first.click();
            }
        }
    }

    if (window.GBNavRegistry?.identity) {
        window.GBNavRegistry.identity.then(applySettingsRbac);
    } else {
        applySettingsRbac();
    }

    window.addEventListener('storage', function (e) {
        if (e.key === 'gb-wallpaper' && e.newValue) {
            applyWallpaper(e.newValue);
        }
    });

    var versionsLoaded = false;
    window.loadVersions = function () {
      if (versionsLoaded) return;
      var container = document.getElementById("versionsTableContainer");
      if (!container) return;
      versionsLoaded = true;
      container.setAttribute("role", "status");
      container.setAttribute("aria-live", "polite");
      container.setAttribute("aria-atomic", "true");
      container.setAttribute("aria-busy", "true");
      fetch("/api/system/versions")
        .then(function (r) {
          if (!r.ok) throw new Error("HTTP " + r.status);
          return r.json();
        })
        .then(function (versions) {
          var comps = [
            { id: "botserver", name: "BotServer" },
            { id: "botui", name: "BotUI" },
            { id: "rust", name: "Rust" },
            { id: "postgresql", name: "PostgreSQL" },
            { id: "valkey", name: "Valkey / Redis" },
            { id: "otterio", name: "OtterIO" },
            { id: "qdrant", name: "Qdrant" },
            { id: "vault", name: "Vault" },
            { id: "zitadel", name: "Zitadel" }
          ];
          var html =
            '<table style="width:100%;border-collapse:collapse">' +
            '<thead><tr style="text-align:left;font-size: var(--id-text-xs);font-weight:600;text-transform:uppercase;letter-spacing:0.5px;color:var(--text-secondary,var(--id-muted));border-bottom:1px solid var(--border,var(--id-ink))">' +
            '<th style="padding:14px 16px">Component</th>' +
            '<th style="padding:14px 16px">Version</th></tr></thead><tbody>';
          comps.forEach(function (c) {
            var ver = versions[c.id] || "N/A";
            html +=
              '<tr style="border-bottom:1px solid var(--border,#2a2a2a)">' +
              '<td style="padding:14px 16px;font-size: var(--id-text-sm);color:var(--text,var(--id-gray-200))">' +
              escapeHtml(c.name) + "</td>" +
              '<td style="padding:14px 16px;font-size: var(--id-text-sm);font-family:\'Fira Code\',monospace;color:var(--text-secondary,var(--id-gray-400))">' +
              escapeHtml(ver) + "</td></tr>";
          });
          html += "</tbody></table>";
          container.innerHTML = html;
          container.setAttribute("aria-busy", "false");
        })
        .catch(function () {
          versionsLoaded = false;
          container.setAttribute("aria-busy", "false");
          container.setAttribute("role", "alert");
          container.setAttribute("aria-live", "assertive");
          container.setAttribute("aria-atomic", "true");
          container.innerHTML =
            '<div style="padding:24px;text-align:center;color:var(--text-secondary,var(--id-muted))">' +
            "<p>Could not load version information.</p>" +
            '<button class="btn-secondary btn-sm" onclick="window.loadVersions()">Retry</button></div>';
        });
    };

    var origShowSection = window.showSection;
    window.showSection = function (sectionId, navElement) {
      if (typeof origShowSection === "function") {
        origShowSection(sectionId, navElement);
      }
      if (sectionId === "versions") {
        setTimeout(window.loadVersions, 100);
      }
    };

    (function initSettingsThemeGrid() {
        const grid = document.getElementById("settings-theme-grid");
        const scheme = document.getElementById("settings-theme-scheme");
        const reset = document.getElementById("settings-theme-reset");
        const custom = document.getElementById("settings-theme-custom");
        const state = window.GBThemeState;
        const manager = window.ThemeManager;
        if (!grid || !state || !manager) return;

        function reflect() {
            const active = state.state();
            scheme.value = active.scheme;
            custom.hidden = active.accent !== "custom";
            Array.from(grid.children).forEach((button) => {
                const selected = button.dataset.theme === active.accent;
                button.classList.toggle("active", selected);
                button.setAttribute("aria-pressed", String(selected));
            });
        }

        function preview(choice) {
            window.GBSettingsPreview.previewTheme(choice).then(reflect);
        }

        grid.replaceChildren();
        manager.getAvailableThemes().forEach((theme) => {
            const button = document.createElement("button");
            button.type = "button";
            button.className = "theme-option";
            button.dataset.theme = theme.id;
            button.textContent = manager.label(theme);
            button.addEventListener("click", () => preview({ scheme: state.get().scheme, accent: theme.id }));
            grid.appendChild(button);
        });
        scheme.onchange = () => preview({ ...state.get(), scheme: scheme.value });
        reset.onclick = () => preview(state.defaults());
        window.addEventListener("gb:themechange", reflect);
        window.addEventListener("htmx:beforeCleanupElement", function cleanup(event) {
            if (event.detail.elt !== grid) return;
            window.removeEventListener("gb:themechange", reflect);
            window.removeEventListener("htmx:beforeCleanupElement", cleanup);
        });
        reflect();
    })();

    (function loadTranslations() {
        var script = document.createElement('script');
        script.src = '/suite/js/translations.js';
        script.onload = function () {
            if (window.gbTranslations) {
                window.gbTranslations.translatePage();
            }
        };
        document.head.appendChild(script);
    })();
