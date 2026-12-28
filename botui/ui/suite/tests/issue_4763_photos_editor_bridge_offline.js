"use strict";

/* #4763 — saved editor output must be applied as wallpaper, not merely reopen
 * the lightbox. This is an offline contract check for the Photos bridge. */
const fs = require("fs");
const source = fs.readFileSync(
  "botui/ui/suite/photos/modules/10_editor_bridge.js", "utf8"
);

function includes(needle, message) {
  if (!source.includes(needle)) throw new Error(message + ": missing " + needle);
}

includes('blobUrlFor(latestSaved.path, latestSaved.name, "wallpaper")', "saved image URL is resolved through the media store");
includes('wallpapers.setPhoto({ path: latestSaved.path, name: latestSaved.name, url: url })', "wallpaper preference is committed explicitly");
includes('photos-editor-wallpaper-failed', "wallpaper failures have an honest status");
includes('return false;', "wallpaper failure does not report success");
includes('root.gbPhotosLightbox.open(saved)', "saved context is reopened after apply");
includes('var next = latestSaved || activeContext', "closing the overlay preserves the saved or active context");
includes('activeContext = { path: String(context.path)', "reopening the editor records the active source context");
includes('photos-editor-wallpaper-applied', "successful wallpaper application is announced");

console.log("issue 4763 Photos editor bridge wallpaper: PASS");
