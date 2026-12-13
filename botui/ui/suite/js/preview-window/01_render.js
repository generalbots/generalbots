

(function (window, document) {
  "use strict";
  var N = (document.__gb_mod_preview_window = {});
  var POLL_MS = 3000;
  var STABLE_CYCLES = 3;
  var MAX_POLLS = 200;  

  var state = {
    conversation: "",
    path: "",
    timer: null,
    polls: 0,
    signature: "",
    stable: 0,
    objectUrl: null,
    bound: false,
    files: [],
    index: -1,
    generation: 0,
    zoom: 1,
    fit: true,
    closed: false,
  };

  function byId(id) {
    return document.getElementById(id);
  }

  function label(key, fallback) {
    try {
      return window.gbT ? window.gbT(key, fallback) : fallback;
    } catch (e) {
      return fallback;
    }
  }

  function siblingPaths(list) {
    if (typeof list === "string") list = list.split(",");
    var seen = {};
    var out = [];
    (Array.isArray(list) ? list : []).forEach(function (entry) {
      var path = typeof entry === "string" ? entry : (entry && (entry.path || entry.file));
      if (!path || seen[path]) return;
      seen[path] = true;
      out.push(path);
    });
    return out;
  }

  function conversationMatches(node, conversation) {
    if (!conversation) return true;
    var own = node && node.getAttribute ? (node.getAttribute("data-conversation-id") || "") : "";
    return !own || own === conversation;
  }

  function cardIsVisible(node) {
    if (!node) return false;
    if (node.hidden) return false;
    var style = node.style || {};
    if (style.display === "none" || style.visibility === "hidden") return false;
    if (typeof node.getBoundingClientRect === "function") {
      var rect = node.getBoundingClientRect();
      if (rect && (rect.width <= 0 || rect.height <= 0)) return false;
    }
    return true;
  }

  function attachmentCard(path, conversation) {
    if (!path || typeof document.querySelectorAll !== "function") return null;
    var nodes = document.querySelectorAll(
      "#messages .gb-attachment[data-path], .chat-pane-messages .gb-attachment[data-path]"
    );
    var fallback = null;
    for (var i = 0; i < nodes.length; i += 1) {
      var node = nodes[i];
      if ((node.getAttribute("data-path") || "") !== path) continue;
      if (!conversationMatches(node, conversation)) continue;
      if (!fallback) fallback = node;
      if (cardIsVisible(node)) return node;
    }
    return fallback;
  }

  function closestOf(node, selector) {
    return node && typeof node.closest === "function" ? node.closest(selector) : null;
  }

  /* The list belongs to the host selection that opened Preview: its output
   * folder when the card has one, else its message, else the chat pane. */
  function attachmentScope(path, conversation) {
    var card = attachmentCard(path, conversation);
    if (card) {
      var scope =
        closestOf(card, ".gb-attachment-folder") ||
        closestOf(card, ".gb-attachments") ||
        closestOf(card, ".message") ||
        closestOf(card, ".chat-pane-messages");
      if (scope) return scope;
    }
    return document.getElementById ? document.getElementById("messages") : null;
  }

  function pathsIn(scope, conversation) {
    if (!scope || typeof scope.querySelectorAll !== "function") return [];
    var nodes = scope.querySelectorAll(".gb-attachment[data-path]");
    var entries = [];
    for (var i = 0; i < nodes.length; i += 1) {
      if (!conversationMatches(nodes[i], conversation)) continue;
      entries.push(nodes[i].getAttribute("data-path") || "");
    }
    return siblingPaths(entries);
  }

  function discoverSiblings(currentPath, conversation) {
    var scoped = pathsIn(attachmentScope(currentPath, conversation), conversation);
    if (scoped.length) return scoped;
    if (currentPath) return [currentPath];
    return [];
  }

  function focusAttachment(path, conversation) {
    var card = attachmentCard(path, conversation);
    if (!card) return false;
    var target = (card.querySelector && card.querySelector(".gb-attachment-name")) || card;
    if (!target || typeof target.focus !== "function") return false;
    if (!target.hasAttribute || !target.hasAttribute("tabindex")) {
      if (target.setAttribute) target.setAttribute("tabindex", "-1");
    }
    try {
      target.focus({ preventScroll: true });
    } catch (e) {
      target.focus();
    }
    return true;
  }

  function focusPreview(root) {
    if (!root || typeof root.focus !== "function") return;
    if (root.setAttribute && (!root.hasAttribute || !root.hasAttribute("tabindex"))) {
      root.setAttribute("tabindex", "-1");
    }
    try {
      root.focus({ preventScroll: true });
    } catch (e) {
      root.focus();
    }
  }

  function previewOwnsFocus(root, active) {
    if (root && (root === active || (root.contains && root.contains(active)))) return true;
    var wm = window.WindowManager;
    return !!(wm && String(wm.activeWindowId || "").indexOf("preview") === 0);
  }

  function applyView() {
    var body = byId("gbPreviewBody");
    if (!body) return;
    var image = body.querySelector(".gb-preview-image");
    var zoomLabel = byId("gbPreviewZoom");
    var fitBtn = byId("gbPreviewFit");
    if (zoomLabel) zoomLabel.textContent = Math.round(state.zoom * 100) + "%";
    if (fitBtn) fitBtn.setAttribute("aria-pressed", state.fit ? "true" : "false");
    if (!image) return;
    if (state.fit) {
      image.style.width = "";
      image.style.height = "";
      image.style.maxWidth = "100%";
      image.style.maxHeight = "100%";
      image.style.transform = "";
      return;
    }
    image.style.maxWidth = "none";
    image.style.maxHeight = "none";
    image.style.transform = "scale(" + state.zoom + ")";
    image.style.transformOrigin = "top left";
  }

  function setZoom(next, fit) {
    state.fit = !!fit;
    state.zoom = Math.max(0.25, Math.min(4, next));
    applyView();
  }

  function token() {
    try {
      if (window.getGBAccessToken) {
        var t = window.getGBAccessToken();
        if (t) return t;
      }
      return (
        localStorage.getItem("gb-access-token") ||
        sessionStorage.getItem("gb-access-token") ||
        localStorage.getItem("management_token") ||
        ""
      );
    } catch (e) {
      return "";
    }
  }

  function fileUrl(conversation, path) {
    return (
      "/api/agent/vm/file?conversation_id=" +
      encodeURIComponent(conversation) +
      "&path=" +
      encodeURIComponent(path) +
      "&raw=1"
    );
  }

  function mimeOf(path) {
    var ext = String(path || "").split(".").pop().toLowerCase();
    return (
      {
        pdf: "application/pdf",
        png: "image/png",
        jpg: "image/jpeg",
        jpeg: "image/jpeg",
        gif: "image/gif",
        webp: "image/webp",
        svg: "image/svg+xml",
        bmp: "image/bmp",
        ico: "image/x-icon",
        avif: "image/avif",
        tif: "image/tiff",
        tiff: "image/tiff",
        html: "text/html",
        htm: "text/html",
        csv: "text/csv",
        tsv: "text/tab-separated-values",
        json: "application/json",
        txt: "text/plain",
        log: "text/plain",
        md: "text/markdown",
        markdown: "text/markdown",
        xml: "text/xml",
        yaml: "text/yaml",
        yml: "text/yaml",
        py: "text/plain",
        js: "text/plain",
        sh: "text/plain",
        mp4: "video/mp4",
        webm: "video/webm",
        mov: "video/quicktime",
        mp3: "audio/mpeg",
        wav: "audio/wav",
        ogg: "audio/ogg",
        m4a: "audio/mp4",
        zip: "application/zip",
        xlsx: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        xls: "application/vnd.ms-excel",
        docx: "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        doc: "application/msword",
        pptx: "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        ppt: "application/vnd.ms-powerpoint",
      }[ext] || "application/octet-stream"
    );
  }

  function status(text, kind) {
    var el = byId("gbPreviewStatus");
    if (!el) return;
    el.textContent = text || "";
    el.className = "gb-preview-status" + (kind ? " " + kind : "");
  }

  function revoke() {
    if (state.objectUrl) {
      try {
        URL.revokeObjectURL(state.objectUrl);
      } catch (e) {
      }
      state.objectUrl = null;
    }
  }

  function authHeaders(base) {
    var headers = Object.assign({}, base || {});
    var t = token();
    if (t) headers.Authorization = "Bearer " + t;
    return headers;
  }

  function fetchPreviewFile(conversation, path) {
    return fetch(fileUrl(conversation, path), {
      headers: authHeaders(),
      credentials: "same-origin",
    }).then(function (res) {
      if (!res.ok) throw new Error("HTTP " + res.status);
      return res.arrayBuffer().then(function (buffer) {
        return new Uint8Array(buffer);
      });
    });
  }

  function textPreview(bytes, mime) {
    var limit = 256 * 1024;
    var slice = bytes.length > limit ? bytes.slice(0, limit) : bytes;
    var text = new TextDecoder("utf-8", { fatal: false }).decode(slice).replace(/\u0000/g, "");
    var suffix = bytes.length > limit ? "\n\n… (truncated)" : "";
    if (mime === "text/csv") return csvPreview(text);
    var pre = document.createElement("pre");
    pre.className = "gb-preview-text";
    pre.textContent = text + suffix;
    return pre;
  }

  function csvPreview(text) {
    var rows = text.split(/\r?\n/).filter(function (line, i) {
      return i < 500 && line.length > 0;
    });
    var table = document.createElement("table");
    table.className = "gb-preview-table";
    rows.forEach(function (line, index) {
      var tr = document.createElement("tr");
      line.split(",").forEach(function (cell) {
        var node = document.createElement(index === 0 ? "th" : "td");
        node.textContent = cell.replace(/^"|"$/g, "");
        tr.appendChild(node);
      });
      table.appendChild(tr);
    });
    return table;
  }

  function render(bytes, mime) {
    var body = byId("gbPreviewBody");
    if (!body) return;
    revoke();
    body.innerHTML = "";

    if (mime === "text/html") {
      var html = new TextDecoder("utf-8", { fatal: false }).decode(bytes);
      var frame = document.createElement("iframe");
      frame.className = "gb-preview-frame";
      frame.setAttribute("sandbox", "allow-scripts allow-forms allow-popups allow-modals");
      frame.srcdoc = html;
      body.appendChild(frame);
      return;
    }

    var blob = new Blob([bytes], { type: mime });
    state.objectUrl = URL.createObjectURL(blob);

    if (mime.indexOf("image/") === 0) {
      var img = document.createElement("img");
      img.className = "gb-preview-image";
      img.alt = state.path;
      img.src = state.objectUrl;
      body.appendChild(img);
      applyView();
      return;
    }
    if (mime === "application/pdf") {
      var pdf = document.createElement("iframe");
      pdf.className = "gb-preview-frame";
      pdf.src = state.objectUrl;
      body.appendChild(pdf);
      return;
    }
    if (mime === "video/mp4") {
      var video = document.createElement("video");
      video.className = "gb-preview-media";
      video.controls = true;
      video.src = state.objectUrl;
      body.appendChild(video);
      return;
    }
    if (mime.indexOf("audio/") === 0) {
      var audio = document.createElement("audio");
      audio.className = "gb-preview-media";
      audio.controls = true;
      audio.src = state.objectUrl;
      body.appendChild(audio);
      return;
    }
    if (
      mime.indexOf("text/") === 0 ||
      mime === "application/json" ||
      mime === "text/markdown"
    ) {
      body.appendChild(textPreview(bytes, mime));
      return;
    }

    var card = document.createElement("div");
    card.className = "gb-preview-filecard";
    var icon = document.createElement("div");
    icon.className = "gb-preview-fileicon";
    icon.textContent = String(state.path || "").split(".").pop().toUpperCase();
    var meta = document.createElement("div");
    meta.className = "gb-preview-filemeta";
    var name = document.createElement("div");
    name.className = "gb-preview-filename";
    name.textContent = String(state.path || "").split("/").pop();
    var size = document.createElement("div");
    size.className = "gb-preview-filesize";
    size.textContent = (bytes.length / 1024).toFixed(1) + " KB";
    var note = document.createElement("div");
    note.className = "gb-preview-filenote";
    note.setAttribute("role", "status");
    note.setAttribute("aria-live", "polite");
    note.textContent = label(
      "preview-fallback-open-after-download",
      "Preview is not available for this type; download or open in an app."
    );
    var button = document.createElement("button");
    button.type = "button";
    button.className = "gb-preview-btn";
    button.textContent = label("action-download", "Download");
    button.onclick = function () {
      var downloadUrl = fileUrl(state.conversation, state.path);
      var downloadName = String(state.path).split("/").pop() || "file";
      if (window.GBShared && typeof window.GBShared.download === "function") {
        window.GBShared.download(downloadUrl, downloadName);
        return;
      }
      fetchPreviewFile(state.conversation, state.path).then(function (bytes) {
        var blob = new Blob([bytes], { type: mimeOf(state.path) });
        var blobUrl = URL.createObjectURL(blob);
        var link = document.createElement("a");
        link.href = blobUrl;
        link.download = downloadName;
        document.body.appendChild(link);
        link.click();
        link.remove();
        setTimeout(function () { URL.revokeObjectURL(blobUrl); }, 15000);
      }).catch(function (err) {
        status("Download failed: " + err.message, "error");
      });
    };
    meta.appendChild(name);
    meta.appendChild(size);
    meta.appendChild(note);
    card.appendChild(icon);
    card.appendChild(meta);
    card.appendChild(button);
    if (typeof window.vmOpenAttachment === "function") {
      var openButton = document.createElement("button");
      openButton.type = "button";
      openButton.className = "gb-preview-btn";
      openButton.textContent = label("preview-open-in-app", "Open in app");
      openButton.onclick = function () {
        if (window.GBPreview && typeof window.GBPreview.openInApp === "function") {
          window.GBPreview.openInApp();
        }
      };
      card.appendChild(openButton);
    }
    body.appendChild(card);
  }

  function signatureOf(bytes) {
    var step = Math.max(1, Math.floor(bytes.length / 512));
    var sum = 0;
    for (var i = 0; i < bytes.length; i += step) sum = (sum + bytes[i] * (i + 1)) % 2147483647;
    return bytes.length + ":" + sum;
  }


  N.POLL_MS = POLL_MS;
  N.STABLE_CYCLES = STABLE_CYCLES;
  N.MAX_POLLS = MAX_POLLS;
  N.state = state;
  N.byId = byId;
  N.token = token;
  N.authHeaders = authHeaders;
  N.fetchPreviewFile = fetchPreviewFile;
  N.fileUrl = fileUrl;
  N.mimeOf = mimeOf;
  N.status = status;
  N.revoke = revoke;
  N.textPreview = textPreview;
  N.csvPreview = csvPreview;
  N.render = render;
  N.signatureOf = signatureOf;
  N.siblingPaths = siblingPaths;
  N.attachmentCard = attachmentCard;
  N.attachmentScope = attachmentScope;
  N.pathsIn = pathsIn;
  N.discoverSiblings = discoverSiblings;
  N.focusAttachment = focusAttachment;
  N.focusPreview = focusPreview;
  N.previewOwnsFocus = previewOwnsFocus;
  N.applyView = applyView;
  N.setZoom = setZoom;
})(window, document);
