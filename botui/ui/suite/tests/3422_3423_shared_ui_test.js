"use strict";
/*
 * #3422 / #3423 — shared dialog and announcement regression harness.
 * Runs against the shipped modules (js/gb-modal.js, js/gb-toasts.js) through
 * the tiny DOM shim in shared_ui_harness.js.
 *
 * Run: node botui/ui/suite/tests/3422_3423_shared_ui_test.js
 */
var fs = require("fs");
var path = require("path");
var h = require("./shared_ui_harness");
var test = h.test;
var assert = h.assert;
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;
var load = h.load;
var flush = h.flush;

test("all ten locales carry the shared dialog/toast/taskbar keys", function () {
  var locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
  var required = {
    "ui-navigation.ftl": ["taskbar-close-all", "taskbar-close-all-label"],
    "ui-shell.ftl": ["window-unsaved", "close-all-title", "close-all-unsaved-message",
      "close-all-accept", "close-all-cancel", "close-all-incomplete-title",
      "close-all-incomplete-message", "toast-repeated"],
    "desktop.ftl": ["modal-accept", "modal-cancel"],
    "sheet-reporting.ftl": ["sheet-named-range-prompt"],
    "docs-nav.ftl": ["docs-link-url-prompt"],
  };
  locales.forEach(function (locale) {
    Object.keys(required).forEach(function (file) {
      var text = fs.readFileSync(path.resolve(__dirname, "../../../../botlib/locales", locale, file), "utf8");
      required[file].forEach(function (key) {
        assert(new RegExp("^" + key + "\\s*=", "m").test(text), locale + " " + file + " " + key);
      });
    });
  });
});

function loadModal() {
  var doc = makeDocument();
  var sandbox = makeSandbox(doc);
  load("js/gb-modal.js", sandbox);
  return { doc: doc, sandbox: sandbox, modal: sandbox.context.GBModal };
}

function lastBackdrop(doc) {
  return doc.body.children[doc.body.children.length - 1];
}

function lastKeydown(doc) {
  var handlers = doc._listeners.keydown || [];
  return handlers[handlers.length - 1];
}

function press(doc, target, key, shiftKey) {
  var handler = lastKeydown(doc);
  assert(typeof handler === "function", "a dialog keydown handler is installed");
  handler({
    key: key,
    target: target,
    shiftKey: !!shiftKey,
    preventDefault: function () {},
    stopPropagation: function () {},
  });
}

test("GBModal.confirm accepts with Enter and restores focus without native confirm", function () {
  var loaded = loadModal();
  var previous = loaded.doc.createElement("button");
  previous.focus();
  var callbacks = [];
  var promise = loaded.modal.confirm("Delete this row?", {
    title: "Confirm",
    onYes: function () { callbacks.push("yes"); },
    onNo: function () { callbacks.push("no"); },
  });
  assert(typeof promise.then === "function", "confirm returns a promise");
  var backdrop = lastBackdrop(loaded.doc);
  assert(backdrop.innerHTML.indexOf("data-gb-modal-cancel") < backdrop.innerHTML.indexOf("data-gb-modal-accept"), "cancel before accept");
  var root = backdrop.querySelector(".gb-modal");
  press(loaded.doc, root, "Enter");
  return promise.then(function (result) {
    assert(result === true, "resolved true");
    assert(callbacks.join(",") === "yes", "onYes once");
    assert(previous._focused === true && loaded.doc.activeElement === previous, "focus restored");
    assert(loaded.sandbox.raw._nativeConfirm === 0, "no native confirm");
  });
});

test("GBModal.confirm cancels on Escape and via the cancel button", function () {
  var loaded = loadModal();
  var previous = loaded.doc.createElement("button");
  previous.focus();
  var first = loaded.modal.confirm("First?");
  var root = lastBackdrop(loaded.doc).querySelector(".gb-modal");
  press(loaded.doc, root, "Escape");
  return first.then(function (result) {
    assert(result === false, "Escape returns false");
    assert(previous._focused === true, "focus returns after Escape");
    var second = loaded.modal.confirm("Second?");
    var next = lastBackdrop(loaded.doc);
    next.querySelector("[data-gb-modal-cancel]").click();
    return second.then(function (value) { assert(value === false, "cancel button returns false"); });
  });
});

test("confirm and prompt share the same focus trap", function () {
  var loaded = loadModal();
  var confirmCall = loaded.modal.confirm("Trap?");
  var backdrop = lastBackdrop(loaded.doc);
  var root = backdrop.querySelector(".gb-modal");
  var accept = backdrop.querySelector("[data-gb-modal-accept]");
  var cancel = backdrop.querySelector("[data-gb-modal-cancel]");
  press(loaded.doc, accept, "Tab");
  assert(loaded.doc.activeElement === cancel, "confirm Tab from accept wraps to cancel");
  press(loaded.doc, cancel, "Tab", true);
  assert(loaded.doc.activeElement === accept, "confirm Shift+Tab from cancel wraps to accept");
  press(loaded.doc, root, "Escape");
  return confirmCall.then(function (result) {
    assert(result === false, "confirm escaped");
    var promptCall = loaded.modal.prompt("Name?", { defaultValue: "range1" });
    var promptBackdrop = lastBackdrop(loaded.doc);
    var promptRoot = promptBackdrop.querySelector(".gb-modal");
    var input = promptBackdrop.querySelector("[data-gb-modal-input]");
    var promptAccept = promptBackdrop.querySelector("[data-gb-modal-accept]");
    var promptCancel = promptBackdrop.querySelector("[data-gb-modal-cancel]");
    assert(loaded.doc.activeElement === input, "prompt focuses its input");
    press(loaded.doc, promptAccept, "Tab");
    assert(loaded.doc.activeElement === promptCancel, "prompt Tab from accept wraps to cancel");
    press(loaded.doc, promptCancel, "Tab", true);
    assert(loaded.doc.activeElement === promptAccept, "prompt Shift+Tab from cancel wraps to accept");
    input.value = "  typed value  ";
    input._listeners.keydown[0]({ key: "Enter", preventDefault: function () {} });
    return promptCall.then(function (value) {
      assert(value === "typed value", "prompt Enter returns the trimmed string");
      assert(promptRoot.getAttribute("aria-busy") === "true", "prompt was busy while settling");
    });
  });
});

test("pending state disables both actions before the dialog leaves the DOM", function () {
  var loaded = loadModal();
  var yes = 0;
  var no = 0;
  var snapshots = [];
  var body = loaded.doc.body;
  var removeChild = body.removeChild;
  body.removeChild = function (child) {
    var accept = child.querySelector("[data-gb-modal-accept]");
    var cancel = child.querySelector("[data-gb-modal-cancel]");
    var root = child.querySelector(".gb-modal");
    snapshots.push({ accept: accept.disabled, cancel: cancel.disabled, busy: root.getAttribute("aria-busy") });
    return removeChild.call(body, child);
  };
  var promise = loaded.modal.confirm("Submit once?", {
    onYes: function () { yes += 1; },
    onNo: function () { no += 1; },
  });
  var backdrop = lastBackdrop(loaded.doc);
  var accept = backdrop.querySelector("[data-gb-modal-accept]");
  var cancel = backdrop.querySelector("[data-gb-modal-cancel]");
  var root = backdrop.querySelector(".gb-modal");
  var keydown = lastKeydown(loaded.doc);
  accept.click();
  accept.click();
  cancel.click();
  keydown({ key: "Enter", target: root, preventDefault: function () {}, stopPropagation: function () {} });
  return promise.then(function (result) {
    assert(result === true, "only the first submit resolves");
    assert(yes === 1 && no === 0, "callbacks fire exactly once");
    assert(snapshots.length === 1, "dialog removed once");
    assert(snapshots[0].accept === true && snapshots[0].cancel === true, "both actions disabled while pending");
    assert(snapshots[0].busy === "true", "dialog reports aria-busy while pending");
    assert(loaded.modal.isOpen() === false, "no dialog stays open");
  });
});

test("GBModal.prompt returns the trimmed value, default value and legacy callback", function () {
  var loaded = loadModal();
  var seen = null;
  var promise = loaded.modal.prompt("Name this range:", { defaultValue: "range1", onOk: function (value) { seen = value; } });
  var backdrop = lastBackdrop(loaded.doc);
  assert(backdrop.innerHTML.indexOf('value="range1"') >= 0, "default value rendered");
  backdrop.querySelector("[data-gb-modal-input]").value = "  typed value  ";
  backdrop.querySelector("[data-gb-modal-accept]").click();
  return promise.then(function (value) {
    assert(value === "typed value", "trimmed value returned");
    assert(seen === "typed value", "legacy onOk callback fired");
    assert(loaded.sandbox.raw._nativePrompt === 0, "no native prompt");
  });
});

test("GBModal.prompt cancels with null and whitespace cannot be submitted", function () {
  var loaded = loadModal();
  var cancelled = loaded.modal.prompt("Cancel me:");
  var backdrop = lastBackdrop(loaded.doc);
  press(loaded.doc, backdrop.querySelector(".gb-modal"), "Escape");
  return cancelled.then(function (value) {
    assert(value === null, "Escape returns null");
    var blank = loaded.modal.prompt("Blank?");
    var next = lastBackdrop(loaded.doc);
    next.querySelector("[data-gb-modal-input]").value = "   ";
    next.querySelector("[data-gb-modal-accept]").click();
    return blank.then(function (result) { assert(result === null, "whitespace returns null"); });
  });
});

test("GBModal.alert resolves undefined and restores focus", function () {
  var loaded = loadModal();
  var previous = loaded.doc.createElement("button");
  previous.focus();
  var promise = loaded.modal.alert("Heads up");
  var backdrop = lastBackdrop(loaded.doc);
  assert(!backdrop.querySelector("[data-gb-modal-cancel]"), "alert has no cancel action");
  backdrop.querySelector("[data-gb-modal-accept]").click();
  return promise.then(function (result) {
    assert(result === undefined, "alert resolves undefined");
    assert(previous._focused === true, "focus returns from alert");
  });
});

test("GBModal keeps the legacy (message, callback) overload", function () {
  var loaded = loadModal();
  var called = 0;
  var promise = loaded.modal.confirm("Remove this?", { onYes: function () { called += 1; } });
  var backdrop = lastBackdrop(loaded.doc);
  backdrop.querySelector("[data-gb-modal-accept]").click();
  return promise.then(function (ok) {
    assert(ok === true && called === 1, "legacy callback and promise agree");
  });
});

function loadToasts() {
  var doc = makeDocument();
  var sandbox = makeSandbox(doc);
  sandbox.raw.gbLogError = function () {};
  load("js/gb-toasts.js", sandbox);
  return { doc: doc, sandbox: sandbox, toasts: sandbox.context.GBToasts };
}

function toastNodes(doc) {
  return doc.body.children.filter(function (node) { return /gb-toast\b/.test(node.className); });
}

function errorToast(loaded, retry, message) {
  loaded.toasts.show("Upload failed", message || "The server rejected the file", "error", { retry: retry });
  var nodes = toastNodes(loaded.doc);
  var toast = nodes[nodes.length - 1];
  return { toast: toast, button: toast.querySelector(".gb-toast-retry") };
}

test("GBToasts uses one live region and no role-bearing visible toast", function () {
  var loaded = loadToasts();
  loaded.toasts.show("Saved", "The document was saved", "success");
  var polite = loaded.doc.getElementById("gb-toast-live-polite");
  var assertive = loaded.doc.getElementById("gb-toast-live-assertive");
  assert(polite && polite.getAttribute("aria-live") === "polite", "polite region");
  assert(assertive && assertive.getAttribute("aria-live") === "assertive", "assertive region");
  var toast = toastNodes(loaded.doc)[0];
  assert(toast, "visible toast created");
  assert(!toast.getAttribute("role"), "visible toast carries no live role");
});

test("GBToasts coalesces an identical message and announces it once", function () {
  var loaded = loadToasts();
  var first = loaded.toasts.show("Save failed", "Disk full", "error");
  var second = loaded.toasts.show("Save failed", "Disk full", "error");
  assert(first && second === first, "same toast reused");
  assert(toastNodes(loaded.doc).length === 1, "one visible toast");
  var body = toastNodes(loaded.doc)[0].querySelector(".gb-toast-body");
  var count = body.children.filter(function (node) { return /gb-toast-count/.test(node.className); })[0];
  assert(count && /2/.test(count.textContent), "repeat count shown");
  flush(loaded.sandbox, 1);
  var assertive = loaded.doc.getElementById("gb-toast-live-assertive");
  var writes = (assertive._textHistory || []).filter(function (text) {
    return text === "Save failed: Disk full";
  });
  assert(writes.length === 1, "the live region receives the message exactly once");
});

test("GBToasts.announce de-duplicates identical live-region messages", function () {
  var loaded = loadToasts();
  assert(loaded.toasts.announce("Document saved", "info") === true, "first announcement queued");
  assert(loaded.toasts.announce("Document saved", "info") === false, "duplicate suppressed");
  flush(loaded.sandbox, 1);
  var polite = loaded.doc.getElementById("gb-toast-live-polite");
  var politeWrites = (polite._textHistory || []).filter(function (text) {
    return text === "Document saved";
  });
  assert(politeWrites.length === 1, "polite region written once");
  flush(loaded.sandbox, 2);
  assert(loaded.toasts.announce("Disk full", "error") === true, "error announcement queued");
  assert(loaded.toasts.announce("Disk full", "error") === false, "duplicate error suppressed");
  flush(loaded.sandbox, 1);
  var assertive = loaded.doc.getElementById("gb-toast-live-assertive");
  var errorWrites = (assertive._textHistory || []).filter(function (text) {
    return text === "Disk full";
  });
  assert(errorWrites.length === 1, "assertive region written once");
});

test("GBToasts keeps errors persistent and preserves retry", function () {
  var loaded = loadToasts();
  var retried = 0;
  var made = errorToast(loaded, function () { retried += 1; return true; });
  assert(made.toast.getAttribute("data-gb-toast-persistent") === "true", "error persists");
  assert(made.button, "retry button rendered");
  made.button.click();
  assert(retried === 1, "retry invoked");
  loaded.toasts.show("Saved", "All good", "success");
  var success = toastNodes(loaded.doc).filter(function (node) {
    return /gb-toast-success/.test(node.className);
  })[0];
  assert(success.getAttribute("data-gb-toast-persistent") === "false", "success is transient");
});

test("a failed retry re-enables the control and leaves no aria-busy", function () {
  var loaded = loadToasts();
  var calls = 0;
  var made = errorToast(loaded, function () { calls += 1; return false; });
  made.button.click();
  assert(calls === 1, "retry attempted");
  assert(made.button.disabled === true, "control disabled while retrying");
  assert(made.button.getAttribute("aria-busy") === "true", "control reports busy while retrying");
  return Promise.resolve().then(function () {
    return Promise.resolve();
  }).then(function () {
    assert(made.button.disabled === false, "failed retry re-enables the control");
    assert(made.button.getAttribute("aria-busy") === null, "failed retry clears aria-busy");
    assert(made.toast.parentNode === loaded.doc.body, "toast stays recoverable");
    made.button.click();
    assert(calls === 2, "a recovered control can retry again");
    return Promise.resolve().then(function () { return Promise.resolve(); });
  }).then(function () {
    assert(made.button.disabled === false, "the second attempt also recovers");
    assert(made.button.getAttribute("aria-busy") === null, "the second attempt leaves no aria-busy");
  });
});

test("a throwing or rejecting retry is recoverable and not stuck busy", function () {
  var loaded = loadToasts();
  var throwing = errorToast(loaded, function () { throw new Error("offline"); });
  throwing.button.click();
  assert(throwing.button.disabled === false, "synchronous throw re-enables the control");
  assert(throwing.button.getAttribute("aria-busy") === null, "synchronous throw clears aria-busy");
  var rejecting = errorToast(loaded, function () { return Promise.reject(new Error("offline")); }, "The upload timed out");
  rejecting.button.click();
  assert(rejecting.button.getAttribute("aria-busy") === "true", "rejected retry starts busy");
  return Promise.resolve().then(function () {
    return Promise.resolve();
  }).then(function () {
    assert(rejecting.button.disabled === false, "rejected retry re-enables the control");
    assert(rejecting.button.getAttribute("aria-busy") === null, "rejected retry clears aria-busy");
    assert(rejecting.toast.parentNode === loaded.doc.body, "rejected retry keeps the toast");
  });
});

test("a successful retry dismisses the toast and never leaves aria-busy", function () {
  var loaded = loadToasts();
  var made = errorToast(loaded, function () { return true; });
  made.button.click();
  assert(made.button.getAttribute("aria-busy") === "true", "successful retry starts busy");
  return Promise.resolve().then(function () {
    return Promise.resolve();
  }).then(function () {
    assert(made.button.getAttribute("aria-busy") === null, "successful retry clears aria-busy");
    assert(made.button.disabled === true, "successful retry stays disabled");
    assert(/gb-toast-out/.test(made.toast.className), "toast begins dismissing");
    flush(loaded.sandbox, 4);
    assert(made.toast.parentNode === null, "toast removed after the retry succeeds");
  });
});

function source(rel) {
  return h.src(rel);
}

test("#3668: the three legacy toast stacks are gone and delegate to GBToasts", function () {
  var settings = source("settings/main/01_state.js");
  var tax = source("tax/tax.js");
  var kit = source("js/gb-app-kit.js");
  var html = source("tax/tax.html");
  assert(settings.indexOf('document.querySelector(".toast")') === -1, "settings .toast lookup removed");
  assert(settings.indexOf('toast.className = "toast toast-"') === -1, "settings toast builder removed");
  assert(settings.indexOf("}, 3000);") === -1, "settings 3s timer removed");
  assert(/window\.GBToasts\.show\(/.test(settings), "settings delegates to GBToasts");
  assert(tax.indexOf("document.getElementById('toast')") === -1, "tax #toast write removed");
  assert(tax.indexOf("toast.className = `toast ${type} show`") === -1, "tax restyle removed");
  assert(tax.indexOf("toast.classList.remove('show')") === -1, "tax fade timer removed");
  assert(/window\.GBToasts\.show\(/.test(tax), "tax delegates to GBToasts");
  assert(html.indexOf('id="toast"') === -1, "tax.html #toast region removed");
  assert(html.indexOf("/suite/js/gb-toasts.js") !== -1 &&
    html.indexOf("/suite/js/gb-toasts.js") < html.indexOf("/suite/tax/tax.js"),
    "tax.html loads GBToasts before tax.js");
  assert(kit.indexOf("position:fixed;top:16px;right:16px") === -1, "app-kit fixed overlay removed");
  assert(kit.indexOf('type === "error" ? "#ef4444" : "#22c55e"') === -1, "app-kit red/green paint removed");
  assert(kit.indexOf('el.style.opacity = "0"') === -1, "app-kit fade timer removed");
  assert(/global\.GBToasts\.show\(/.test(kit), "app-kit delegates to GBToasts");
});

test("#3668: settings.showToast keeps errors persistent through GBToasts", function () {
  var doc = makeDocument();
  var sandbox = makeSandbox(doc);
  sandbox.raw.gbLogError = function () {};
  load("js/gb-toasts.js", sandbox);
  load("settings/main/01_state.js", sandbox);
  var showToast = sandbox.context.__GBSettingsMain.showToast;
  assert(typeof showToast === "function", "settings publishes showToast");
  showToast("Disk full", "error");
  var error = toastNodes(doc)[0];
  assert(/gb-toast-error/.test(error.className), "the error kind is carried through");
  assert(error.getAttribute("data-gb-toast-persistent") === "true", "error persists");
  flush(sandbox, 12);
  assert(error.parentNode === doc.body, "the error toast survives the dismiss timers");
  showToast("Disk full", "error");
  assert(toastNodes(doc).length === 1, "an identical error is coalesced");
  var body = toastNodes(doc)[0].querySelector(".gb-toast-body");
  var count = body.children.filter(function (node) {
    return /gb-toast-count/.test(node.className);
  })[0];
  assert(count && /2/.test(count.textContent), "the repeat count is updated");
  showToast("Saved", "success");
  var success = toastNodes(doc).filter(function (node) {
    return /gb-toast-success/.test(node.className);
  })[0];
  assert(success.getAttribute("data-gb-toast-persistent") === "false", "success is transient");
  flush(sandbox, 12);
  assert(success.parentNode === null, "a success toast still dismisses");
});

test("#3668: GBAppKit.showFeedback announces errors through GBToasts", function () {
  var doc = makeDocument();
  var sandbox = makeSandbox(doc);
  sandbox.raw.gbLogError = function () {};
  load("js/gb-toasts.js", sandbox);
  load("js/gb-app-kit.js", sandbox);
  var kit = sandbox.context.GBAppKit;
  assert(kit && typeof kit.showFeedback === "function", "GBAppKit.showFeedback is published");
  kit.showFeedback("retail", "Disk full", "error");
  var nodes = toastNodes(doc);
  assert(nodes.length === 1, "app feedback becomes one GBToasts toast");
  assert(/gb-toast-error/.test(nodes[0].className), "app errors keep the error kind");
  assert(nodes[0].getAttribute("data-gb-toast-persistent") === "true", "app errors persist");
  assert(doc.getElementById("retail-feedback") === null, "the legacy per-app overlay is not created");
  flush(sandbox, 12);
  assert(nodes[0].parentNode === doc.body, "the app error toast survives the timers");
});

h.finish();
