"use strict";

// #3882 — the fallback is the only text guaranteed without a translation
// provider. It must interpolate its placeholders too, otherwise the Reuse
// failure renders a literal "{error}" exactly as the issue reported.
function siFill(text, params) {
  var value = text == null ? "" : String(text);
  if (!params || typeof params !== "object") return value;
  Object.keys(params).forEach(function (name) {
    var token = String(params[name]);
    value = value.split("{" + name + "}").join(token);
    value = value.split("{$" + name + "}").join(token);
    value = value.split("{ $" + name + " }").join(token);
  });
  return value;
}

function siT(key, fallback, params) {
  var text = typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
  if (text == null) text = fallback == null ? key : fallback;
  return siFill(text, params);
}

// #4196 — search compares folded text so a localized label with accents
// ("Título") still matches an unaccented query ("titulo"), and synonyms are
// searched across categories.
function siNorm(value) {
  var text = value == null ? "" : String(value);
  if (typeof text.normalize === "function") {
    try { text = text.normalize("NFD").replace(/[\u0300-\u036f]/g, ""); } catch (e) {   }
  }
  return text.toLowerCase().replace(/\s+/g, " ").trim();
}

var SI_CATEGORIES = [
  { id: "recent", key: "slides-insert-recent", fallback: "Recent" },
  { id: "favorites", key: "slides-insert-favorites", fallback: "Favourites" },
  { id: "layouts", key: "slides-insert-cat-layouts", fallback: "Layouts" },
  { id: "text", key: "slides-insert-cat-text", fallback: "Text" },
  { id: "media", key: "slides-insert-cat-media", fallback: "Media" },
  { id: "shapes", key: "slides-insert-cat-shapes", fallback: "Shapes" },
  { id: "icons", key: "slides-insert-cat-icons", fallback: "Icons" },
  { id: "charts", key: "slides-insert-cat-charts", fallback: "Charts" },
  { id: "tables", key: "slides-insert-cat-tables", fallback: "Tables" },
  { id: "diagrams", key: "slides-insert-cat-diagrams", fallback: "Diagrams" },
  { id: "equations", key: "slides-insert-cat-equations", fallback: "Equations" },
  { id: "fields", key: "slides-insert-cat-fields", fallback: "Fields" },
  { id: "reuse", key: "slides-insert-cat-reuse", fallback: "Reuse from deck" },
];

var SI_GLYPHS = {
  check: "M20 6 9 17l-5-5",
  star: "m12 2 3.1 6.3 6.9 1-5 4.9 1.2 6.9L12 17.8 5.8 21l1.2-6.9-5-4.9 6.9-1z",
  heart: "M20.8 4.6a5.5 5.5 0 0 0-7.8 0L12 5.7l-1-1.1a5.5 5.5 0 0 0-7.8 7.8L12 21l8.8-8.6a5.5 5.5 0 0 0 0-7.8z",
  arrow: "M5 12h14m-6-6 6 6-6 6",
  cloud: "M17.5 19a4.5 4.5 0 0 0 .5-9 6 6 0 0 0-11.6 1.5A3.8 3.8 0 0 0 7 19z",
  lock: "M5 11h14v10H5zM8 11V7a4 4 0 0 1 8 0v4",
  mail: "M3 5h18v14H3zM3 6l9 7 9-7",
  calendar: "M4 5h16v16H4zM8 3v4m8-4v4M4 10h16",
  user: "M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM4 21a8 8 0 0 1 16 0",
  chart: "M4 20V10m6 10V4m6 16v-7m4 7H2",
  folder: "M3 6h6l2 2h10v12H3z",
  bolt: "m13 2-9 12h7l-1 8 9-12h-7z",
};

var SI_ITEMS = [];
function siAdd(id, category, key, fallback, kind, keywords, extra) {
  SI_ITEMS.push(Object.assign({
    id: id, category: category, key: key, fallback: fallback,
    kind: kind, keywords: keywords || "",
  }, extra || {}));
}

var SI_LAYOUT_TITLE_OPTIONS = [
  { type: "text", name: "title", key: "label-title", fallback: "Title", placeholderKey: "label-title", placeholderFallback: "Title", value: "" },
  { type: "textarea", name: "body", key: "slides-masters-role-subtitle", fallback: "Subtitle", placeholderKey: "slides-masters-role-subtitle", placeholderFallback: "Subtitle", value: "" },
];
var SI_LAYOUT_CONTENT_OPTIONS = [
  { type: "text", name: "title", key: "label-title", fallback: "Title", placeholderKey: "label-title", placeholderFallback: "Title", value: "" },
  { type: "textarea", name: "body", key: "slides-insert-text-label", fallback: "Content", placeholderKey: "slides-insert-text-placeholder", placeholderFallback: "Type text to insert", value: "" },
];

siAdd("layout-title", "layouts", "slides-insert-layout-title", "Title slide", "layout", "title cover starter start", { glyph: "title", w: 960, h: 540, layout: "title", starter: true, options: SI_LAYOUT_TITLE_OPTIONS });
siAdd("layout-content", "layouts", "slides-insert-layout-content", "Title and content", "layout", "body content starter start text", { glyph: "content", layout: "content", starter: true, options: SI_LAYOUT_CONTENT_OPTIONS });
siAdd("layout-two-column", "layouts", "slides-insert-layout-two-column", "Two columns", "layout", "two column split side by side", { glyph: "two-col", layout: "two_column", w: 960, h: 540 });
siAdd("layout-section", "layouts", "slides-insert-layout-section", "Section header", "layout", "section divider chapter", { glyph: "section", layout: "section", w: 960, h: 540 });
siAdd("layout-image", "layouts", "slides-insert-layout-image", "Image highlight", "layout", "photo picture media highlight", { glyph: "image", layout: "image", w: 960, h: 540 });
siAdd("layout-blank", "layouts", "slides-insert-layout-blank", "Blank", "layout", "empty clean blank starter", { glyph: "blank", layout: "blank", w: 960, h: 540 });

// #4196 — one geometry source for every layout miniature, the larger preview
// and the starter placeholders. Coordinates mirror the server builders
// (`create_title_slide`, `create_content_slide`, `create_two_column_slide`,
// `create_section_slide`, `create_image_slide`, `create_blank_slide`) on the
// 960 x 540 deck page. Roles carry the sample label key so the preview is
// localized and never a row of identical diamond glyphs.
var SI_LAYOUT_DEFS = {
  title: {
    layout: "title", page: { w: 960, h: 540 }, roles: [
      { role: "title", x: 100, y: 200, w: 760, h: 100, fontSize: 44, bold: true, align: "center", sampleKey: "label-title", sampleFallback: "Title" },
      { role: "subtitle", x: 100, y: 320, w: 760, h: 60, fontSize: 24, align: "center", tone: "muted", sampleKey: "slides-masters-role-subtitle", sampleFallback: "Subtitle" },
    ],
  },
  content: {
    layout: "content", page: { w: 960, h: 540 }, roles: [
      { role: "title", x: 50, y: 40, w: 860, h: 60, fontSize: 32, bold: true, align: "left", sampleKey: "slides-outline-title-label", sampleFallback: "Slide title" },
      { role: "body", x: 50, y: 120, w: 860, h: 400, fontSize: 18, align: "left", sampleKey: "slides-masters-role-body", sampleFallback: "Content" },
    ],
  },
  two_column: {
    layout: "two_column", page: { w: 960, h: 540 }, roles: [
      { role: "title", x: 50, y: 40, w: 860, h: 60, fontSize: 32, bold: true, align: "left", sampleKey: "slides-outline-title-label", sampleFallback: "Slide title" },
      { role: "left", x: 50, y: 130, w: 410, h: 380, fontSize: 18, align: "left", sampleKey: "slides-insert-text-label", sampleFallback: "Left column" },
      { role: "right", x: 500, y: 130, w: 410, h: 380, fontSize: 18, align: "left", sampleKey: "slides-insert-text-label", sampleFallback: "Right column" },
    ],
  },
  section: {
    layout: "section", page: { w: 960, h: 540 }, roles: [
      { role: "title", x: 100, y: 240, w: 760, h: 90, fontSize: 40, bold: true, align: "center", sampleKey: "slides-outline-title-label", sampleFallback: "Section title" },
      { role: "subtitle", x: 100, y: 340, w: 760, h: 60, fontSize: 20, align: "center", tone: "muted", sampleKey: "slides-masters-role-subtitle", sampleFallback: "Section subtitle" },
    ],
  },
  image: {
    layout: "image", page: { w: 960, h: 540 }, roles: [
      { role: "title", x: 50, y: 40, w: 860, h: 60, fontSize: 32, bold: true, align: "left", sampleKey: "slides-outline-title-label", sampleFallback: "Slide title" },
      { role: "picture", x: 130, y: 130, w: 700, h: 380, fontSize: 18, align: "center", fill: "image", sampleKey: "slides-masters-role-picture", sampleFallback: "Drop an image here" },
    ],
  },
  blank: { layout: "blank", page: { w: 960, h: 540 }, roles: [] },
};

function siMasterState() {
  var M = window.GBSlidesMasters;
  if (!M) return null;
  var state = M.state;
  if (!state && typeof M.load === "function") {
    try { state = M.load(); } catch (e) { state = null; }
  }
  return state && Array.isArray(state.layouts) ? state : null;
}

function siMasterLayoutFor(state, layout) {
  if (!state) return null;
  var found = null;
  state.layouts.forEach(function (item) {
    if (found || !item || typeof item !== "object") return;
    var id = String(item.id || "").toLowerCase();
    var name = String(item.name || "").toLowerCase();
    if (layout === "title" && (id === "layout_title" || /^title(\b|$)/.test(name))) found = item;
    else if (layout === "content" && (id === "layout_body" || id === "layout_content" || /^(title and content|content|body)\b/.test(name))) found = item;
    else if (layout === "section" && (id === "layout_section" || /^section\b/.test(name))) found = item;
    else if (layout === "two_column" && (id === "layout_two_column" || /two.?column|split/.test(name))) found = item;
    else if (layout === "image" && (id === "layout_image" || /image|picture/.test(name))) found = item;
    else if (layout === "blank" && (id === "layout_blank" || /blank|empty/.test(name))) found = item;
  });
  return found;
}

function siMasterBox(placeholders, role) {
  if (!placeholders || typeof placeholders !== "object") return null;
  var keys = {
    title: ["title"], subtitle: ["subtitle", "body"], body: ["body", "content", "text"],
    left: ["left", "leftColumn", "bodyLeft", "body"], right: ["right", "rightColumn", "bodyRight"],
    picture: ["picture", "image", "media", "body"],
  }[role] || [role];
  for (var i = 0; i < keys.length; i += 1) {
    var box = placeholders[keys[i]];
    if (!box || typeof box !== "object") continue;
    var x = Number(box.x), y = Number(box.y);
    var w = Number(box.w !== undefined ? box.w : box.width);
    var h = Number(box.h !== undefined ? box.h : box.height);
    if ([x, y, w, h].every(function (n) { return isFinite(n); }) && w > 0 && h > 0) {
      return { x: x, y: y, w: w, h: h };
    }
  }
  return null;
}

function siLayoutTheme(state) {
  var theme = { bg: "", accent: "", accentSoft: "", accentText: "", ink: "", muted: "" };
  var T = window.GBIdentityTokens;
  if (T && typeof T.color === "function") {
    theme.accent = T.color("accent") || "";
    theme.accentText = T.color("accent-text") || "";
    theme.accentSoft = T.color("accent-soft") || "";
    theme.bg = T.color("surface") || T.color("paper") || "";
    theme.ink = T.color("ink") || "";
    theme.muted = T.color("muted") || "";
  }
  var flat = null;
  if (state && state.themes) {
    var selected = state.themes[(state.master && state.master.defaultThemeId) || "theme_default"];
    if (!selected && typeof state.master !== "undefined") selected = state.themes.theme_default;
    if (selected && selected.flat && selected.followIdentity !== true) flat = selected.flat;
  }
  if (flat) {
    if (flat["color.accent1"]) theme.accent = flat["color.accent1"];
    if (flat["color.lt1"]) theme.bg = flat["color.lt1"];
    if (flat["color.dk1"]) theme.ink = flat["color.dk1"];
    if (flat["color.dk2"]) theme.muted = flat["color.dk2"];
  }
  return theme;
}

function siLayoutDefinition(layout) {
  var base = SI_LAYOUT_DEFS[layout] || SI_LAYOUT_DEFS.content;
  var def = { layout: base.layout, page: { w: base.page.w, h: base.page.h }, roles: [], theme: null };
  base.roles.forEach(function (role) { def.roles.push(Object.assign({}, role)); });
  var state = siMasterState();
  def.theme = siLayoutTheme(state);
  var master = siMasterLayoutFor(state, layout) || (layout === "two_column" || layout === "image" ? siMasterLayoutFor(state, "content") : null);
  if (master && master.placeholders) {
    def.roles.forEach(function (role) {
      var box = siMasterBox(master.placeholders, role.role);
      if (box) { role.x = box.x; role.y = box.y; role.w = box.w; role.h = box.h; }
    });
    if (layout === "two_column" && !siMasterLayoutFor(state, "two_column")) {
      var body = siMasterBox(master.placeholders, "body");
      if (body) {
        var gap = Math.max(20, Math.round(body.w * 0.04));
        var col = Math.max(1, (body.w - gap) / 2);
        def.roles.forEach(function (role) {
          if (role.role === "left") { role.x = body.x; role.y = body.y; role.w = col; role.h = body.h; }
          if (role.role === "right") { role.x = body.x + col + gap; role.y = body.y; role.w = col; role.h = body.h; }
        });
      }
    }
    if (layout === "image" && !siMasterLayoutFor(state, "image")) {
      var imageBox = siMasterBox(master.placeholders, "body");
      if (imageBox) {
        def.roles.forEach(function (role) {
          if (role.role === "picture") { role.x = imageBox.x; role.y = imageBox.y; role.w = imageBox.w; role.h = imageBox.h; }
        });
      }
    }
  }
  return def;
}

function siStarterItems() {
  return ["layout-content", "layout-title", "layout-blank", "text-body"].map(siFind).filter(Boolean);
}

var SI_TEXT_OPTIONS = [
  { type: "textarea", name: "text", key: "slides-insert-text-label", fallback: "Text", placeholderKey: "slides-insert-text-placeholder", placeholderFallback: "Type text to insert", value: "" },
];
siAdd("text-body", "text", "slides-insert-text-body", "Body text", "text", "paragraph body textbox text box writing", { glyph: "text", w: 360, h: 90, fontSize: 18, options: SI_TEXT_OPTIONS });
siAdd("text-heading", "text", "slides-insert-text-heading", "Heading", "text", "title heading", { glyph: "heading", w: 480, h: 80, fontSize: 32, weight: "bold", options: SI_TEXT_OPTIONS });
siAdd("text-caption", "text", "slides-insert-text-caption", "Caption", "text", "small note", { glyph: "caption", w: 260, h: 60, fontSize: 14, options: SI_TEXT_OPTIONS });
siAdd("text-quote", "text", "slides-insert-text-quote", "Quote", "text", "blockquote citation", { glyph: "quote", w: 420, h: 110, fontSize: 22, style: "italic", options: SI_TEXT_OPTIONS });
siAdd("text-code", "text", "slides-insert-text-code", "Code block", "text", "source monospace", { glyph: "code", w: 420, h: 150, fontSize: 14, mono: true, options: SI_TEXT_OPTIONS });

var SI_IMAGE_OPTIONS = [
  { type: "url", name: "url", key: "slides-insert-url-label", fallback: "Image URL", placeholderKey: "slides-insert-url-placeholder", placeholderFallback: "https://example.com/image.png", value: "" },
  { type: "drive", name: "drivePath", key: "slides-insert-drive-label", fallback: "Drive file path", placeholderKey: "slides-insert-drive-placeholder", placeholderFallback: "/folder/photo.png", value: "" },
  { type: "file", name: "file", key: "slides-insert-file-label", fallback: "Choose an image file", value: "" },
  { type: "text", name: "alt", key: "slides-insert-alt-label", fallback: "Alt text (description)", placeholderKey: "slides-insert-alt-placeholder", placeholderFallback: "Describe the image for screen readers", value: "" },
  { type: "select", name: "fit", key: "slides-insert-fit-label", fallback: "Image fit", value: "contain", choices: [
    ["contain", "slides-insert-fit-contain", "Fit"],
    ["cover", "slides-insert-fit-cover", "Fill"],
    ["crop", "slides-insert-fit-crop", "Crop"],
  ] },
];

// #3810 — a video link is not an image: it asks for a video URL only and is
// stored through the slide media model, so it must not inherit the image
// fields ("Choose an image file", "Image fit").
var SI_VIDEO_OPTIONS = [
  { type: "url", name: "url", key: "slides-insert-video-url-label", fallback: "Video URL", placeholderKey: "slides-insert-video-url-placeholder", placeholderFallback: "https://example.com/video.mp4", value: "" },
  { type: "text", name: "alt", key: "slides-insert-video-description-label", fallback: "Description", placeholderKey: "slides-insert-video-description-placeholder", placeholderFallback: "Describe the video for screen readers", value: "" },
];

siAdd("media-image", "media", "slides-insert-media-url", "Image from URL", "image", "photo picture url", { glyph: "image", w: 420, h: 260, mediaSource: "url", options: SI_IMAGE_OPTIONS });
siAdd("media-drive", "media", "slides-insert-media-drive", "Image from Drive", "image", "drive file storage", { glyph: "folder", w: 420, h: 260, mediaSource: "drive", options: SI_IMAGE_OPTIONS });
siAdd("media-upload", "media", "slides-insert-media-upload", "Upload image", "image", "upload local file", { glyph: "upload", w: 420, h: 260, mediaSource: "file", options: SI_IMAGE_OPTIONS });
siAdd("media-video", "media", "slides-insert-media-video", "Video from URL", "video", "movie mp4 link", { glyph: "video", w: 480, h: 270, mediaSource: "url", options: SI_VIDEO_OPTIONS });

[["rectangle", "slides-insert-shape-rectangle", "Rectangle", "rect square"],
 ["rounded", "slides-insert-shape-rounded", "Rounded rectangle", "rounded corners"],
 ["circle", "slides-insert-shape-circle", "Ellipse", "circle oval"],
 ["triangle", "slides-insert-shape-triangle", "Triangle", "triangle"],
 ["star", "slides-insert-shape-star", "Star", "star"],
 ["arrow", "slides-insert-shape-arrow", "Arrow", "arrow right"],
 ["line", "slides-insert-shape-line", "Line", "line rule"],
 ["diamond", "slides-insert-shape-diamond", "Diamond", "diamond rhombus"],
].forEach(function (s) {
  siAdd("shape-" + s[0], "shapes", s[1], s[2], "shape", s[3], { glyph: s[0], w: 180, h: 110, shapeType: s[0] });
});

[["check", "slides-insert-icon-check", "Check", "check tick ok"],
 ["star", "slides-insert-icon-star", "Star icon", "star favourite"],
 ["heart", "slides-insert-icon-heart", "Heart", "heart like"],
 ["arrow", "slides-insert-icon-arrow", "Arrow right", "arrow next"],
 ["cloud", "slides-insert-icon-cloud", "Cloud", "cloud storage"],
 ["lock", "slides-insert-icon-lock", "Lock", "lock secure"],
 ["mail", "slides-insert-icon-mail", "Mail", "mail email"],
 ["calendar", "slides-insert-icon-calendar", "Calendar", "calendar date"],
 ["user", "slides-insert-icon-user", "User", "user person"],
 ["chart", "slides-insert-icon-chart", "Chart icon", "chart graph"],
 ["folder", "slides-insert-icon-folder", "Folder", "folder files"],
 ["bolt", "slides-insert-icon-bolt", "Bolt", "bolt flash"],
].forEach(function (s) {
  siAdd("icon-" + s[0], "icons", s[1], s[2], "icon", s[3], { glyph: s[0], w: 72, h: 72, fontSize: 44 });
});

[["column", "slides-insert-chart-column", "Column chart", "column columns bar vertical clustered"],
 ["bar", "slides-insert-chart-bar", "Bar chart", "bar horizontal"],
 ["line", "slides-insert-chart-line", "Line chart", "line trend"],
 ["pie", "slides-insert-chart-pie", "Pie chart", "pie circle"],
 ["doughnut", "slides-insert-chart-doughnut", "Doughnut chart", "donut ring"],
 ["area", "slides-insert-chart-area", "Area chart", "area fill"],
].forEach(function (s) {
  siAdd("chart-" + s[0], "charts", s[1], s[2], "chart", s[3], { glyph: s[0], w: 380, h: 260, chartType: s[0] });
});

var SI_TABLE_OPTIONS = [
  { type: "number", name: "rows", key: "slides-insert-rows-label", fallback: "Rows", value: 3, min: 1, max: 20 },
  { type: "number", name: "cols", key: "slides-insert-cols-label", fallback: "Columns", value: 3, min: 1, max: 10 },
];
siAdd("table-grid", "tables", "slides-insert-table-grid", "Table", "table", "grid rows columns", { glyph: "table", w: 420, h: 220, options: SI_TABLE_OPTIONS });

[["flow", "slides-insert-diagram-flow", "Flow chart", "flow process steps"],
 ["timeline", "slides-insert-diagram-timeline", "Timeline", "timeline dates"],
 ["org", "slides-insert-diagram-org", "Org chart", "organisation hierarchy"],
 ["mindmap", "slides-insert-diagram-mindmap", "Mind map", "mindmap branches"],
].forEach(function (s) {
  siAdd("diagram-" + s[0], "diagrams", s[1], s[2], "diagram", s[3], { glyph: s[0], w: 520, h: 260, diagram: s[0] });
});

[["emc", "slides-insert-equation-emc", "Mass–energy", "E = mc^2", "E = m c²"],
 ["quadratic", "slides-insert-equation-quadratic", "Quadratic formula", "x = (-b ± √Δ)/2a", "x = (−b ± √Δ) / 2a"],
 ["pythagoras", "slides-insert-equation-pythagoras", "Pythagoras", "a^2 + b^2 = c^2", "a² + b² = c²"],
 ["sum", "slides-insert-equation-sum", "Summation", "sigma sum", "∑ i = 1…n"],
 ["integral", "slides-insert-equation-integral", "Integral", "integral calculus", "∫ f(x) dx"],
].forEach(function (s) {
  siAdd("equation-" + s[0], "equations", s[1], s[2], "equation", s[3], { glyph: "equation", w: 380, h: 80, fontSize: 26, formula: s[4], formulaKey: s[1] + "-value" });
});

[["slide-number", "slides-insert-field-slide-number", "Slide number", "number page"],
 ["date", "slides-insert-field-date", "Date", "date today"],
 ["author", "slides-insert-field-author", "Author", "author name"],
 ["footer", "slides-insert-field-footer", "Footer", "footer bottom"],
 ["logo", "slides-insert-field-logo", "Logo placeholder", "logo brand"],
].forEach(function (s) {
  siAdd("field-" + s[0], "fields", s[1], s[2], "field", s[3], { glyph: "field", w: 220, h: 50, fontSize: 14, field: s[0], valueKey: s[1] + "-value" });
});

var SI_STORE_RECENT = "slides_insert_recent";
var SI_STORE_FAVORITES = "slides_insert_favorites";

function siReadStore(key) {
  try {
    var raw = window.localStorage.getItem(key);
    var parsed = raw ? JSON.parse(raw) : [];
    return Array.isArray(parsed) ? parsed : [];
  } catch (e) {
    return [];
  }
}

function siWriteStore(key, values) {
  try { window.localStorage.setItem(key, JSON.stringify(values)); } catch (e) {   }
}

function siRecentIds() { return siReadStore(SI_STORE_RECENT); }

function siFavorites() { return siReadStore(SI_STORE_FAVORITES); }

function siRemember(id) {
  var recent = siRecentIds().filter(function (x) { return x !== id; });
  recent.unshift(id);
  siWriteStore(SI_STORE_RECENT, recent.slice(0, 12));
}

function siToggleFavorite(id) {
  var list = siFavorites();
  var at = list.indexOf(id);
  if (at < 0) list.push(id);
  else list.splice(at, 1);
  siWriteStore(SI_STORE_FAVORITES, list);
  return at < 0;
}

function siFind(id) {
  for (var i = 0; i < SI_ITEMS.length; i++) {
    if (SI_ITEMS[i].id === id) return SI_ITEMS[i];
  }
  return null;
}

function siLabel(item) { return siT(item.key, item.fallback); }

function siCategory(category) {
  for (var i = 0; i < SI_CATEGORIES.length; i += 1) {
    if (SI_CATEGORIES[i].id === category) return SI_CATEGORIES[i];
  }
  return null;
}

function siMatches(item, query) {
  if (!query) return true;
  var needle = siNorm(query);
  if (!needle) return true;
  var category = siCategory(item.category);
  var categoryLabel = category ? siT(category.key, category.fallback) : item.category;
  var haystack = [
    siLabel(item), categoryLabel, category ? category.fallback : "", item.category,
    item.id || "",
  ].join(" ");
  if (siNorm(haystack).indexOf(needle) >= 0) return true;
  // Match hidden aliases as words or phrases so "star" does not match "starter".
  var aliases = siNorm([item.keywords || "", item.synonyms || ""].join(" "));
  return (" " + aliases + " ").indexOf(" " + needle + " ") >= 0;
}

// #4196 — a real query searches every content category, not just the rail
// tab that happened to be open when the author started typing.
function siSearchAll(query) {
  if (!query || !siNorm(query)) return [];
  return SI_ITEMS.filter(function (item) {
    return item.category !== "reuse" && siMatches(item, query);
  });
}

function siItemsFor(category, query) {
  if (category === "recent") {
    return siRecentIds().map(siFind).filter(function (x) { return !!x && siMatches(x, query); });
  }
  if (category === "favorites") {
    return siFavorites().map(siFind).filter(function (x) { return !!x && siMatches(x, query); });
  }
  if (category === "reuse") return [];
  return SI_ITEMS.filter(function (item) {
    return item.category === category && siMatches(item, query);
  });
}
