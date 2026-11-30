// Sequential module loader — ensures scripts execute in order
(function() {
    // Opening Drive a second time used to append a second copy of every
    // module. The classic scripts declare globals with `const` (e.g.
    // API_BASE in 01_state.js), so the duplicate copy threw
    // "Identifier 'API_BASE' has already been declared" and the app stopped
    // booting. Load the modules exactly once per page.
    if (window.__GB_DRIVE_MODULES_LOADING__ || window.__GB_DRIVE_MODULES_LOADED__) return;
    window.__GB_DRIVE_MODULES_LOADING__ = true;
    var modules = [
        '/suite/drive/modules/01_state.js',
        '/suite/drive/modules/02_api.js',
        '/suite/drive/modules/03_utils.js',
        '/suite/drive/modules/04_bots.js',
        '/suite/drive/modules/04_discover.js',
        '/suite/drive/modules/05_files.js?v=2',
        '/suite/drive/modules/05_files_lists.js',
        '/suite/drive/modules/05_files_tabs.js',
        '/suite/drive/modules/05b_photo_compress.js',
        '/suite/drive/modules/05c_upload_queue.js',
        '/suite/drive/modules/05_upload.js',
        '/suite/drive/modules/06_render.js',
        '/suite/drive/modules/06_file_badge.js',
        '/suite/drive/modules/05_files_conversation.js',
        '/suite/drive/modules/07_events.js',
        '/suite/drive/modules/07b_events_menus.js',
        '/suite/drive/modules/08_modals.js',
        '/suite/drive/modules/08_modals_editor.js',
        '/suite/drive/modules/08_preview_parse.js',
        '/suite/drive/modules/08_preview_render.js',
        '/suite/drive/modules/08_preview.js',
        '/suite/drive/modules/09_ai.js',
        '/suite/drive/modules/11_external.js',
        '/suite/drive/modules/12_removable.js',
        '/suite/drive/modules/98_actions.js',
        '/suite/drive/modules/98_actions_clipboard.js',
        '/suite/drive/modules/98_actions_versions.js',
        '/suite/drive/modules/98_actions_extra.js',
        '/suite/drive/modules/98_actions_chat.js',
        '/suite/drive/modules/13_sync.js',
        '/suite/drive/modules/14_quick_open.js',
        // Assistant parity: the shared free-model notice, loaded last so it
        // can attach to whatever Drive surfaces are present.
        '/suite/js/free-model-disclosure.js',
        '/suite/drive/modules/15_free_disclosure.js',
        '/suite/drive/modules/99_init.js',
    ];
    window.DriveAI = window.DriveAI || null;
    window.DriveComments = window.DriveComments || null;
    var ts = Date.now();
    function loadNext() {
        if (modules.length === 0) {
            window.__GB_DRIVE_MODULES_LOADING__ = false;
            window.__GB_DRIVE_MODULES_LOADED__ = true;
            return;
        }
        var src = modules.shift() + '?_=' + ts;
        var s = document.createElement('script');
        s.src = src;
        s.onload = loadNext;
        s.onerror = loadNext;
        document.body.appendChild(s);
    }
    loadNext();
})();
