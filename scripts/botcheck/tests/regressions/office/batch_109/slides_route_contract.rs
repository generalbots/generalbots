use super::support::{
    compact, count_matches, exists, find_index, forbid_text, ordered, read, require_text,
    slice_from, span,
};

const ROUTES: &str = "botserver/crates/botslides/src/routes.rs";
const SERVER_LAYERS: &str = "botserver/src/main_module/server/server_layers.rs";
const RUN_AXUM: &str = "botserver/src/main_module/server/run_axum_server.rs";
const CONTRACT_TEST: &str = "botserver/crates/botslides/src/route_contract_tests.rs";
const LIB: &str = "botserver/crates/botslides/src/lib.rs";
const COLLAB: &str = "botui/ui/suite/js/collab.js";
const DIALOG_LAYER: &str = "botui/ui/suite/slides/modules/04d_dialog_layer.js";
const SLIDES_HTML: &str = "botui/ui/suite/slides/slides.html";
const CAPTIONS_INIT: &str = "botui/ui/suite/slides/modules/45_stm_captions_init.js";
const DIALOG_ADOPTERS: [(&str, &str); 3] = [
    (
        "botui/ui/suite/slides/modules/40_stm_state.js",
        "}else{document.body.appendChild(overlay);}",
    ),
    (
        "botui/ui/suite/slides/modules/49_om_dialog.js",
        "}else{(document.body||document.documentElement).appendChild(overlay);}",
    ),
    (
        "botui/ui/suite/slides/modules/62_masters_dialog.js",
        "}else{document.body.appendChild(overlay);}",
    ),
];

fn route(flat: &str, path: &str, method_and_handler: &str) {
    let needle = format!("\"{path}\"");
    let at = find_index(flat, &needle, "route declaration");
    assert_eq!(
        count_matches(flat, &needle),
        1,
        "<{path}> must be declared exactly once"
    );
    let tail = slice_from(flat, &needle, "route declaration tail");
    let window: String = tail.chars().take(160).collect();
    assert!(
        window.contains(method_and_handler),
        "<{path}> must wire <{method_and_handler}> :: {window}"
    );
    let _ = at;
}

#[test]
fn required_slides_paths_registered_with_documented_methods() {
    let src = read(ROUTES);
    assert!(src.len() > 4000, "routes.rs must be shipped router");
    let flat = compact(&src);
    require_text(&flat, "pubfnconfigure_slides_routes", "router builder");
    assert!(
        count_matches(&flat, ".route(") > 30,
        "builder contains many sibling routes"
    );

    route(&flat, "/api/slides/slide/add", "post(handle_add_slide::<D>)");
    route(&flat, "/api/slides/media/list", "get(handle_list_media::<D>)");
    route(&flat, "/api/slides/presenter/start", "post(handle_start_presenter::<D>)");
    route(&flat, "/ws/slides/:presentation_id", "get(handle_slides_websocket::<D>)");

    forbid_text(&flat, "\"/ws/slides/{presentation_id}\"", "axum 0.8 spelling");
    forbid_text(&flat, "\"/api/slides/{id}\"", "axum 0.8 spelling");

    let layers = compact(&read(SERVER_LAYERS));
    require_text(&layers, "#[cfg(feature=\"slides\")]", "feature gate");
    require_text(&layers, "pub(super)fnadd_slides_routes", "add_slides_routes");
    require_text(
        &layers,
        "crate::slides::routes::configure_slides_routes()",
        "host merges slides router",
    );
    require_text(&layers, "slides_user_middleware", "authorization middleware");
    require_text(&layers, ".with_state(state)", "merged router state");
    require_text(
        &compact(&read(RUN_AXUM)),
        "add_slides_routes(base_router,&app_state)",
        "run_axum_server installs slides router",
    );
}

#[test]
fn every_shipped_caller_uses_exact_registered_path() {
    let callers = [
        (
            "botui/ui/suite/slides/modules/13_delta.js",
            "request(\"/api/slides/slide/add\"",
        ),
        (
            "botui/ui/suite/slides/modules/13_insert_place.js",
            "this.post(\"/api/slides/slide/add\"",
        ),
        (
            "botui/ui/suite/slides/modules/44_stm_media_controls.js",
            "\"/api/slides/media/list?presentation_id=\"",
        ),
        (
            "botserver/crates/botslides/src/ui_fragments/sidebars.rs",
            "hx-post=\"/api/slides/presenter/start\"",
        ),
        (
            "botserver/crates/botslides/src/ui_fragments/panels.rs",
            "hx-post=\"/api/slides/presenter/start\"",
        ),
    ];
    for (file, needle) in callers {
        let src = read(file);
        assert!(src.len() > 200, "non-vacuity: non-trivial caller {file}");
        require_text(&src, needle, &format!("{file} calls registered path"));
        forbid_text(&src, "/api/slides/slide/add/", &format!("{file} stale slide/add path"));
        forbid_text(&src, "/api/slides/media/list/", &format!("{file} stale media/list path"));
        forbid_text(
            &src,
            "/api/slides/presenter/start/",
            &format!("{file} stale presenter/start path"),
        );
    }

    let delta = [
        read("botui/ui/suite/slides/modules/13_delta.js"),
        read("botui/ui/suite/slides/modules/13_delta_helpers.js"),
    ]
    .join("\n");
    require_text(&delta, "return fetch(url, {", "delta posts through fetch");
    require_text(&delta, "method: \"POST\"", "delta keeps POST verb");

    let collab = read(COLLAB);
    assert!(collab.len() > 12000, "collab.js is shipped client");
    require_text(
        &collab,
        "return proto + \"//\" + loc.host + \"/ws/\" + app + \"/\" + encodeURIComponent(docId);",
        "default WS URL is /ws/<app>/<docId>",
    );
    require_text(&collab, "slides: true", "slides uses realtime WS route");
    forbid_text(&collab, "\"/ws/slide/\"", "no singular /ws/slide/ path");
}

#[test]
fn offline_contract_test_proves_101_and_fails_on_missing_route() {
    assert!(exists(CONTRACT_TEST), "offline route-contract test ships");
    let src = read(CONTRACT_TEST);
    assert!(src.len() > 4000, "non-vacuity: contract test");
    for needle in [
        "/api/slides/media/list",
        "/api/slides/slide/add",
        "/api/slides/presenter/start",
        "/ws/slides/",
        "handshake(",
        "HTTP/1.1 101",
        "NOT_FOUND",
        "configure_slides_routes",
        "verified_ws_token",
    ] {
        require_text(&src, needle, "route contract test pin");
    }
    let lib = compact(&read(LIB));
    require_text(&lib, "#[path=\"route_contract_tests.rs\"]", "contract test registered");
    require_text(&lib, "modroute_contract_tests;", "contract test module builds");
}

#[test]
fn affected_slides_handlers_do_not_leak_raw_drive_errors() {
    for file in [
        "botserver/crates/botslides/src/handlers/media.rs",
        "botserver/crates/botslides/src/handlers/presenter.rs",
        "botserver/crates/botslides/src/handlers/slides/mod.rs",
    ] {
        let src = read(file);
        assert!(src.len() > 500, "non-vacuity: non-trivial handler {file}");
        forbid_text(&src, "\"error\": e", &format!("{file} must not leak raw error"));
        require_text(&src, "log_and_sanitize_json", &format!("{file} uses sanitizer"));
    }
}

#[test]
fn media_list_preloader_is_gated_to_slides_app() {
    let init = read(CAPTIONS_INIT);
    assert!(init.len() > 400, "captions init module is non-trivial");
    let flat = compact(&init);
    require_text(
        &flat,
        "document.body.addEventListener(\"htmx:afterSwap\"",
        "global swap listener remains",
    );
    require_text(
        &flat,
        "if(!isSlidesNode(target))return;window.setTimeout(refreshAll,0);",
        "swap listener gates on Slides ancestry",
    );
    require_text(
        &flat,
        "functionrefreshAll(){if(!slidesMounted())return;",
        "refreshAll no-op outside Slides",
    );
    require_text(
        &flat,
        "functionslidesMounted(){returnisSlidesNode(document.getElementById(\"slides-app\"));",
        "mount anchored on Slides app root",
    );
    assert_eq!(
        count_matches(&flat, "STM.loadSlideMedia()"),
        2,
        "loadSlideMedia only in gated refreshAll and captions hub"
    );
    require_text(
        &flat,
        "if(!STM.captionsSwapBound){STM.captionsSwapBound=true;",
        "global body listener installed once",
    );

    let routes = compact(&read(ROUTES));
    route(&routes, "/api/slides/media/list", "get(handle_list_media::<D>)");
    let inventory = compact(&read(
        "botserver/src/core/bot/endpoint_inventory_minutes/slides_and_office.rs",
    ));
    require_text(
        &inventory,
        "\"GET\",path:\"/api/slides/media/list\"",
        "media/list stays in API inventory",
    );
}

#[test]
fn toolbar_dialogs_mount_in_shared_slides_dialog_host() {
    assert!(exists(DIALOG_LAYER), "Slides dialog layer ships");
    let layer = compact(&read(DIALOG_LAYER));
    assert!(layer.len() > 3000, "non-vacuity: dialog layer");
    require_text(&layer, "varHOST_ID=\"slides-modal-container\";", "shared host id");
    require_text(&layer, "varAPP_ID=\"slides-app\";", "Slides app root id");
    require_text(&layer, "if(container)returncontainer;", "mounted host wins");
    require_text(&layer, "if(app)returnapp;", "app root second choice");
    require_text(&layer, "returndocument.body||document.documentElement;", "body last resort");
    require_text(&layer, "host.appendChild(overlay);", "open appends to hostNode()");
    forbid_text(&layer, "document.body.appendChild", "layer never mounts on body");

    let html = compact(&read(SLIDES_HTML));
    require_text(
        &html,
        "class=\"modal-host\"id=\"slides-modal-container\"",
        "slides.html owns host element",
    );
    require_text(&html, "id=\"slides-app\"", "host lives inside slides app");
    require_text(
        &html,
        "\"/suite/slides/modules/04d_dialog_layer.js\"",
        "slides.html loads dialog layer",
    );
    let layer_at = find_index(&html, "04d_dialog_layer.js", "dialog layer script");
    for (file, _) in DIALOG_ADOPTERS {
        let module = match file.rsplit('/').next() {
            Some(value) => value,
            None => file,
        };
        let at = find_index(&html, module, "dialog module script");
        assert!(at > layer_at, "{module} loads after dialog layer");
    }
}

#[test]
fn dialog_modules_delegate_mount_to_shared_layer() {
    for (file, fallback) in DIALOG_ADOPTERS {
        let src = read(file);
        assert!(src.len() > 500, "non-vacuity: non-trivial dialog module {file}");
        let flat = compact(&src);
        require_text(&flat, "varlayer=window.GBSlidesDialogLayer;", "shared layer lookup");
        require_text(
            &flat,
            "if(layer&&typeoflayer.open===\"function\"){",
            "open through layer when present",
        );
        require_text(
            &flat,
            "entry=layer.open({overlay:overlay,",
            "overlay handed to layer",
        );
        require_text(&flat, fallback, "body fallback only without layer");
        assert_eq!(
            count_matches(&flat, "if(entry)return;"),
            1,
            "{file} leaves Escape to owning layer"
        );
        require_text(&flat, "event.preventDefault();", "Tab trap and fallback Escape kept");
    }
}

#[test]
fn dialog_layer_owns_escape_for_topmost_dialog_only() {
    let layer = compact(&read(DIALOG_LAYER));
    for needle in [
        "window.addEventListener(\"keydown\",onKeyDown,true);",
        "if(!event||event.key!==\"Escape\")return;",
        "varentry=topEntry();",
        "if(!entry)return;",
        "if(top&&top!==entry.dialog&&top!==entry.overlay)return;",
        "event.preventDefault();",
        "event.stopImmediatePropagation();",
        "closeEntry(entry,\"escape\",true);",
        "functioncloseEntry(entry,reason,restore)",
        "stack.splice(at,1);",
        "document.addEventListener(\"fullscreenchange\",onFullscreenChange);",
        "if(reason===\"fullscreen-exit\"&&!entries[i].fullscreen)continue;",
        "if(kb&&typeofkb.registerOverlay===\"function\")kb.registerOverlay(entry.dialog);",
    ] {
        require_text(&layer, needle, "dialog layer Escape contract");
    }
    forbid_text(&layer, "closeAll(\"escape\")", "Escape never dismisses whole stack");
}

#[test]
fn unrelated_app_htmx_swap_never_calls_preloader_source_contract() {
    // The original h.test loads 45_stm_captions_init.js in a JS VM. Node
    // execution is intentionally not spawned from Rust, so the same gating
    // assertions are pinned against the shipped source and the runtime gap is
    // recorded in the batch report.
    let flat = compact(&read(CAPTIONS_INIT));
    require_text(&flat, "functionisSlidesNode(node){", "Slides ancestry predicate");
    require_text(
        &flat,
        "node.closest('#slides-app,[data-gb-app=\"slides\"]')",
        "slides ancestry checks both anchors",
    );
    require_text(
        &flat,
        "functionslidesMounted(){returnisSlidesNode(document.getElementById(\"slides-app\"));",
        "mounted check requires slides app root",
    );
    let refresh = span(
        &flat,
        "functionrefreshAll(){",
        "functionbind(){",
        "refreshAll body",
    );
    require_text(refresh, "if(!slidesMounted())return;", "refreshAll skips non-Slides");
    ordered(
        refresh,
        "if(!slidesMounted())return;",
        "STM.loadSlideMedia()",
        "mount guard precedes media preload",
    );
    let listener = span(
        &flat,
        "if(!STM.captionsSwapBound){",
        "if(document.readyState===\"loading\")",
        "swap listener body",
    );
    ordered(
        listener,
        "if(!isSlidesNode(target))return;",
        "window.setTimeout(refreshAll,0);",
        "swap target gate precedes refresh scheduling",
    );
    assert_eq!(
        count_matches(&flat, "window.setTimeout(refreshAll,0)"),
        1,
        "one gated post-swap refresh schedule"
    );
}

#[test]
fn open_mounts_on_shared_host_and_escape_closes_only_top_source_contract() {
    // The original h.test builds a DOM stub and loads 04d_dialog_layer.js in a
    // JS VM. This Rust port pins the same host/stack/Escape branch in source
    // form; DOM execution remains a reported runtime gap.
    let layer = compact(&read(DIALOG_LAYER));
    let open = span(
        &layer,
        "functionopen(options){",
        "window.GBSlidesDialogLayer={",
        "dialog open",
    );
    require_text(open, "varoverlay=options.overlay;", "overlay option");
    require_text(open, "if(!overlay)returnnull;", "missing overlay rejected");
    require_text(open, "varhost=hostNode();", "mount resolves hostNode");
    require_text(open, "host.appendChild(overlay);", "overlay mounts in shared host");
    require_text(open, "stack.push(entry);", "opened dialog pushed on stack");
    require_text(
        open,
        "if(kb&&typeofkb.registerOverlay===\"function\")kb.registerOverlay(entry.dialog);",
        "opened dialog registers with GBKeyboard",
    );
    require_text(open, "listen();", "window capture listener installed");
    require_text(&layer, "depth:function(){returnstack.length;}", "depth reports stack length");

    let close = span(
        &layer,
        "functioncloseEntry(entry,reason,restore){",
        "functionprune(){",
        "closeEntry",
    );
    require_text(
        close,
        "if(overlay.parentNode)overlay.parentNode.removeChild(overlay);",
        "only entry overlay removed from host",
    );
    require_text(close, "stack.splice(at,1);", "only entry removed from stack");
    require_text(close, "if(restore)restoreFocus(entry);", "dismissal restores focus");
    require_text(
        &layer,
        "closeEntry(entry,\"escape\",true);",
        "topmost Escape closes and restores focus",
    );
    require_text(
        &layer,
        "if(top&&top!==entry.dialog&&top!==entry.overlay)return;",
        "unowned Escape above stack passes through",
    );
    require_text(&layer, "varhost=hostNode();", "host resolver");
    require_text(&layer, "if(container)returncontainer;", "mounted container wins");
    require_text(&layer, "if(app)returnapp;", "app root second");
    require_text(&layer, "returndocument.body||document.documentElement;", "body fallback");
}
