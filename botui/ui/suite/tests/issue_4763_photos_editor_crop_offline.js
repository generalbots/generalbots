"use strict";

/* #4763 — crop must be a real editor operation and survive undo snapshots. */
const fs = require("fs");
const editor = fs.readFileSync(
  "botui/ui/suite/photos/photos-editor.js", "utf8"
);
const history = fs.readFileSync(
  "botui/ui/suite/photos/modules/04_editor_history.js", "utf8"
);

function includes(source, needle, message) {
  if (!source.includes(needle)) throw new Error(message + ": missing " + needle);
}

includes(editor, 'q(root, "peCropBtn")', "editor exposes the crop control");
includes(editor, "st.crop = !st.crop", "crop toggles editor state");
includes(editor, "ctx.drawImage(st.img, cropX, cropY, cropSize, cropSize", "crop renders a square source region");
includes(history, 'crop: !!st.crop', "crop state is captured in history");
includes(history, 'st.crop = !!snapshot.crop', "crop state is restored from history");

console.log("issue 4763 Photos editor crop: PASS");
