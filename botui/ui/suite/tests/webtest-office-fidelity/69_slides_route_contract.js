"use strict";

var h = require("./00_harness");

var ROUTES = "botserver/crates/botslides/src/routes.rs";
var SERVER_LAYERS = "botserver/src/main_module/server/server_layers.rs";
var RUN_AXUM = "botserver/src/main_module/server/run_axum_server.rs";
var CONTRACT_TEST = "botserver/crates/botslides/src/route_contract_tests.rs";
var LIB = "botserver/crates/botslides/src/lib.rs";
var COLLAB = "botui/ui/suite/js/collab.js";

function countIn(src, needle) {
  return src.split(needle).length - 1;
}

function compact(src) {
  return src.replace(/\s+/g, "");
}

function contains(src, needle, msg) {
  h.assert(src.indexOf(needle) !== -1,
    (msg || "source must contain") + " <" + needle + ">");
}

function absent(src, needle, msg) {
  h.assert(src.indexOf(needle) === -1,
    (msg || "source must not contain") + " <" + needle + ">");
}

function route(flat, path, methodAndHandler) {
  var needle = '"' + path + '"';
  var at = flat.indexOf(needle);
  h.assert(at !== -1, "router must declare <" + path + ">");
  h.assertEqual(countIn(flat, needle), 1, "<" + path + "> must be declared exactly once");
  h.assert(flat.slice(at, at + 160).indexOf(methodAndHandler) !== -1,
    "<" + path + "> must be wired to <" + methodAndHandler + "> :: " + flat.slice(at, at + 160));
}

h.staticTest("#2922 the four required Slides paths are registered with the documented methods", function () {
  var src = h.readRepo(ROUTES);
  h.assert(src.length > 4000, "routes.rs must be the non-trivial shipped router");
  var flat = compact(src);

  contains(flat, "pubfnconfigure_slides_routes", "the router builder must exist");
  h.assertGreater(countIn(flat, ".route("), 30,
    "the builder must contain many sibling routes, not only the four asserted ones");

  route(flat, "/api/slides/slide/add", "post(handle_add_slide::<D>)");
  route(flat, "/api/slides/media/list", "get(handle_list_media::<D>)");
  route(flat, "/api/slides/presenter/start", "post(handle_start_presenter::<D>)");
  route(flat, "/ws/slides/:presentation_id", "get(handle_slides_websocket::<D>)");

  absent(flat, '"/ws/slides/{presentation_id}"', "axum 0.8 spelling must not be used");
  absent(flat, '"/api/slides/{id}"', "axum 0.8 spelling must not be used");

  var layers = compact(h.readRepo(SERVER_LAYERS));
  contains(layers, '#[cfg(feature="slides")]', " Slides routes are feature gated");
  contains(layers, "pub(super)fnadd_slides_routes", "add_slides_routes must exist");
  contains(layers, "crate::slides::routes::configure_slides_routes()",
    "the host router must merge the botslides router");
  contains(layers, "slides_user_middleware", "sibling authorization middleware is preserved");
  contains(layers, ".with_state(state)", "the merged router must carry its state");
  contains(compact(h.readRepo(RUN_AXUM)), "add_slides_routes(base_router,&app_state)",
    "run_axum_server must install the Slides router");
});

h.staticTest("#2922 every shipped caller uses the exact registered path", function () {
  var callers = [
    ["botui/ui/suite/slides/modules/13_delta.js", 'request("/api/slides/slide/add"'],
    ["botui/ui/suite/slides/modules/13_insert_place.js", 'this.post("/api/slides/slide/add"'],
    ["botui/ui/suite/slides/modules/44_stm_media_controls.js", '"/api/slides/media/list?presentation_id="'],
    ["botserver/crates/botslides/src/ui_fragments/sidebars.rs", 'hx-post="/api/slides/presenter/start"'],
    ["botserver/crates/botslides/src/ui_fragments/panels.rs", 'hx-post="/api/slides/presenter/start"']
  ];

  callers.forEach(function (entry) {
    var src = h.readRepo(entry[0]);
    h.assert(src.length > 200, "non-vacuity: non-trivial caller " + entry[0]);
    contains(src, entry[1], entry[0] + " must call the registered path");
    absent(src, "/api/slides/slide/add/", entry[0] + " stale slide/add path");
    absent(src, "/api/slides/media/list/", entry[0] + " stale media/list path");
    absent(src, "/api/slides/presenter/start/", entry[0] + " stale presenter/start path");
  });

  var delta = h.readRepo("botui/ui/suite/slides/modules/13_delta.js");
  contains(delta, "return fetch(url, {",
    "the delta request helper must POST through fetch");
  contains(delta, 'method: "POST"', "the delta request helper must keep the POST verb");

  var collab = h.readRepo(COLLAB);
  h.assert(collab.length > 12000, "non-vacuity: collab.js is the shipped client");
  contains(collab, 'return proto + "//" + loc.host + "/ws/" + app + "/" + encodeURIComponent(docId);',
    "the default WS URL must be /ws/<app>/<docId>");
  contains(collab, "slides: true", "slides must use the realtime WS route");
  absent(collab, '"/ws/slide/"', "no singular /ws/slide/ path");
});

h.staticTest("#2922 an offline contract test proves 101 and fails on a missing route", function () {
  h.assert(h.fileExistsRepo(CONTRACT_TEST), "the offline route-contract test must ship");
  var src = h.readRepo(CONTRACT_TEST);
  h.assert(src.length > 4000, "non-vacuity: the contract test is non-trivial");

  ["/api/slides/media/list", "/api/slides/slide/add", "/api/slides/presenter/start",
    "/ws/slides/", "handshake(", "HTTP/1.1 101", "NOT_FOUND",
    "configure_slides_routes", "verified_ws_token"
  ].forEach(function (needle) {
    contains(src, needle, "route contract test must pin <" + needle + ">");
  });

  var lib = compact(h.readRepo(LIB));
  contains(lib, '#[path="route_contract_tests.rs"]', "the contract test must be registered");
  contains(lib, "modroute_contract_tests;", "the contract test module must build");
});

h.staticTest("#2922 affected Slides handlers do not leak raw Drive errors", function () {
  var handlers = [
    "botserver/crates/botslides/src/handlers/media.rs",
    "botserver/crates/botslides/src/handlers/presenter.rs",
    "botserver/crates/botslides/src/handlers/slides/mod.rs"
  ];
  handlers.forEach(function (rel) {
    var src = h.readRepo(rel);
    h.assert(src.length > 500, "non-vacuity: non-trivial handler " + rel);
    absent(src, '"error": e', rel + " must not return a raw error string");
    contains(src, "log_and_sanitize_json", rel + " must use the shared sanitizer");
  });
});

h.staticTest("#2947 the media/list preloader is gated to the Slides app", function () {
  var init = h.readRepo("botui/ui/suite/slides/modules/45_stm_captions_init.js");
  h.assert(init.length > 400, "non-vacuity: captions init module is non-trivial");
  var flat = compact(init);

  contains(flat, 'document.body.addEventListener("htmx:afterSwap"',
    "the global swap listener must remain for live Slides swaps");
  contains(flat, 'if(!isSlidesNode(target))return;window.setTimeout(refreshAll,0);',
    "the swap listener must gate on the swapped element being inside Slides");
  contains(flat, 'functionrefreshAll(){if(!slidesMounted())return;',
    "refreshAll must be a no-op when the Slides app is not mounted");
  contains(flat, 'functionslidesMounted(){returnisSlidesNode(document.getElementById("slides-app"));',
    "mount detection must be anchored on the Slides app root");

  h.assertEqual(countIn(flat, "STM.loadSlideMedia()"), 2,
    "loadSlideMedia is called only by the gated refreshAll and the captions hub");
  contains(flat, 'if(!STM.captionsSwapBound){STM.captionsSwapBound=true;',
    "the global body listener must be installed only once");

  var routes = compact(h.readRepo(ROUTES));
  route(routes, "/api/slides/media/list", "get(handle_list_media::<D>)");
  var inventory = compact(h.readRepo(
    "botserver/src/core/bot/endpoint_inventory_minutes/slides_and_office.rs"));
  contains(inventory, '"GET",path:"/api/slides/media/list"',
    "media/list must stay in the API inventory");
});

h.test("#2947 an unrelated app's HTMX swap never calls the media/list preloader", function () {
  var calls = 0;
  var swapListener = null;
  var timers = [];
  var sandbox = {
    setTimeout: function (fn) { timers.push(fn); return timers.length; },
  };
  sandbox.window = sandbox;
  sandbox.SlidesTableMedia = {
    loadSlideMedia: function () { calls++; return Promise.resolve([]); },
    tableElements: function () { return []; },
    renderMediaOverlay: function () {},
  };
  sandbox.document = {
    readyState: "complete",  
    getElementById: function () { return null; },  
    addEventListener: function () {},
    body: {
      addEventListener: function (name, fn) {
        if (name === "htmx:afterSwap") swapListener = fn;
      },
    },
  };
  h.loadModules(["slides/modules/45_stm_captions_init.js"], sandbox);

  h.assert(swapListener !== null, "the global swap listener must still be installed");
  h.assertEqual(calls, 0, "binding outside Slides must not call loadSlideMedia");
  swapListener({ detail: { target: { closest: function () { return null; } } } });
  h.assertEqual(timers.length, 0, "unrelated swap must not schedule a refresh");
  h.assertEqual(calls, 0, "unrelated swap must not issue GET /api/slides/media/list");
});

var DIALOG_LAYER = "botui/ui/suite/slides/modules/04d_dialog_layer.js";
var SLIDES_HTML = "botui/ui/suite/slides/slides.html";
var DIALOG_ADOPTERS = [
  ["botui/ui/suite/slides/modules/40_stm_state.js",
    "}else{document.body.appendChild(overlay);}"],
  ["botui/ui/suite/slides/modules/49_om_dialog.js",
    "}else{(document.body||document.documentElement).appendChild(overlay);}"],
  ["botui/ui/suite/slides/modules/62_masters_dialog.js",
    "}else{document.body.appendChild(overlay);}"]
];

h.staticTest("#3884 toolbar dialogs mount in the shared Slides dialog host", function () {
  h.assert(h.fileExistsRepo(DIALOG_LAYER), "the Slides dialog layer must ship");
  var layer = compact(h.readRepo(DIALOG_LAYER));
  h.assert(layer.length > 3000, "non-vacuity: the dialog layer is non-trivial");

  contains(layer, 'varHOST_ID="slides-modal-container";',
    "the layer must reuse the AI dialog's host");
  contains(layer, 'varAPP_ID="slides-app";',
    "the layer must fall back to the Slides app root");
  contains(layer, "if(container)returncontainer;",
    "a mounted #slides-modal-container must win");
  contains(layer, "if(app)returnapp;",
    "the app root is the second choice");
  contains(layer, "returndocument.body||document.documentElement;",
    "body is only the last resort");
  contains(layer, "host.appendChild(overlay);",
    "open() must append to hostNode(), never document.body");
  absent(layer, "document.body.appendChild",
    "the layer must never mount an overlay on body");

  var html = compact(h.readRepo(SLIDES_HTML));
  contains(html, 'class="modal-host"id="slides-modal-container"',
    "slides.html must own the host element");
  contains(html, 'id="slides-app"', "the host must live inside #slides-app");
  contains(html, '"/suite/slides/modules/04d_dialog_layer.js"',
    "slides.html must load the dialog layer");
  var layerAt = html.indexOf("04d_dialog_layer.js");
  h.assert(layerAt !== -1, "the layer script tag must be found");
  DIALOG_ADOPTERS.forEach(function (entry) {
    var module = entry[0].split("/").pop();
    var at = html.indexOf(module);
    h.assert(at !== -1, module + " must be loaded by slides.html");
    h.assert(at > layerAt, module + " must load after the dialog layer");
  });
});

h.staticTest("#3884 dialog modules delegate the mount to the shared layer", function () {
  DIALOG_ADOPTERS.forEach(function (entry) {
    var file = entry[0];
    var src = h.readRepo(file);
    h.assert(src.length > 500, "non-vacuity: non-trivial dialog module " + file);
    var flat = compact(src);

    contains(flat, "varlayer=window.GBSlidesDialogLayer;",
      file + " must look up the shared layer");
    contains(flat, 'if(layer&&typeoflayer.open==="function"){',
      file + " must open through the layer when present");
    contains(flat, "entry=layer.open({overlay:overlay,",
      file + " must hand its overlay to the layer");
    contains(flat, entry[1],
      file + " may append to body only without the layer");
    h.assertEqual(countIn(flat, "if(entry)return;"), 1,
      file + " must leave Escape to the owning layer");
    contains(flat, "event.preventDefault();",
      file + " must keep its Tab trap and fallback Escape");
  });
});

h.staticTest("#3884 the dialog layer owns Escape for the topmost dialog only", function () {
  var layer = compact(h.readRepo(DIALOG_LAYER));

  contains(layer, 'window.addEventListener("keydown",onKeyDown,true);',
    "Escape must be trapped at window capture, before the shell");
  contains(layer, 'if(!event||event.key!=="Escape")return;',
    "the capture handler must only claim Escape");
  contains(layer, "varentry=topEntry();",
    "the handler must resolve the top of the stack");
  contains(layer, "if(!entry)return;",
    "an empty stack must leave Escape to the shell");
  contains(layer, "if(top&&top!==entry.dialog&&top!==entry.overlay)return;",
    "a dialog above the stack keeps Escape (GBKeyboard precedence)");
  contains(layer, "event.preventDefault();",
    "a claimed Escape must not reach the fullscreen shell");
  contains(layer, "event.stopImmediatePropagation();",
    "a claimed Escape must stop the shell capture handlers");
  contains(layer, 'closeEntry(entry,"escape",true);',
    "only the topmost entry closes and focus is restored");
  absent(layer, 'closeAll("escape")',
    "Escape must never dismiss the whole stack");
  contains(layer, "functioncloseEntry(entry,reason,restore)",
    "every dismissal closes through one path");
  contains(layer, "stack.splice(at,1);", "a closed entry leaves the stack");
  contains(layer, 'document.addEventListener("fullscreenchange",onFullscreenChange);',
    "leaving fullscreen must be observed");
  contains(layer, 'if(reason==="fullscreen-exit"&&!entries[i].fullscreen)continue;',
    "exit dismisses only dialogs opened on the fullscreen canvas");
  contains(layer,
    'if(kb&&typeofkb.registerOverlay==="function")kb.registerOverlay(entry.dialog);',
    "the topmost dialog must register with GBKeyboard");
});

h.test("#3884 open() mounts on the shared host and Escape closes only the top dialog", function () {
  function node(id) {
    return {
      id: id || "", nodeType: 1, className: "", isConnected: true,
      children: [], parentNode: null,
      appendChild: function (child) {
        child.parentNode = this;
        this.children.push(child);
        return child;
      },
      removeChild: function (child) {
        var at = this.children.indexOf(child);
        if (at >= 0) this.children.splice(at, 1);
        child.parentNode = null;
        return child;
      },
      focus: function () {}
    };
  }

  var body = node();
  var app = node("slides-app");
  var host = node("slides-modal-container");
  body.appendChild(app);
  app.appendChild(host);

  var focusCalls = 0;
  var opener = node();
  opener.focus = function () { focusCalls++; };

  var keydown = null;
  var keydownCapture = false;
  var registered = [];
  var topDialog = null;

  var documentStub = {
    body: body,
    documentElement: { contains: function () { return true; } },
    activeElement: opener,
    fullscreenElement: null,
    getElementById: function (id) {
      if (id === "slides-modal-container") return host;
      if (id === "slides-app") return app;
      return null;
    },
    addEventListener: function () {}
  };

  var sandbox = {
    document: documentStub,
    console: { error: function () {}, log: function () {}, warn: function () {} },
    addEventListener: function (name, fn, capture) {
      if (name === "keydown") {
        keydown = fn;
        keydownCapture = capture === true;
      }
    },
    GBKeyboard: {
      topDialog: function () { return topDialog; },
      registerOverlay: function (el) { registered.push(el); },
      unregisterOverlay: function (el) {
        var at = registered.indexOf(el);
        if (at >= 0) registered.splice(at, 1);
      }
    }
  };
  sandbox.window = sandbox;
  h.loadModules(["slides/modules/04d_dialog_layer.js"], sandbox);

  var layer = sandbox.GBSlidesDialogLayer;
  h.assert(layer && typeof layer.open === "function",
    "the shipped layer must expose open()");
  h.assertEqual(layer.host(), host,
    "host() must resolve #slides-modal-container");

  var one = node();
  var two = node();
  var firstDialog = node();
  var secondDialog = node();
  layer.open({ overlay: one, dialog: firstDialog });
  layer.open({ overlay: two, dialog: secondDialog });

  h.assertEqual(host.children.length, 2,
    "both overlays must mount in the shared host");
  h.assertEqual(body.children.length, 1,
    "no overlay may land on body");
  h.assertEqual(registered.length, 2,
    "each dialog must register with GBKeyboard");
  h.assertEqual(layer.depth(), 2, "the stack must hold both dialogs");
  h.assert(keydown !== null && keydownCapture,
    "Escape must be captured on window");

  function escape() {
    var state = { prevented: false, stopped: false };
    keydown({ key: "Escape",
      preventDefault: function () { state.prevented = true; },
      stopImmediatePropagation: function () { state.stopped = true; } });
    return state;
  }

  topDialog = firstDialog;
  var unowned = escape();
  h.assertEqual(layer.depth(), 2,
    "a dialog above the stack keeps Escape");
  h.assert(!unowned.prevented && !unowned.stopped,
    "an unowned Escape must pass through untouched");
  h.assertEqual(host.children.length, 2,
    "an unowned Escape must not dismiss anything");

  topDialog = secondDialog;
  var owned = escape();
  h.assert(owned.prevented,
    "a claimed Escape must not reach the fullscreen shell");
  h.assert(owned.stopped,
    "a claimed Escape must stop the shell capture handlers");
  h.assertEqual(layer.depth(), 1, "only the topmost dialog closes");
  h.assertEqual(host.children[0], one, "the lower dialog stays mounted");
  h.assertEqual(registered.length, 1,
    "only the closed dialog unregisters");

  topDialog = null;
  escape();
  h.assertEqual(layer.depth(), 0,
    "the second Escape closes the remaining dialog");
  h.assertEqual(host.children.length, 0,
    "the shared host must be left empty");
  h.assertEqual(body.children.length, 1, "body never gained an overlay");
  h.assertEqual(focusCalls, 2,
    "each dismissal restores focus to the opener");
});
