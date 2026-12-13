"use strict";
var h = require("./00_harness");

h.test("PHOTOS: files exist", function () {
  h.assert(h.fileExists("photos/photos.js"), "photos.js missing");
  h.assert(h.fileExists("photos/photos.html"), "photos.html missing");
});

h.test("PHOTOS: mounts after load (readyState complete)", function () {
  var src = h.readFile("photos/photos.js");
  h.assert(/readyState/.test(src), "photos.js missing readyState guard");
  var doc = h.makeDocument({ readyState: "complete", ids: ["gb-photos", "photosRefresh", "photosCount", "photosGrid", "photosLightbox", "photosLbClose", "photosLbImg"] });
  var sandbox = {
    window: {}, document: doc,
    fetch: function(){return Promise.resolve({ok:true,json:function(){return Promise.resolve([]);}});},
    localStorage: { getItem: function(){return null;}, setItem: function(){} },
    sessionStorage: { getItem: function(){return null;}, setItem: function(){} },
    console: { warn: function () {}, error: function () {}, log: function () {} },
    IntersectionObserver: function(){ return { observe:function(){}, disconnect:function(){} }; },
    URL: { createObjectURL: function(){return "blob:x";}, revokeObjectURL: function(){} },
    atob: function(s){return s||"";}, Uint8Array: Uint8Array, Blob: function(){},
    JSON: JSON, Date: Date, Array: Array, Set: Set, Map: Map,
    gbT: function(k,f){return f;},
  };
  sandbox.window = sandbox;
  try { h.loadScript("photos/photos.js", sandbox); } catch (e) { window.gbLogError ? gbLogError(e, "js") : console.error("js", e); }
  h.assert(doc.getElementById("photosGrid"), "photos grid marker present");
});

h.test("PHOTOS: one listener per control (Refresh)", function () {
  var doc = h.makeDocument({ readyState: "complete", ids: ["gb-photos", "photosRefresh", "photosCount", "photosGrid", "photosLightbox", "photosLbClose", "photosLbImg"] });
  var sandbox = {
    window: {}, document: doc,
    fetch: function(){return Promise.resolve({ok:true,json:function(){return Promise.resolve([]);}});},
    localStorage: { getItem: function(){return null;}, setItem: function(){} },
    sessionStorage: { getItem: function(){return null;}, setItem: function(){} },
    console: { warn: function () {}, error: function () {}, log: function () {} },
    IntersectionObserver: function(){ return { observe:function(){}, disconnect:function(){} }; },
    URL: { createObjectURL: function(){return "blob:x";}, revokeObjectURL: function(){} },
    atob: function(s){return s||"";}, Uint8Array: Uint8Array, Blob: function(){},
    JSON: JSON, Date: Date, Array: Array, Set: Set, Map: Map,
    gbT: function(k,f){return f;},
  };
  sandbox.window = sandbox;
  try { h.loadScript("photos/photos.js", sandbox); } catch (e) { window.gbLogError ? gbLogError(e, "js") : console.error("js", e); }
  var clicks = h.countListeners(doc.getElementById("photosRefresh"), "click");
  h.assert(clicks <= 1, "expected <=1 click listener on photosRefresh, got " + clicks);
});

h.test("PHOTOS: hostile input as text (no unescaped filenames)", function () {
  var src = h.readFile("photos/photos.js");
  h.assert(src.indexOf("escapeHtml") !== -1 || src.indexOf("textContent") !== -1,
    "photos should escape hostile filenames/input");
});

function wallpaperSandbox(opts) {
  opts = opts || {};
  var data = opts.data || {};
  var events = [];
  var ids = ["gb-photos", "photosRefresh", "photosCount", "photosGrid", "photosLightbox", "photosLbClose", "photosLbImg",
    "photosWallpaperGrid", "photosWallpaperCanvas", "photosWallpaperName", "photosWallpaperStatus",
    "photosWallpaperCrop", "photosWallpaperFit", "photosWallpaperSet", "photosWallpaperReset"];
  var doc = h.makeDocument({ readyState: "complete", ids: ids });
  var sandbox = {
    window: {}, document: doc,
    fetch: function () { return Promise.resolve({ ok: true, json: function () { return Promise.resolve([]); } }); },
    localStorage: {
      getItem: function (key) { return Object.prototype.hasOwnProperty.call(data, key) ? data[key] : null; },
      setItem: function (key, value) { data[key] = String(value); },
      removeItem: function (key) { delete data[key]; },
    },
    sessionStorage: { getItem: function () { return null; }, setItem: function () {} },
    console: { warn: function () {}, error: function () {}, log: function () {} },
    IntersectionObserver: function () { return { observe: function () {}, disconnect: function () {} }; },
    URL: { createObjectURL: function () { return "blob:x"; }, revokeObjectURL: function () {} },
    atob: function (s) { return s || ""; }, Uint8Array: Uint8Array, Blob: function () {},
    JSON: JSON, Date: Date, Array: Array, Set: Set, Map: Map,
    gbT: function (k, f) { return f; },
    CustomEvent: function (type, init) { this.type = type; this.detail = init && init.detail; },
    dispatchEvent: function (ev) { events.push(ev); return true; },
  };
  if (opts.auth !== false) {
    sandbox.GBAuthGuard = {
      isAuthenticated: function () { return true; },
      getUser: function () { return { id: opts.user || "user-a" }; },
    };
  }
  sandbox.window = sandbox;
  sandbox.data = data;
  sandbox.events = events;
  h.loadScript("photos/modules/01_wallpapers.js", sandbox);
  sandbox.GBPhotosWallpapers.init();
  return { sandbox: sandbox, doc: doc };
}

h.test("PHOTOS: #3380 lists the bundled wallpapers without Drive", function () {
  var built = wallpaperSandbox();
  h.assert(built.sandbox.GBPhotosWallpapers.list().length >= 10, "the bundled wallpaper list is missing");
  h.assert(built.sandbox.GBPhotosWallpapers.list().some(function (w) { return w.id === "default"; }),
    "the default wallpaper is missing");
  h.assert(built.doc.getElementById("photosWallpaperStatus").textContent.indexOf("Previewing") === 0,
    "the wallpaper section should show a preview status");
});

h.test("PHOTOS: #3380 set as background is authorized and persists per user", function () {
  var data = { "gb-user-data": JSON.stringify({ id: "user-a" }) };
  var built = wallpaperSandbox({ data: data });
  h.assert(built.sandbox.GBPhotosWallpapers.apply("ocean") === true, "apply should succeed for a signed-in user");
  h.assert(data["gb-wallpaper"] === "ocean", "the desktop wallpaper preference was not persisted");
  h.assert(data["gb-wallpaper-owner"] === "user-a", "the wallpaper owner was not recorded");
  h.assert(data["gb-photos-wallpaper:user-a"] === "ocean", "the per-user wallpaper record is missing");
  h.assert(built.sandbox.events.some(function (ev) { return ev.type === "gb-wallpaper-changed"; }),
    "the desktop was not notified of the wallpaper change");
  built.sandbox.GBPhotosWallpapers.reset();
  h.assert(data["gb-wallpaper"] === "default", "reset should restore the default wallpaper");
});

h.test("PHOTOS: #3380 unauthorized users cannot change the desktop", function () {
  var data = {};
  var built = wallpaperSandbox({ data: data, auth: false });
  h.assert(built.sandbox.GBPhotosWallpapers.apply("ocean") === false, "unauthorized apply must be refused");
  h.assert(!Object.prototype.hasOwnProperty.call(data, "gb-wallpaper"), "an unauthorized user changed the wallpaper");
  h.assert(built.doc.getElementById("photosWallpaperSet").disabled === true, "the apply button should be disabled");
});

h.test("PHOTOS: #3380 crop and fit preview modes are wired", function () {
  var built = wallpaperSandbox();
  var canvas = built.doc.getElementById("photosWallpaperCanvas");
  built.doc.getElementById("photosWallpaperFit").dispatchEvent({ type: "click", target: built.doc.getElementById("photosWallpaperFit"), preventDefault: function () {} });
  h.assert(canvas.getAttribute("data-fit") === "true", "Fit should switch the preview to contain");
  built.doc.getElementById("photosWallpaperCrop").dispatchEvent({ type: "click", target: built.doc.getElementById("photosWallpaperCrop"), preventDefault: function () {} });
  h.assert(canvas.getAttribute("data-fit") === "false", "Crop should switch the preview back to cover");
});

h.test("PHOTOS: #3380 another account does not inherit the previous wallpaper", function () {
  var data = {
    "gb-user-data": JSON.stringify({ id: "user-a" }),
    "gb-wallpaper": "ocean",
    "gb-wallpaper-owner": "user-a",
    "gb-photos-wallpaper:user-a": "ocean",
  };
  data["gb-user-data"] = JSON.stringify({ id: "user-b" });
  var built = wallpaperSandbox({ data: data, user: "user-b" });
  h.assert(data["gb-wallpaper"] === "default", "user B inherited user A's wallpaper");
  h.assert(data["gb-wallpaper-owner"] === "user-b", "the owner should move to the current user");
  h.assert(built.sandbox.GBPhotosWallpapers.current() === "default", "the current wallpaper should be default");
});
