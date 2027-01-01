"use strict";

(function() {
    if (window.__GB_DRIVE_MODULES_FAILED__) {
        window.showDriveModuleRetry();
        return;
    }
    if (window.__GB_DRIVE_MODULES_LOADING__ || window.__GB_DRIVE_MODULES_LOADED__) return;
    window.__GB_DRIVE_MODULES_LOADING__ = true;
    var modules = [
        '/suite/js/project-mpp-capability.js',
        '/suite/drive/modules/01_state.js',
        '/suite/drive/modules/02_api.js',
        '/suite/drive/modules/03_utils.js',
        '/suite/drive/modules/08_format_registry_data.js',
        '/suite/drive/modules/08_format_registry.js',
        '/suite/drive/modules/08_format_registry_archive.js',
        '/suite/drive/modules/08_format_registry_lzma.js',
        '/suite/drive/modules/08_format_registry_7z_streams.js',
        '/suite/drive/modules/08_format_registry_7z.js',
        '/suite/drive/modules/08_format_registry_gzip.js',
        '/suite/drive/modules/08_format_registry_rar.js',
        '/suite/drive/modules/08_format_registry_archive_more.js',
        '/suite/drive/modules/08_format_registry_sniff.js',
        '/suite/drive/modules/08_format_registry_extract.js',
        '/suite/drive/modules/08_format_registry_facts.js',
        '/suite/drive/modules/08_format_registry_metadata.js',
        '/suite/drive/modules/08_drive_metadata_api.js',
        '/suite/drive/modules/04_bots.js',
        '/suite/drive/modules/04_discover.js',
        '/suite/drive/modules/05a_listing_guard.js',
        '/suite/drive/modules/05_files.js?v=2',
        '/suite/drive/modules/05_files_lists.js',
        '/suite/drive/modules/05_files_tabs.js',
        '/suite/drive/modules/05b_photo_compress.js',
        '/suite/drive/modules/05c_upload_queue.js',
        '/suite/drive/modules/05d_upload_files.js',
        '/suite/drive/modules/05_upload.js',
        '/suite/drive/modules/06_render.js',
        '/suite/drive/modules/06_file_badge.js',
        '/suite/drive/modules/05_files_conversation.js',
        '/suite/drive/modules/07_events.js',
        '/suite/drive/modules/07b_events_menus.js',
        '/suite/drive/modules/08_modals.js',
        '/suite/drive/modules/08_modals_editor.js',
        '/suite/js/artifact-classification.js',
        '/suite/drive/modules/11_external.js',
        '/suite/drive/modules/12_removable.js',
        '/suite/drive/modules/97_file_actions.js',
        '/suite/drive/modules/97_mail_followup.js',
        '/suite/drive/modules/98_actions.js',
        '/suite/drive/modules/98_actions_clipboard.js',
        '/suite/drive/modules/98_actions_versions.js',
        '/suite/drive/modules/98_actions_extra.js',
        '/suite/drive/modules/98_actions_chat.js',
        '/suite/drive/modules/08_drive_archive_api.js',
        '/suite/drive/modules/08_drive_archive_ui.js',
        '/suite/drive/modules/08_preview_archive_dialog.js',
        '/suite/drive/modules/08_preview_archive_actions.js',
        '/suite/drive/modules/13_sync.js',
        '/suite/drive/modules/13_move.js',
        '/suite/js/free-model-disclosure.js',
        '/suite/drive/modules/15_free_disclosure.js',
        '/suite/drive/modules/16_gbarchive.js',
    ];
    if (!window.GBSessionCompat) modules.unshift('/suite/js/gb-shared_a.js');
    window.DriveAI = window.DriveAI || null;
    window.DriveComments = window.DriveComments || null;

    function buildRevision() {
        var meta = document.querySelector ? document.querySelector('meta[name="gb-version"]') : null;
        if (meta && meta.content) return meta.content;
        var product = window.productConfig || {};
        var loader = document.currentScript;
        var assetVersion = loader && loader.src && new URL(loader.src).searchParams.get("v");
        return window.__GB_BUILD_REVISION__ || product.commit || product.git_commit ||
            product.version || assetVersion || "";
    }

    function moduleUrl(src, revision) {
        var url = new URL(src, document.baseURI);
        if (revision) url.searchParams.set(url.searchParams.has("v") ? "rev" : "v", revision);
        return url.href;
    }

    function message(key, fallback) {
        return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
    }

    function showRetry() {
        var content = document.getElementById("drive-content") || document.getElementById("file-grid");
        if (!content) return;
        content.removeAttribute("aria-busy");
        content.innerHTML = '<div class="empty-state" role="status" aria-live="polite">' +
            '<h3 data-i18n="drive-list-error-title"></h3>' +
            '<p data-i18n="drive-list-error-desc"></p>' +
            '<button type="button" class="btn-primary" data-i18n="action-retry"></button>' +
            '</div>';
        content.querySelector("h3").textContent = message("drive-list-error-title", "This list could not be loaded");
        content.querySelector("p").textContent = message("drive-list-error-desc", "Drive did not answer in time. Check your connection and try again.");
        content.querySelector("button").textContent = message("action-retry", "Retry");
        content.querySelector("button").addEventListener("click", function () {
            // A fresh document can safely execute classic scripts with global let/const declarations.
            window.location.reload();
        });
    }

    window.showDriveModuleRetry = showRetry;
    var revision = buildRevision();
    var features = {
        preview: [
            '/suite/drive/modules/08_format_registry_data.js',
            '/suite/drive/modules/08_format_registry.js',
            '/suite/drive/modules/08_format_registry_archive.js',
            '/suite/drive/modules/08_format_registry_lzma.js',
            '/suite/drive/modules/08_format_registry_7z_streams.js',
            '/suite/drive/modules/08_format_registry_7z.js',
            '/suite/drive/modules/08_format_registry_gzip.js',
            '/suite/drive/modules/08_format_registry_rar.js',
            '/suite/drive/modules/08_format_registry_archive_more.js',
            '/suite/drive/modules/08_format_registry_sniff.js',
            '/suite/drive/modules/08_format_registry_extract.js',
            '/suite/drive/modules/08_format_registry_facts.js',
            '/suite/drive/modules/08_format_registry_metadata.js',
            '/suite/drive/modules/08_drive_metadata_api.js',
            '/suite/drive/modules/08_preview_parse.js',
            '/suite/drive/modules/08_drive_archive_api.js',
            '/suite/drive/modules/08_drive_archive_ui.js',
            '/suite/drive/modules/08_preview_archive_dialog.js',
            '/suite/drive/modules/08_preview_archive_actions.js',
            '/suite/drive/modules/08_preview_render.js',
            '/suite/drive/modules/08_preview_media.js',
            '/suite/drive/modules/08_preview_metadata.js',
            '/suite/drive/modules/08_preview_archive.js',
            '/suite/drive/modules/08_preview.js',
        ],
        ai: ['/suite/drive/modules/09_ai.js'],
        quickOpen: ['/suite/drive/modules/14_quick_open.js'],
    };
    var assets = new Map();

    function appendModule(src, onFailure) {
        if (assets.has(src)) return assets.get(src);
        var script = document.createElement("script");
        script.async = false;
        script.src = moduleUrl(src, revision);
        var pending = new Promise(function (resolve, reject) {
            script.onload = resolve;
            script.onerror = function () {
                script.remove();
                assets.delete(src);
                if (onFailure) onFailure();
                reject(new Error("Could not load " + src));
            };
        });
        assets.set(src, pending);
        document.body.appendChild(script);
        return pending;
    }

    window.loadDriveFeature = function (name) {
        return Promise.all(features[name].map(function (src) {
            return appendModule(src);
        }));
    };

    function failEssentialLoad() {
        window.__GB_DRIVE_MODULES_FAILED__ = true;
        showRetry();
    }

    // Keep the guard after a failure so reopening cannot redeclare global bindings.
    window.__GB_DRIVE_MODULES_LOADED__ = false;
    window.__GB_DRIVE_MODULES_FAILED__ = false;
    Promise.all(modules.map(function (src) {
        return appendModule(src, failEssentialLoad);
    })).then(function () {
        return appendModule('/suite/drive/modules/99_init.js', failEssentialLoad);
    }).then(function () {
        window.__GB_DRIVE_MODULES_LOADING__ = false;
        window.__GB_DRIVE_MODULES_LOADED__ = true;
    }).catch(function () {
        window.__GB_DRIVE_MODULES_LOADING__ = false;
    });
})();
