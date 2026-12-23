"use strict";

// #3294 — upload into Drive from the chat Drive picker.
//
// The picker (`chat-drive-picker.js`) owns the target, the auth header and the
// request wrapper; this module only decorates its header with an upload control
// and asks it to re-list the folder afterwards, so an upload lands exactly where
// the person is browsing. The request is the assistant Drive view's
// (`06b_drive_shell.js:262-272`): POST /api/files/write with
// { path, content (base64), scope, bucket? }.
window.GBDriveUpload = window.GBDriveUpload || (function () {
  // Drive caps an upload request body at 100 MB and the payload is base64, so
  // ~75 MB is the real file ceiling: the headroom rule the assistant applies.
  var DRIVE_BODY_MAX = 100 * 1024 * 1024;
  var MAX_UPLOAD_MB = 75;
  var REPORTED_LIMIT = 3;
  var STATUS_CLASS = "gb-drive-upload-status";
  var OVERLAY = ".gb-drive-picker-overlay";
  var TYPED_ERRORS = {
    401: ["chat-drive-upload-error-unauthorized",
      "Your session has expired. Sign in again to upload files."],
    403: ["chat-drive-upload-error-forbidden",
      "You cannot write to this folder. Ask its owner for edit access."],
    413: ["chat-drive-upload-error-too-large",
      "The server refused the file: it is larger than the Drive upload limit."]
  };

  var busy = false;
  var activeBatch = null;
  var observer = null;

  function t(key, fallback, params) {
    if (typeof window.gbT === "function") return window.gbT(key, fallback, params);
    return fallback;
  }

  // The picker owns the target (scope/bucket/path), the auth header and the
  // request wrapper, so an upload lands exactly where the person is browsing —
  // including the assistant's user-scope picker. It only exists while an
  // overlay is open, which is the precondition of every caller here.
  function picker() {
    return window.GBDrivePicker || null;
  }

  function injectStyles() {
    if (document.getElementById("gb-drive-upload-styles")) return;
    var style = document.createElement("style");
    style.id = "gb-drive-upload-styles";
    style.textContent =
      ".gb-drive-upload-btn{flex:none;margin-inline-end:6px;padding:4px 10px;border:1px solid var(--id-line);border-radius:var(--id-radius-sm);background:var(--id-accent-soft);color:var(--id-accent-text);font:inherit;font-size:var(--id-text-xs);font-weight:600;cursor:pointer}" +
      ".gb-drive-upload-btn:hover:not(:disabled){background:var(--id-accent-glow)}" +
      ".gb-drive-upload-btn:disabled{opacity:.5;cursor:default}" +
      ".gb-drive-upload-btn:focus-visible{outline:none;box-shadow:var(--id-focus)}" +
      ".gb-drive-upload-track{height:3px;margin:0 14px;border-radius:var(--id-radius-pill);background:var(--id-fill);overflow:hidden}" +
      ".gb-drive-upload-fill{display:block;height:100%;width:0;border-radius:inherit;background:var(--id-accent);transition:width var(--id-dur-fast) var(--id-ease)}" +
      "." + STATUS_CLASS + "{padding:6px 14px;font-size:var(--id-text-xs);color:var(--id-text-secondary)}" +
      "." + STATUS_CLASS + ".is-error{color:var(--id-danger-text)}";
    (document.head || document.body).appendChild(style);
  }

  function overlay() {
    return document.querySelector(OVERLAY);
  }

  function announce(message, failed) {
    var root = overlay();
    var el = root ? root.querySelector("." + STATUS_CLASS) : null;
    if (!el) return;
    el.textContent = message || "";
    el.hidden = !message;
    el.classList.toggle("is-error", !!failed);
  }

  function track(percent, visible) {
    var root = overlay();
    var el = root ? root.querySelector(".gb-drive-upload-track") : null;
    var fill = el ? el.querySelector(".gb-drive-upload-fill") : null;
    if (!el || !fill) return;
    el.hidden = !visible;
    fill.style.width = Math.max(0, Math.min(100, percent)) + "%";
  }

  function setBusy(on) {
    busy = !!on;
    var root = overlay();
    var list = root ? root.querySelector(".gb-drive-picker-list") : null;
    if (list) list.setAttribute("aria-busy", on ? "true" : "false");
    var button = root ? root.querySelector(".gb-drive-upload-btn") : null;
    if (button) button.disabled = !!on;
  }

  // Folder shown by the picker, straight from its state — never reconstructed
  // from breadcrumb text, which is localized and could not round-trip a name.
  // Frozen once at the start of an upload: closing the picker mid-transfer must
  // not move the remaining files to another scope.
  function target() {
    var api = picker();
    var state = (api && typeof api.state === "function" ? api.state() : null) || {};
    return {
      path: state.path || "",
      scope: state.scope || "bot",
      bucket: state.bucket || "",
      generation: state.generation,
      root: overlay()
    };
  }

  function sameFolder(folder) {
    var now = target();
    return !!folder && !!folder.root && folder.root === now.root &&
      folder.generation === now.generation && folder.scope === now.scope &&
      folder.bucket === now.bucket && folder.path === now.path;
  }

  function refresh() {
    var api = picker();
    if (!api || typeof api.reload !== "function") return;
    if (!overlay()) return;
    api.reload();
  }

  function humanSize(bytes) {
    var n = Number(bytes) || 0;
    if (n < 1024) return n + " B";
    if (n < 1024 * 1024) return Math.round(n / 1024) + " KB";
    return (n / (1024 * 1024)).toFixed(1) + " MB";
  }

  // Base64 inflates by 4/3 and the request also carries the JSON envelope and
  // the path, so the real ceiling is lower than the file size suggests.
  function overLimit(file, folder) {
    var path = (folder ? folder + "/" : "") + file.name;
    return Math.ceil(file.size / 3) * 4 + path.length * 4 + 1024 > DRIVE_BODY_MAX;
  }

  function userError(message) {
    var error = new Error(message);
    error.userMessage = message;
    return error;
  }

  function readBase64(file) {
    return new Promise(function (resolve, reject) {
      var reader = new FileReader();
      reader.onload = function () {
        var result = reader.result || "";
        var comma = result.indexOf(",");
        resolve(comma >= 0 ? result.substring(comma + 1) : result);
      };
      reader.onerror = function () {
        reject(userError(t("chat-drive-upload-error-read",
          "This computer could not read the file.")));
      };
      reader.readAsDataURL(file);
    });
  }

  // 401/403/413 must read differently, so the status picks the sentence. Only a
  // 400 shows the server text: the upload gate localizes a catalogue message
  // there, while 5xx bodies carry internal detail that must not ship.
  function reasonFor(status, body) {
    var typed = TYPED_ERRORS[status];
    if (typed) return t(typed[0], typed[1]);
    var detail = body && (body.message || body.error) ? String(body.message || body.error) : "";
    if (status === 400 && detail) {
      return t("chat-drive-upload-error-rejected", "The server refused the file: { $detail }",
        { detail: detail });
    }
    return t("chat-drive-upload-error-server",
      "The server could not save the file. Try again in a moment.");
  }

  // The wire body the assistant Drive view sends (#3294): the picker's own
  // scope and bucket, the folder it shows, the base64 payload.
  function bodyFor(file, folder, content) {
    var body = {
      path: folder.path ? folder.path + "/" + file.name : file.name,
      content: content,
      scope: folder.scope
    };
    if (folder.bucket) body.bucket = folder.bucket;
    return body;
  }

  function post(file, folder) {
    var api = picker();
    if (!api || typeof api.write !== "function") {
      return Promise.reject(userError(t("chat-drive-upload-error-server",
        "The server could not save the file. Try again in a moment.")));
    }
    return readBase64(file).then(function (content) {
      if (!sameFolder(folder) || activeBatch !== folder) throw new Error("Drive folder changed");
      return api.write(bodyFor(file, folder, content));
    }).catch(function (error) {
      if (error && error.userMessage) throw error;
      throw userError(t("chat-drive-upload-error-network",
        "Could not reach the server. Check the connection and try again."));
    }).then(function (response) {
      if (response.ok) return response;
      return response.json().catch(function () { return null; }).then(function (body) {
        throw userError(reasonFor(response.status, body));
      });
    });
  }

  function progressText(current, total, name) {
    return t("chat-drive-upload-progress", "Uploading { $done } of { $total }: { $name }",
      { done: current, total: total, name: name });
  }

  function outcome(done, total, failures) {
    if (!failures.length) {
      return t("chat-drive-upload-done", "Uploaded { $count } file(s) to Drive.",
        { count: done });
    }
    var head = done > 0
      ? t("chat-drive-upload-partial", "{ $done } of { $total } uploaded. Not uploaded:",
        { done: done, total: total })
      : t("chat-drive-upload-failed", "Could not upload { $count } file(s):", { count: total });
    var shown = failures.slice(0, REPORTED_LIMIT).map(function (failure) {
      return failure.name + " \u2014 " + failure.reason;
    });
    if (failures.length > REPORTED_LIMIT) shown.push("+" + (failures.length - REPORTED_LIMIT));
    return head + " " + shown.join("; ");
  }

  function start(files, selection) {
    if (!files || !files.length || (busy && sameFolder(activeBatch))) return;
    var folder = selection || target();
    if (!sameFolder(folder)) return;
    activeBatch = folder;
    function current() {
      if (activeBatch !== folder) return false;
      if (sameFolder(folder)) return true;
      activeBatch = null;
      setBusy(false);
      track(0, false);
      announce("", false);
      return false;
    }
    var accepted = [];
    var failures = [];
    Array.prototype.forEach.call(files, function (file) {
      if (!overLimit(file, folder.path)) {
        accepted.push(file);
        return;
      }
      failures.push({
        name: file.name,
        reason: t("chat-drive-upload-rejected",
          "{ $name } is { $size }; the Drive limit is { $max } MB per file.",
          { name: file.name, size: humanSize(file.size), max: MAX_UPLOAD_MB })
      });
    });

    var total = files.length;
    var done = 0;
    var index = 0;
    setBusy(true);
    injectStyles();
    if (accepted.length) track(0, true);

    function finish() {
      if (!current()) return;
      activeBatch = null;
      track(0, false);
      announce(outcome(done, total, failures), failures.length > 0);
      setBusy(false);
      if (done > 0) refresh();
    }

    function next() {
      if (!current()) return;
      if (index >= accepted.length) {
        finish();
        return;
      }
      var file = accepted[index];
      announce(progressText(index + 1, accepted.length, file.name), false);
      track((index / accepted.length) * 100, true);
      post(file, folder).then(function () {
        if (!current()) return;
        done++;
        index++;
        track((index / accepted.length) * 100, true);
        next();
      }, function (error) {
        if (!current()) return;
        failures.push({
          name: file.name,
          reason: (error && error.userMessage) || t("chat-drive-upload-error-server",
            "The server could not save the file. Try again in a moment.")
        });
        index++;
        next();
      });
    }

    if (accepted.length) next();
    else finish();
  }

  function decorate() {
    var root = overlay();
    var head = root ? root.querySelector(".gb-drive-picker-head") : null;
    if (!head) return;
    // A picker that cannot say where it points (an older cached copy) must not
    // get an upload control: placing a file in the wrong scope is worse than
    // showing no control until the shell reloads it.
    var api = picker();
    if (!api || typeof api.write !== "function" || typeof api.state !== "function") return;
    injectStyles();

    if (!head.querySelector(".gb-drive-upload-btn")) {
      var button = document.createElement("button");
      button.type = "button";
      button.className = "gb-drive-upload-btn";
      button.textContent = t("chat-drive-upload", "Upload");
      button.setAttribute("aria-label", t("chat-drive-upload", "Upload"));

      var input = document.createElement("input");
      input.type = "file";
      input.multiple = true;
      input.hidden = true;
      input.tabIndex = -1;
      input.setAttribute("aria-hidden", "true");
      var selection = null;
      input.addEventListener("change", function () {
        var files = input.files ? Array.prototype.slice.call(input.files) : [];
        input.value = "";
        if (sameFolder(selection)) start(files, selection);
        selection = null;
      });
      button.addEventListener("click", function () {
        selection = target();
        input.click();
      });

      var close = head.querySelector(".gb-drive-picker-close");
      head.insertBefore(input, close);
      head.insertBefore(button, input);
    }

    var crumb = root.querySelector(".gb-drive-picker-crumb");
    var status = root.querySelector("." + STATUS_CLASS);
    if (!status) {
      status = document.createElement("div");
      status.className = STATUS_CLASS;
      status.setAttribute("role", "status");
      status.setAttribute("aria-live", "polite");
      status.setAttribute("aria-atomic", "true");
      status.hidden = true;
      if (crumb && crumb.parentNode) crumb.parentNode.insertBefore(status, crumb.nextSibling);
    }

    if (!root.querySelector(".gb-drive-upload-track")) {
      var bar = document.createElement("div");
      bar.className = "gb-drive-upload-track";
      bar.hidden = true;
      bar.setAttribute("aria-hidden", "true");
      var fill = document.createElement("span");
      fill.className = "gb-drive-upload-fill";
      bar.appendChild(fill);
      if (status.parentNode) status.parentNode.insertBefore(bar, status.nextSibling);
    }

    if (!sameFolder(activeBatch)) activeBatch = null;
    setBusy(!!activeBatch);
  }

  // The picker is built on demand, so its overlay only exists after the user
  // opens it. Watching for that node keeps chat streaming out of this path.
  function addsPicker(record) {
    var nodes = record.addedNodes || [];
    for (var i = 0; i < nodes.length; i++) {
      var node = nodes[i];
      if (!node || node.nodeType !== 1) continue;
      if (node.classList && node.classList.contains("gb-drive-picker-overlay")) return true;
      if (node.querySelector && node.querySelector(OVERLAY)) return true;
    }
    return false;
  }

  function logError(error) {
    var label = "chat-drive-upload:decorate";
    if (typeof window.gbLogError === "function") window.gbLogError(error, label);
    else if (window.console && console.error) console.error(label, error);
  }

  function mount() {
    try {
      injectStyles();
      if (!observer && typeof MutationObserver === "function") {
        observer = new MutationObserver(function (records) {
          for (var i = 0; i < records.length; i++) {
            if (!addsPicker(records[i])) continue;
            try { decorate(); } catch (error) { logError(error); }
            return;
          }
        });
        observer.observe(document.body, { childList: true, subtree: true });
      }
      decorate();
    } catch (error) {
      logError(error);
    }
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", mount);
  } else {
    mount();
  }
  document.addEventListener("gb-chat-ready", mount);

  return { mount: mount, refresh: refresh, target: target, upload: start };
})();
