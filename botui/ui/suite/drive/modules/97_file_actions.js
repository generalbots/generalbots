"use strict";
/* Version-history and share-link dialog shared by every Drive surface (#3291).

   The Drive app, the assistant inline Drive view and the chat Drive picker all
   offer the same two actions. The endpoints live in botdrive:

     POST /api/files/versions/list    {path, bucket?, scope}   -> {versions:[{version, stamp, size}]}
     POST /api/files/versions/restore {path, version, bucket?, scope}
     POST /api/files/share-link       {bucket?, path, scope}   -> {token, url, expires_at}

   A surface supplies its own transport, i18n lookup and bucket/scope, so this
   module never hardcodes an API base, a token or a request header. The dialog
   is plain DOM (no innerHTML with paths), token-styled through
   styles/file-actions.css, Esc-dismissable and returns focus to its trigger.

   Usage:
     var actions = window.GBDriveFileActions.create({ req: function (endpoint, payload) {...} });
     actions.versions({ path: "a/b.pdf", name: "b.pdf", localVersions: [] });
     actions.share({ path: "a/b.pdf" }); */

(function () {
    var STYLESHEET = "/suite/drive/styles/file-actions.css";
    var STYLE_ID = "gb-fa-styles";
    var DIALOG_ID = "gb-fa-dialog";
    var ANNOUNCE_ID = "gb-fa-announce";
    var announceTimer = null;
    var opened = null;

    function ensureStyles() {
        if (document.getElementById(STYLE_ID)) return;
        var link = document.createElement("link");
        link.id = STYLE_ID;
        link.rel = "stylesheet";
        link.href = STYLESHEET;
        document.head.appendChild(link);
    }

    function resolve(source, argument) {
        return typeof source === "function" ? source(argument) : source;
    }

    function formatSize(bytes) {
        if (!bytes) return "";
        var units = ["B", "KB", "MB", "GB", "TB"];
        var index = Math.min(units.length - 1, Math.floor(Math.log(bytes) / Math.log(1024)));
        return (bytes / Math.pow(1024, index)).toFixed(index > 0 ? 1 : 0) + " " + units[index];
    }

    /* Revision stamps arrive as 20261208T111848123Z; anything else is parsed as
       a normal date so a local-device timestamp renders the same way. */
    function formatStamp(stamp, locale) {
        var text = String(stamp || "");
        var parts = /^(\d{4})(\d{2})(\d{2})T(\d{2})(\d{2})(\d{2})(\d{3})Z$/.exec(text);
        var when = parts
            ? new Date(parts[1] + "-" + parts[2] + "-" + parts[3] + "T" + parts[4] + ":" + parts[5] + ":" + parts[6] + "." + parts[7] + "Z")
            : new Date(text);
        if (!when || isNaN(when.getTime())) return text;
        try {
            return when.toLocaleString(locale, { dateStyle: "short", timeStyle: "short" });
        } catch (error) {
            return when.toLocaleString();
        }
    }

    /* The suite's shared clipboard helper (js/gb-shared_b.js) is the only
       sanctioned copy path; a surface that does not load it reports a failed
       copy instead of falling back to a deprecated API. */
    function defaultCopy(text) {
        if (typeof window.gbCopyText !== "function") return Promise.resolve(false);
        return Promise.resolve(window.gbCopyText(text));
    }

    /* One live region per page: the confirmation is both visible (via the
       surface's own toast) and announced to screen readers. */
    function announce(message, isError, toast) {
        var region = document.getElementById(ANNOUNCE_ID);
        if (!region) {
            region = document.createElement("div");
            region.id = ANNOUNCE_ID;
            region.className = "gb-fa-announce";
            region.setAttribute("role", "status");
            region.setAttribute("aria-live", "polite");
            region.setAttribute("aria-atomic", "true");
            document.body.appendChild(region);
        }
        region.textContent = message || "";
        region.classList.toggle("gb-fa-announce-error", !!isError);
        if (announceTimer) {
            clearTimeout(announceTimer);
            announceTimer = null;
        }
        if (message) {
            announceTimer = setTimeout(function () {
                region.textContent = "";
                region.classList.remove("gb-fa-announce-error");
            }, isError ? 8000 : 4000);
        }
        if (message && typeof toast === "function") toast(message, isError ? "error" : "success");
    }

    /* The minted link, shown when the automatic copy lands outside the browser's
       user-activation window (#3291); the Copy button here is inside a real click. */
    function showLink(instance, url) {
        closeDialog(false);
        ensureStyles();
        var overlay = document.createElement("div");
        overlay.className = "gb-fa-overlay";
        var box = document.createElement("div");
        box.className = "gb-fa-dialog";
        box.setAttribute("role", "dialog");
        box.setAttribute("aria-modal", "true");
        box.setAttribute("aria-labelledby", DIALOG_ID + "-link-title");
        box.innerHTML =
            '<div class="gb-fa-head"><h2 class="gb-fa-title" id="' + DIALOG_ID + '-link-title"></h2>' +
            '<button type="button" class="gb-fa-close" aria-label=""></button></div>' +
            '<input type="text" class="gb-fa-link" readonly>' +
            '<button type="button" class="gb-fa-btn gb-fa-btn-accent"></button>' +
            '<p class="gb-fa-status" role="status" aria-live="polite"></p>';
        var title = box.querySelector(".gb-fa-title");
        title.textContent = instance.t("drive-share-link-title", "Share link");
        var close = box.querySelector(".gb-fa-close");
        close.setAttribute("aria-label", instance.t("drive-close", "Close"));
        close.textContent = "\u00d7";
        var field = box.querySelector(".gb-fa-link");
        field.value = url;
        var copy = box.querySelector(".gb-fa-btn");
        copy.textContent = instance.t("app-copy-link", "Copy link");
        var status = box.querySelector(".gb-fa-status");
        overlay.appendChild(box);
        document.body.appendChild(overlay);
        function dismiss() { document.removeEventListener("keydown", onKey, true); overlay.remove(); }
        function onKey(event) { if (event.key !== "Escape") { return; } event.preventDefault(); dismiss(); }
        document.addEventListener("keydown", onKey, true);
        close.addEventListener("click", dismiss);
        overlay.addEventListener("click", function (event) { if (event.target === overlay) dismiss(); });
        copy.addEventListener("click", function () {
            Promise.resolve(instance.copyText(url)).then(function (ok) {
                status.textContent = ok ? instance.t("drive-link-copied", "Link copied to clipboard")
                    : instance.t("drive-copy-failed", "Could not copy the link to the clipboard.");
            });
        });
        field.focus();
        if (typeof field.select === "function") { field.select(); }
    }

    function closeDialog(restoreFocus) {
        if (!opened) return;
        var dialog = opened;
        opened = null;
        document.removeEventListener("keydown", dialog.keydown, true);
        dialog.overlay.remove();
        if (restoreFocus === false) return;
        var target = dialog.returnFocus;
        if (!target || !target.isConnected) {
            target = dialog.focusFallback ? dialog.focusFallback(dialog.docPath) : null;
        }
        if (target && target.isConnected && typeof target.focus === "function") target.focus();
    }

    function setStatus(view, message, isError) {
        view.status.textContent = message || "";
        view.status.classList.toggle("gb-fa-status-error", !!isError);
    }

    function buildDialog(instance, doc) {
        closeDialog(false);
        ensureStyles();
        var titleId = DIALOG_ID + "-title";
        var overlay = document.createElement("div");
        overlay.className = "gb-fa-overlay";
        overlay.id = DIALOG_ID;

        var box = document.createElement("div");
        box.className = "gb-fa-dialog";
        box.setAttribute("role", "dialog");
        box.setAttribute("aria-modal", "true");
        box.setAttribute("aria-labelledby", titleId);

        var head = document.createElement("div");
        head.className = "gb-fa-head";
        var title = document.createElement("h3");
        title.className = "gb-fa-title";
        title.id = titleId;
        title.textContent = instance.t("versions-title", "Version history") + ": " + (doc.name || "");
        var close = document.createElement("button");
        close.type = "button";
        close.className = "gb-fa-close";
        close.setAttribute("aria-label", instance.t("drive-close", "Close"));
        close.textContent = "\u00d7";
        close.addEventListener("click", function () { closeDialog(true); });
        head.appendChild(title);
        head.appendChild(close);

        var body = document.createElement("div");
        body.className = "gb-fa-body";

        var status = document.createElement("p");
        status.className = "gb-fa-status";
        status.setAttribute("role", "status");
        status.setAttribute("aria-live", "polite");
        status.setAttribute("aria-atomic", "true");

        box.appendChild(head);
        box.appendChild(body);
        box.appendChild(status);
        overlay.appendChild(box);
        overlay.addEventListener("click", function (event) {
            if (event.target === overlay) closeDialog(true);
        });

        var keydown = function (event) {
            if (event.key !== "Escape") return;
            event.preventDefault();
            event.stopPropagation();
            closeDialog(true);
        };
        document.addEventListener("keydown", keydown, true);
        document.body.appendChild(overlay);
        opened = {
            overlay: overlay,
            keydown: keydown,
            docPath: doc.path,
            returnFocus: doc.returnFocus ||
                (document.activeElement && document.activeElement !== document.body ? document.activeElement : null),
            focusFallback: instance.focusFallback
        };
        close.focus();
        return { body: body, status: status };
    }

    function versionInfo(when, meta) {
        var info = document.createElement("div");
        info.className = "gb-fa-version-info";
        var stamp = document.createElement("span");
        stamp.className = "gb-fa-when";
        stamp.textContent = when || "";
        info.appendChild(stamp);
        if (meta) {
            var detail = document.createElement("span");
            detail.className = "gb-fa-meta";
            detail.textContent = meta;
            info.appendChild(detail);
        }
        return info;
    }

    function serverRow(instance, view, version, doc, reload) {
        var row = document.createElement("div");
        row.className = "gb-fa-version";
        row.appendChild(versionInfo(formatStamp(version.stamp, instance.locale), formatSize(version.size)));
        var restore = document.createElement("button");
        restore.type = "button";
        restore.className = "gb-fa-btn gb-fa-btn-accent";
        restore.textContent = instance.t("action-restore", "Restore");
        restore.addEventListener("click", function () {
            restore.disabled = true;
            setStatus(view, instance.t("versions-loading", "Loading\u2026"), false);
            instance.req("/versions/restore", instance.body(doc.path, { version: version.version }))
                .then(function () {
                    setStatus(view, instance.t("drive-version-restored", "Version restored"), false);
                    if (typeof instance.onRestored === "function") instance.onRestored(doc.path);
                    reload();
                })
                .catch(function () {
                    restore.disabled = false;
                    setStatus(view, instance.t("drive-versions-restore-failed", "Could not restore this version."), true);
                });
        });
        row.appendChild(restore);
        return row;
    }

    function localRow(instance, view, entry) {
        var row = document.createElement("div");
        row.className = "gb-fa-version gb-fa-version-local";
        var meta = [entry.label, formatSize(entry.size)].filter(Boolean).join(" \u00b7 ");
        row.appendChild(versionInfo(formatStamp(entry.when, instance.locale), meta));
        var restore = document.createElement("button");
        restore.type = "button";
        restore.className = "gb-fa-btn";
        restore.textContent = instance.t("action-restore", "Restore");
        restore.addEventListener("click", function () {
            restore.disabled = true;
            Promise.resolve()
                .then(function () { return entry.onRestore(); })
                .then(function () { closeDialog(true); })
                .catch(function () {
                    restore.disabled = false;
                    setStatus(view, instance.t("drive-versions-restore-failed", "Could not restore this version."), true);
                });
        });
        row.appendChild(restore);
        return row;
    }

    function paint(instance, view, versions, doc, reload) {
        view.body.textContent = "";
        var local = doc.localVersions || [];
        if (!versions.length && !local.length) {
            var empty = document.createElement("p");
            empty.className = "gb-fa-empty";
            empty.textContent = instance.t("versions-empty", "No versions yet \u2014 the first save creates one.");
            view.body.appendChild(empty);
            return;
        }
        versions.forEach(function (version) {
            view.body.appendChild(serverRow(instance, view, version, doc, reload));
        });
        local.forEach(function (entry) {
            view.body.appendChild(localRow(instance, view, entry));
        });
    }

    function loadVersions(instance, view, doc, reload) {
        view.body.textContent = "";
        var loading = document.createElement("p");
        loading.className = "gb-fa-empty";
        loading.textContent = instance.t("versions-loading", "Loading\u2026");
        view.body.appendChild(loading);
        instance.req("/versions/list", instance.body(doc.path))
            .then(function (payload) {
                paint(instance, view, (payload && payload.versions) || [], doc, reload);
            })
            .catch(function () {
                /* Device revisions stay usable when the server cannot answer. */
                if (doc.localVersions && doc.localVersions.length) {
                    paint(instance, view, [], doc, reload);
                } else {
                    view.body.textContent = "";
                }
                setStatus(view, instance.t("drive-versions-failed", "Could not load the version history."), true);
            });
    }

    function create(options) {
        var opts = options || {};
        if (typeof opts.req !== "function") {
            throw new TypeError("GBDriveFileActions.create needs req(endpoint, payload)");
        }
        var instance = {
            req: opts.req,
            t: opts.t || function (key, fallback) {
                return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
            },
            copyText: opts.copyText || defaultCopy,
            bucket: opts.bucket,
            scope: opts.scope,
            extraBody: opts.extraBody,
            toast: opts.toast,
            onRestored: opts.onRestored,
            focusFallback: opts.focusFallback,
            locale: opts.locale || document.documentElement.lang || "en"
        };
        instance.body = function (path, extra) {
            var payload = { path: path };
            var bucket = resolve(instance.bucket, path);
            if (bucket) payload.bucket = bucket;
            var scope = resolve(instance.scope);
            if (scope) payload.scope = scope;
            if (extra) Object.keys(extra).forEach(function (key) { payload[key] = extra[key]; });
            if (typeof instance.extraBody === "function") {
                var more = instance.extraBody(path) || {};
                Object.keys(more).forEach(function (key) { payload[key] = more[key]; });
            }
            return payload;
        };
        instance.versions = function (doc) {
            var target = doc || {};
            var view = buildDialog(instance, target);
            var reload = function () { loadVersions(instance, view, target, reload); };
            loadVersions(instance, view, target, reload);
        };
        instance.share = function (doc) {
            var path = doc && doc.path;
            if (!path) return;
            announce(instance.t("drive-creating-secure-link", "Creating secure link..."), false, null);
            var minted = false;
            var mintedUrl = "";
            instance.req("/share-link", instance.body(path))
                .then(function (link) {
                    var raw = String((link && link.url) || "");
                    if (!raw) throw new Error("share-link returned no url");
                    minted = true;
                    mintedUrl = /^https?:\/\//i.test(raw) ? raw : window.location.origin + raw;
                    return instance.copyText(mintedUrl);
                })
                .then(function (copied) {
                    if (!copied) {
                        // #3291 — the mint can take 4-7 s, which is past Chrome's
                        // transient user activation, so the automatic copy is
                        // refused. Show the link instead of losing it: the Copy
                        // button in the dialog is inside a real activation.
                        showLink(instance, mintedUrl);
                        return;
                    }
                    announce(instance.t("drive-link-copied", "Link copied to clipboard"), false, instance.toast);
                })
                .catch(function () {
                    announce(minted
                        ? instance.t("drive-copy-failed", "Could not copy the link to the clipboard.")
                        : instance.t("drive-link-failed", "Could not create the share link."), true, instance.toast);
                });
        };
        instance.close = function () { closeDialog(false); };
        return instance;
    }

    /* The Drive app wires its own globals here once; inline surfaces call
       create() with their own transport instead. */
    var appInstance = null;
    function driveApp() {
        if (appInstance) return appInstance;
        appInstance = create({
            req: function (endpoint, payload) {
                return apiRequest(endpoint, { method: "POST", body: JSON.stringify(payload) });
            },
            bucket: function (path) { return driveBucketForPath(path); },
            scope: function () { return currentScope; },
            toast: function (message, kind) {
                if (typeof showNotification === "function") showNotification(message, kind);
            },
            onRestored: function () {
                if (typeof loadFiles === "function") loadFiles(currentPath, currentBucket);
            },
            focusFallback: function (path) {
                var rows = document.querySelectorAll(".drive-file-item");
                for (var index = 0; index < rows.length; index++) {
                    if (rows[index].getAttribute("data-path") === path) {
                        return rows[index].querySelector(".file-actions-col .btn-icon-sm");
                    }
                }
                return document.querySelector(".drive-file-item .file-actions-col .btn-icon-sm");
            }
        });
        return appInstance;
    }

    window.GBDriveFileActions = {
        create: create,
        driveApp: driveApp,
        close: function () { closeDialog(false); }
    };
})();
