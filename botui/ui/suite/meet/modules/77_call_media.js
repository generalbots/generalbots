(function () {
    "use strict";

    var MM = window.GBMeetMessaging;
    if (!MM) return;

    function el(id) {
        return document.getElementById(id);
    }
    function t(key, fallback) {
        return MM.t(key, fallback);
    }
    function state() {
        return MM.callState || { call: null, waiting: [], link: null, timer: null };
    }

    MM.bindCallMedia = function () {
        bind("mm-call-link", copyLink);
        bind("mm-call-record", toggleRecording);
        bind("mm-call-transcript", requestTranscript);
    };
    function bind(id, handler) {
        var node = el(id);
        if (node) node.addEventListener("click", handler);
    }

    MM.renderCallMedia = function () {
        var call = state().call;
        var host = MM.callIsHost();
        var consent = el("mm-call-consent-wrap");
        var record = el("mm-call-record");
        var transcript = el("mm-call-transcript");
        var linkField = el("mm-call-link-field");
        if (consent) consent.hidden = !call || !host;
        if (record) {
            record.hidden = !call || !host;
            var live = call && call.recording && call.recording.status === "recording";
            record.textContent = live
                ? t("meet-call-recording-stop", "Stop recording")
                : t("meet-call-recording-start", "Record");
        }
        if (transcript) {
            var stopped = call && call.recording && call.recording.status === "stopped";
            transcript.hidden = !call || !host || !stopped;
        }
        if (linkField) linkField.hidden = !state().link;
    };

    MM.runCallTimer = function () {
        var current = state();
        if (current.timer) {
            clearInterval(current.timer);
            current.timer = null;
        }
        var node = el("mm-call-timer");
        if (!node) return;
        var recording = current.call && current.call.recording;
        var started = recording && recording.status === "recording" ? recording.started_at : null;
        if (!started) {
            node.hidden = true;
            node.textContent = "";
            return;
        }
        node.hidden = false;
        node.textContent = label(started);
        current.timer = setInterval(function () {
            var live = state().call && state().call.recording;
            if (!live || live.status !== "recording") {
                clearInterval(current.timer);
                current.timer = null;
                node.hidden = true;
                return;
            }
            node.textContent = label(started);
        }, 1000);
    };

    function label(startedAt) {
        var start = startedAt ? new Date(startedAt).getTime() : 0;
        var total = start ? Math.max(0, Math.floor((Date.now() - start) / 1000)) : 0;
        var pad = function (n) {
            return n < 10 ? "0" + n : String(n);
        };
        var h = Math.floor(total / 3600);
        var m = Math.floor((total % 3600) / 60);
        var s = total % 60;
        return t("meet-call-recording-on", "Recording") + " " + (h > 0 ? pad(h) + ":" : "") + pad(m) + ":" + pad(s);
    }

    MM.loadWaiting = function () {
        var call = state().call;
        var box = el("mm-call-waiting");
        if (!call || !box || !MM.callIsHost()) {
            state().waiting = [];
            if (box) {
                box.hidden = true;
                box.innerHTML = "";
            }
            return Promise.resolve([]);
        }
        return MM.api(MM.callPath("/" + call.id + "/waiting"))
            .then(function (items) {
                state().waiting = Array.isArray(items) ? items : [];
                MM.renderWaiting();
                return state().waiting;
            })
            .catch(function () {
                state().waiting = [];
                MM.renderWaiting();
                return [];
            });
    };

    MM.renderWaiting = function () {
        var box = el("mm-call-waiting");
        if (!box) return;
        box.innerHTML = "";
        var waiting = state().waiting || [];
        if (!state().call || !MM.callIsHost() || !waiting.length) {
            box.hidden = true;
            return;
        }
        box.hidden = false;
        var title = document.createElement("div");
        title.className = "mm-call-waiting-title";
        title.textContent = t("meet-call-waiting-title", "Waiting to join");
        box.appendChild(title);
        waiting.forEach(function (request) {
            var row = document.createElement("div");
            row.className = "mm-call-waiting-row";
            var name = document.createElement("span");
            name.className = "mm-call-waiting-name";
            name.textContent = request.display_name || request.user_id;
            row.appendChild(name);
            row.appendChild(decisionButton(request, "admit", t("meet-call-admit", "Admit")));
            row.appendChild(decisionButton(request, "deny", t("meet-call-deny", "Deny")));
            box.appendChild(row);
        });
    };

    function decisionButton(request, decision, text) {
        var button = document.createElement("button");
        button.type = "button";
        button.className = "mm-btn-link";
        button.textContent = text;
        button.addEventListener("click", function () {
            MM.api(MM.callPath("/" + state().call.id + "/waiting/" + request.id + "/" + decision), {
                method: "POST"
            })
                .then(function () {
                    MM.callStatus(
                        decision === "admit"
                            ? t("meet-call-admitted", "Participant admitted")
                            : t("meet-call-denied", "Participant denied")
                    );
                    return MM.loadCall();
                })
                .catch(function (error) {
                    MM.callStatus(MM.errorText(error), true);
                });
        });
        return button;
    }

    function copyLink() {
        var call = state().call;
        if (!call) return;
        MM.api(MM.callPath("/" + call.id + "/link"), { method: "POST", body: "{}" })
            .then(function (issued) {
                var url = window.location.origin + issued.url;
                state().link = url;
                var field = el("mm-call-link-field");
                if (field) {
                    field.hidden = false;
                    field.value = url;
                    field.select();
                }
                var copied = writeClipboard(url);
                MM.callStatus(
                    copied
                        ? t("meet-call-link-copied", "Join link copied")
                        : t("meet-call-link-failed", "Copy the link from the field"),
                    !copied
                );
            })
            .catch(function (error) {
                MM.callStatus(MM.errorText(error), true);
            });
    }

    function writeClipboard(text) {
        try {
            if (navigator.clipboard && navigator.clipboard.writeText) {
                navigator.clipboard.writeText(text).catch(function () {
                    void 0;
                });
                return true;
            }
        } catch (error) {
            void error;
        }
        return false;
    }

    function toggleRecording() {
        var call = state().call;
        if (!call) return;
        var live = call.recording && call.recording.status === "recording";
        var consent = el("mm-call-consent");
        if (!live && consent && !consent.checked) {
            MM.callStatus(t("meet-call-consent-required", "Confirm everyone is informed before recording"));
            return;
        }
        var suffix = live ? "/recording/stop" : "/recording/start";
        MM.api(MM.callPath("/" + call.id + suffix), {
            method: "POST",
            body: JSON.stringify(live ? {} : { consent: true })
        })
            .then(function () {
                MM.callStatus(
                    live
                        ? t("meet-call-recording-saved", "Recording stopped")
                        : t("meet-call-recording-started", "Recording started")
                );
                return MM.loadCall();
            })
            .catch(function (error) {
                MM.callStatus(MM.errorText(error), true);
            });
    }

    function requestTranscript() {
        var call = state().call;
        if (!call) return;
        MM.api(MM.callPath("/" + call.id + "/recording/transcript"), {
            method: "POST",
            body: JSON.stringify({ language: "en-US" })
        })
            .then(function (recording) {
                var artifact = recording && recording.transcript_artifact;
                MM.callStatus(
                    artifact
                        ? t("meet-call-transcript-ready", "Transcript artifact:") + " " + artifact
                        : t("meet-call-transcript-pending", "Transcript queued")
                );
                return MM.loadCall();
            })
            .catch(function (error) {
                MM.callStatus(MM.errorText(error), true);
            });
    }
})();
