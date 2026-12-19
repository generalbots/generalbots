//! Editor save scenarios for issue #4508.
pub const SCENARIO_JS: &str = r####"
(function () {
    var E = window.GBEditorChanges;
    var instance = typeof E.instanceFor === "function" ? E.instanceFor() : null;
    var originalShowState = instance ? instance.showState : E.showState;
    var showStateTarget = instance || E;
    showStateTarget.showState = function (text, error) {
        __states.push({ text: String(text == null ? "" : text), error: !!error });
        return originalShowState.call(showStateTarget, text, error);
    };
    function successHandler(path, content) {
        return function (url, method, body) {
            if (method === "GET") {
                var match = /path=([^&]+)/.exec(url);
                var p = match ? decodeURIComponent(match[1]) : "";
                if (!Object.prototype.hasOwnProperty.call(__serverFiles, p)) {
                    return Promise.resolve(jsonResponse(404, { success: false, error: "not found" }));
                }
                return Promise.resolve(jsonResponse(200, {
                    success: true, path: p, project_id: "proj-1", content: __serverFiles[p]
                }));
            }
            if (body.path !== path || body.content !== content) {
                return Promise.resolve(jsonResponse(400, { success: false, error: "unexpected body" }));
            }
            __serverFiles[body.path] = body.content;
            return Promise.resolve(jsonResponse(200, {
                success: true, path: body.path, project_id: "proj-1",
                bytes: __utf8Length(body.content)
            }));
        };
    }

    async function rejectionMatrix() {
        var cases = [
            ["http-500", function () {
                return Promise.resolve(jsonResponse(500, {
                    success: false, error: "disk denied", code: "workspace_io_failed",
                    request_id: "req-4508"
                }));
            }, "disk denied"],
            ["http-403", function () {
                return Promise.resolve(jsonResponse(403, { success: false, error: "forbidden" }));
            }, "forbidden"],
            ["http-200-failure-body", function () {
                return Promise.resolve(jsonResponse(200, {
                    success: false, error: "write rejected", code: "workspace_io_failed"
                }));
            }, "write rejected"],
            ["malformed-body", function () {
                return Promise.resolve(jsonResponse(200, null, "throw"));
            }, "did not confirm"],
            ["malformed-object", function () {
                return Promise.resolve(jsonResponse(200, "not an object"));
            }, "did not confirm"],
            ["missing-ack", function () {
                return Promise.resolve(jsonResponse(200, {}));
            }, "did not confirm"],
            ["wrong-path-ack", function (url, method, body) {
                return Promise.resolve(jsonResponse(200, {
                    success: true, path: "other.md", project_id: "proj-1",
                    bytes: __utf8Length(body.content)
                }));
            }, "did not confirm"],
            ["wrong-bytes-ack", function (url, method, body) {
                return Promise.resolve(jsonResponse(200, {
                    success: true, path: body.path, project_id: "proj-1", bytes: 1
                }));
            }, "did not confirm"]
        ];
        function passThroughGet(handler) {
            return function (url, method, body) {
                if (method === "GET") {
                    var match = /path=([^&]+)/.exec(url);
                    var p = match ? decodeURIComponent(match[1]) : "";
                    if (!Object.prototype.hasOwnProperty.call(__serverFiles, p)) {
                        return Promise.resolve(jsonResponse(404, { success: false, error: "not found" }));
                    }
                    return Promise.resolve(jsonResponse(200, {
                        success: true, path: p, project_id: "proj-1", content: __serverFiles[p]
                    }));
                }
                return handler(url, method, body);
            };
        }
        for (var i = 0; i < cases.length; i++) {
            var entry = cases[i];
            var name = entry[0];
            var path = "matrix-" + name + ".md";
            var original = "original-" + name;
            var edited = original + "\n+marker";
            var buffer = await __open(path, original);
            __assert(buffer && buffer.saved === original, name + ": opened buffer");
            __edit(buffer, edited);
            __advanceTimers(500);
            __assert(__draft(path) && __draft(path).c === edited, name + ": draft saved before write");
            __notifications.length = 0;
            __states.length = 0;
            __handler = passThroughGet(entry[1]);
            await E.saveBuffer(buffer, false);
            __assert(__serverFiles[path] === original, name + ": rejected write did not persist bytes");
            __assert(buffer.saved === original, name + ": old baseline kept");
            __assert(buffer.value === edited, name + ": edited buffer kept");
            __assert(__draft(path) && __draft(path).c === edited, name + ": draft kept after failure");
            __assert(__notifications[__notifications.length - 1] === false, name + ": failure notification");
            __assert(__states.some(function (s) {
                return s.error && s.text.indexOf(entry[2]) >= 0;
            }), name + ": failure state names error (" + entry[2] + "): " +
                JSON.stringify(__states.map(function (s) { return s.text; })));
            if (name === "http-500") {
                __assert(__states.some(function (s) {
                    return s.error && s.text.indexOf("req-4508") >= 0;
                }), "http-500: failure state includes request correlation id");
            }

            __handler = successHandler(path, edited);
            await E.saveBuffer(buffer, false);
            __assert(__serverFiles[path] === edited, name + ": retry persisted submitted bytes");
            __assert(buffer.saved === edited, name + ": retry advanced baseline");
            __assert(buffer.value === edited, name + ": retry kept value");
            __assert(!__draft(path), name + ": retry cleared draft");
            __assert(__notifications[__notifications.length - 1] === true, name + ": retry success notification");
            E.closeBuffer(buffer.path);
            __assert(!E.buffers[path], name + ": clean tab closed");
        }
    }

    async function revertReconcilesDraftAndNotice() {
        var path = "README.md";
        var buffer = await __open(path, "clean\n");
        __edit(buffer, "clean\nmarker\n");
        __advanceTimers(500);
        __assert(__draft(path), "revert: draft exists before save");
        __handler = function (url, method) {
            if (method === "GET") {
                return Promise.resolve(jsonResponse(200, {
                    success: true, path: path, project_id: "proj-1", content: __serverFiles[path]
                }));
            }
            return Promise.resolve(jsonResponse(500, {
                success: false, error: "HTTP 500", code: "workspace_io_failed", request_id: "req-revert"
            }));
        };
        __notifications.length = 0;
        await E.saveBuffer(buffer, false);
        __assert(buffer.saved === "clean\n", "revert: baseline unchanged on failure");
        __assert(__draft(path), "revert: recovery row present after failure");
        __assert(document.getElementById("notification").className.indexOf("show") >= 0,
            "revert: failure notification visible");
        __assert(document.getElementById("editor-change-state").dataset.state === "error",
            "revert: error state visible");

        __edit(buffer, "clean\npending\n");
        __revert(buffer);
        __advanceTimers(1000);
        __assert(buffer.value === buffer.saved && buffer.value === "clean\n", "revert: baseline restored");
        __assert(!__draft(path), "revert: pending timer and recovery row reconciled");
        __assert(document.getElementById("notification").className.indexOf("show") < 0,
            "revert: failure notification cleared");
        __assert(document.getElementById("editor-change-state").dataset.state !== "error",
            "revert: error state cleared");
        E.closeBuffer(buffer.path);
        __assert(!E.buffers[path], "revert: clean tab closes");
        __handler = null;
    }

    async function editsDuringSaveStayUnsaved() {
        var path = "inflight.md";
        var buffer = await __open(path, "A");
        __edit(buffer, "A-submitted");
        var resolveWrite;
        __handler = function (url, method, body) {
            if (method === "GET") {
                return Promise.resolve(jsonResponse(200, {
                    success: true, path: path, project_id: "proj-1", content: __serverFiles[path]
                }));
            }
            return new Promise(function (resolve) {
                resolveWrite = function () {
                    __serverFiles[path] = body.content;
                    resolve(jsonResponse(200, {
                        success: true, path: body.path, project_id: "proj-1",
                        bytes: __utf8Length(body.content)
                    }));
                };
            });
        };
        __states.length = 0;
        var saving = E.saveBuffer(buffer, false);
        await __flush(6);
        __assert(typeof resolveWrite === "function", "inflight: write is pending");
        __edit(buffer, "A-submitted+B");
        __advanceTimers(1000);
        resolveWrite();
        await saving;
        await __flush(6);
        __assert(__serverFiles[path] === "A-submitted", "inflight: only submitted value persisted");
        __assert(buffer.saved === "A-submitted", "inflight: baseline advanced to submitted value");
        __assert(buffer.value === "A-submitted+B", "inflight: newer edit kept");
        __assert(__draft(path) && __draft(path).c === "A-submitted+B", "inflight: newer edit draft kept");
        __assert(__states.some(function (s) {
            return /Newer edits remain unsaved/.test(s.text);
        }), "inflight: UI says newer edits remain unsaved");
        __assert(!__states.some(function (s) { return s.text === "Saved."; }),
            "inflight: UI does not claim full save");

        __handler = successHandler(path, "A-submitted+B");
        await E.saveBuffer(buffer, false);
        __assert(__serverFiles[path] === "A-submitted+B", "inflight: retry persisted complete file");
        __assert(buffer.saved === "A-submitted+B", "inflight: baseline matches complete file");
        __assert(!__draft(path), "inflight: draft cleared after final save");
        E.closeBuffer(buffer.path);
        __handler = null;
    }

    async function tabCloseAndIndependentDraft() {
        var a = await __open("a.md", "A");
        var b = await __open("b.md", "B");
        __edit(a, "A2");
        __edit(b, "B2");
        __advanceTimers(500);
        __assert(__draft("a.md") && __draft("b.md"), "tabs: two independent drafts");
        __states.length = 0;
        E.closeBuffer("a.md");
        __assert(E.buffers["a.md"] === a, "tabs: dirty tab stays open");
        __assert(__draft("a.md"), "tabs: dirty tab keeps its draft");
        __assert(document.getElementById("editor-change-state").dataset.state === "error",
            "tabs: dirty close explains why");
        __revert(a);
        __assert(!__draft("a.md"), "tabs: reverting a clears only a's draft");
        __assert(__draft("b.md") && __draft("b.md").c === "B2", "tabs: b's independent draft survives");
        E.closeBuffer("a.md");
        __assert(!E.buffers["a.md"], "tabs: clean tab closes");
        __assert(__draft("b.md"), "tabs: closing a keeps b's draft");
        E.closeBuffer("b.md");
        __assert(E.buffers["b.md"] === b, "tabs: dirty b still blocked");
        __revert(b);
        E.closeBuffer("b.md");
        __assert(!E.buffers["b.md"] && !__draft("b.md"), "tabs: clean b closes without draft");
        __handler = null;
    }

    async function timeoutKeepsDraftAndRetrySucceeds() {
        var path = "timeout.md";
        var buffer = await __open(path, "T0");
        __edit(buffer, "T1");
        __handler = function (url, method) {
            if (method === "GET") {
                return Promise.resolve(jsonResponse(200, {
                    success: true, path: path, project_id: "proj-1", content: __serverFiles[path]
                }));
            }
            return new Promise(function () {});
        };
        __states.length = 0;
        var saving = E.saveBuffer(buffer, false);
        await __flush(6);
        __advanceTimers(31000);
        await saving;
        await __flush(4);
        __assert(buffer.saved === "T0" && buffer.value === "T1", "timeout: draft and baseline kept");
        __assert(__serverFiles[path] === "T0", "timeout: no bytes persisted");
        __assert(__draft(path) && __draft(path).c === "T1", "timeout: draft persisted");
        __assert(__states.some(function (s) {
            return s.error && /timed out/i.test(s.text);
        }), "timeout: timeout surfaced");
        __handler = successHandler(path, "T1");
        await E.saveBuffer(buffer, false);
        __assert(__serverFiles[path] === "T1", "timeout: retry persisted bytes");
        __assert(buffer.saved === "T1" && !__draft(path), "timeout: retry cleared draft");
        E.closeBuffer(buffer.path);
        __handler = null;
    }

    async function conflictKeepsDraftAndRetries() {
        var path = "conflict.md";
        var buffer = await __open(path, "base");
        __edit(buffer, "mine");
        __advanceTimers(500);
        __serverFiles[path] = "disk";
        var postCalls = 0;
        __handler = function (url, method) {
            if (method === "GET") {
                return Promise.resolve(jsonResponse(200, {
                    success: true, path: path, project_id: "proj-1", content: "disk"
                }));
            }
            postCalls += 1;
            return Promise.resolve(jsonResponse(500, { success: false, error: "unexpected" }));
        };
        await E.saveBuffer(buffer, false);
        __assert(postCalls === 0, "conflict: write not attempted");
        __assert(buffer.conflict && buffer.conflict.disk === "disk", "conflict: prompt shown");
        __assert(buffer.saved === "base" && buffer.value === "mine", "conflict: draft and baseline kept");
        __assert(__draft(path) && __draft(path).c === "mine", "conflict: draft row kept");
        var useDisk = document.querySelector("[data-editor-use-disk]");
        __assert(useDisk && useDisk._listeners.click, "conflict: use-disk action exists");
        useDisk._listeners.click[0]();
        __assert(buffer.value === "disk" && buffer.saved === "disk", "conflict: disk version applied");
        __assert(!buffer.conflict && !__draft(path), "conflict: draft cleared with disk version");
        E.closeBuffer(buffer.path);
        __assert(!E.buffers[path], "conflict: clean tab closes");
        __handler = null;
    }

    globalThis.__RUN_4508 = async function () {
        try {
            await rejectionMatrix();
            await revertReconcilesDraftAndNotice();
            await editsDuringSaveStayUnsaved();
            await tabCloseAndIndependentDraft();
            await timeoutKeepsDraftAndRetrySucceeds();
            await conflictKeepsDraftAndRetries();
            globalThis.__RESULT_4508__ = JSON.stringify({ ok: true });
        } catch (error) {
            globalThis.__RESULT_4508__ = JSON.stringify({
                ok: false, error: String(error && error.stack ? error.stack : error)
            });
        }
    };
    globalThis.__RUN_4508();
})();
"####;
