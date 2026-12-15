(function() {
    if (window.__GB_DRIVE_MODULES_LOADING__ || window.__GB_DRIVE_MODULES_LOADED__) return;
    window.__GB_DRIVE_MODULES_LOADING__ = true;
    var modules = [
        '/suite/drive/modules/01_state.js',
        '/suite/drive/modules/02_api.js',
        '/suite/drive/modules/03_utils.js',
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
        '/suite/drive/modules/08_preview_parse.js',
        '/suite/drive/modules/08_preview_render.js',
        '/suite/drive/modules/08_preview.js',
        '/suite/drive/modules/09_ai.js',
        '/suite/drive/modules/11_external.js',
        '/suite/drive/modules/12_removable.js',
        '/suite/drive/modules/97_file_actions.js',
        '/suite/drive/modules/98_actions.js',
        '/suite/drive/modules/98_actions_clipboard.js',
        '/suite/drive/modules/98_actions_versions.js',
        '/suite/drive/modules/98_actions_extra.js',
        '/suite/drive/modules/98_actions_chat.js',
        '/suite/drive/modules/13_sync.js',
        '/suite/drive/modules/13_move.js',
        '/suite/drive/modules/14_quick_open.js',
        '/suite/js/free-model-disclosure.js',
        '/suite/drive/modules/15_free_disclosure.js',
        '/suite/drive/modules/99_init.js',
    ];
    window.DriveAI = window.DriveAI || null;
    window.DriveComments = window.DriveComments || null;

    function buildRevision() {
        var meta = document.querySelector ? document.querySelector('meta[name="gb-version"]') : null;
        if (meta && meta.content) return meta.content;
        var product = window.productConfig || {};
        return window.__GB_BUILD_REVISION__ || product.version || "";
    }

    function moduleUrl(src, revision) {
        var url = new URL(src, document.baseURI);
        if (revision && !url.searchParams.has("v")) url.searchParams.set("v", revision);
        return url.href;
    }

    function message(key, fallback) {
        return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
    }

    function showRetry() {
        var content = document.getElementById("drive-content") || document.getElementById("file-grid");
        if (!content) return;
        content.innerHTML = '<div class="empty-state" role="alert" aria-live="assertive">' +
            '<h3>' + message("drive-list-error-title", "This list could not be loaded") + '</h3>' +
            '<p>' + message("drive-list-error-desc", "Drive did not answer in time. Check your connection and try again.") + '</p>' +
            '<button type="button" class="btn-primary">' + message("action-retry", "Retry") + '</button>' +
            '</div>';
        var retry = content.querySelector("button");
        if (retry) {
            retry.addEventListener("click", function() {
                window.location.reload();
            });
        }
    }

    var revision = buildRevision();
    var pending = modules.length;
    var failures = [];
    function settle() {
        pending -= 1;
        if (pending > 0) return;
        window.__GB_DRIVE_MODULES_LOADING__ = false;
        window.__GB_DRIVE_MODULES_LOADED__ = true;
        if (failures.length > 0) showRetry();
    }

    /*
     * #3728 — dynamic classic scripts are async by default. Setting
     * async=false keeps dependency order while the browser downloads all
     * modules in parallel instead of waiting for each onload in turn.
     */
    modules.forEach(function(src) {
        var script = document.createElement("script");
        script.src = moduleUrl(src, revision);
        script.async = false;
        script.onload = settle;
        script.onerror = function() {
            failures.push(src);
            settle();
        };
        document.body.appendChild(script);
    });
})();
