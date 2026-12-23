(function () {
    "use strict";

    var MM = window.GBMeetMessaging;

    MM.openThread = function (rootId) {
        if (!rootId || !MM.state.roomId) return;
        MM.state.threadRoot = rootId;
        MM.state.threadMessages = [];
        document.getElementById("mm-thread-list")?.replaceChildren();
        var input = document.getElementById("mm-thread-input");
        if (input) input.value = MM.loadDraft(MM.state.roomId, MM.state.threadRoot);
        var panel = document.getElementById("mm-thread");
        if (panel) panel.hidden = false;
        var app = document.getElementById("meet-messaging");
        if (app) app.classList.add("mm-thread-open");
        MM.closeSearch();
        MM.refreshThread().catch(function (error) {
            MM.setStatus(MM.errorText(error));
        });
    };

    MM.closeThread = function () {
        MM.state.threadRoot = null;
        MM.state.threadMessages = [];
        var panel = document.getElementById("mm-thread");
        if (panel) panel.hidden = true;
        var app = document.getElementById("meet-messaging");
        if (app) app.classList.remove("mm-thread-open");
        var list = document.getElementById("mm-thread-list");
        if (list) list.innerHTML = "";
    };

    var revision = 0;
    MM.refreshThread = function () {
        if (!MM.state.threadRoot || !MM.state.roomId) return Promise.resolve();
        var request = ++revision, thread = MM.state.threadRoot, active = MM.composerKey();
        return MM.api(
            "/" +
                MM.state.roomId +
                "/messages?thread_root_id=" +
                encodeURIComponent(MM.state.threadRoot)
        )
            .then(function (messages) {
                if (request !== revision || active !== MM.composerKey() || thread !== MM.state.threadRoot) return;
                MM.state.threadMessages = Array.isArray(messages) ? messages : [];
                renderThread();
            });
    };

    function renderThread() {
        var list = document.getElementById("mm-thread-list");
        if (!list) return;
        list.innerHTML = "";
        if (!MM.state.threadMessages.length) {
            var empty = document.createElement("p");
            empty.className = "mm-empty";
            empty.textContent = MM.t("meet-msg-empty-thread", "No replies yet");
            list.appendChild(empty);
        }
        MM.state.threadMessages.forEach(function (message) {
            var item = document.createElement("li");
            item.className = "mm-thread-message" + (message.is_deleted ? " is-deleted" : "");
            var author = document.createElement("span");
            author.className = "mm-author";
            author.textContent = message.sender_name;
            var text = document.createElement("div");
            text.className = "mm-thread-text";
            text.textContent = message.is_deleted
                ? MM.t("meet-msg-deleted", "Message deleted")
                : message.content;
            item.appendChild(author);
            item.appendChild(text);
            list.appendChild(item);
        });
        updateFollowState();
    }

    MM.threadMuted = false;

    MM.setThreadMuted = function (muted) {
        if (!MM.state.roomId || !MM.state.threadRoot) return;
        MM.api(
            "/" +
                MM.state.roomId +
                "/threads/" +
                MM.state.threadRoot +
                "/follow",
            { method: "POST", body: JSON.stringify({ muted: muted }) }
        )
            .then(function () {
                MM.threadMuted = muted;
                updateFollowState();
            })
            .catch(function (error) {
                MM.setStatus(MM.errorText(error));
            });
    };

    function updateFollowState() {
        var follow = document.getElementById("mm-thread-follow");
        var mute = document.getElementById("mm-thread-mute");
        if (follow) {
            follow.textContent = MM.t("meet-msg-follow", "Follow thread");
            follow.hidden = MM.threadMuted;
            if (follow.dataset.bound !== "1") {
                follow.dataset.bound = "1";
                follow.addEventListener("click", function () {
                    MM.setThreadMuted(false);
                });
            }
        }
        if (mute) {
            mute.textContent = MM.threadMuted
                ? MM.t("meet-msg-muted", "Muted")
                : MM.t("meet-msg-mute", "Mute thread");
            mute.setAttribute("aria-pressed", MM.threadMuted ? "true" : "false");
            if (mute.dataset.bound !== "1") {
                mute.dataset.bound = "1";
                mute.addEventListener("click", function () {
                    MM.setThreadMuted(!MM.threadMuted);
                });
            }
        }
    }

    MM.runSearch = function (query) {
        var term = (query || "").trim();
        var results = document.getElementById("mm-search-results");
        var close = document.getElementById("mm-close-search");
        if (!results) return Promise.resolve();
        if (!term) {
            MM.closeSearch();
            return Promise.resolve();
        }
        return MM.api(
            "/" +
                MM.state.roomId +
                "/search?query=" +
                encodeURIComponent(term) +
                "&limit=50" +
                (MM.state.channelId ? "&channel_id=" + encodeURIComponent(MM.state.channelId) : "")
        )
            .then(function (messages) {
                results.hidden = false;
                if (close) close.hidden = false;
                results.innerHTML = "";
                if (!Array.isArray(messages) || !messages.length) {
                    var empty = document.createElement("p");
                    empty.className = "mm-empty";
                    empty.textContent = MM.t("meet-msg-search-empty", "No messages found");
                    results.appendChild(empty);
                    return;
                }
                messages.forEach(function (message) {
                    var row = document.createElement("button");
                    row.type = "button";
                    row.className = "mm-search-row";
                    row.innerHTML =
                        '<span class="mm-search-author">' +
                        MM.escape(message.sender_name) +
                        "</span>" +
                        '<span class="mm-search-text">' +
                        MM.escape(message.content) +
                        "</span>";
                    row.addEventListener("click", function () {
                        MM.closeSearch();
                        if (message.thread_root_id) {
                            MM.openThread(message.thread_root_id);
                            return;
                        }
                        var target = document.querySelector(
                            '[data-message-id="' + message.id + '"]'
                        );
                        if (target) {
                            target.classList.add("is-highlighted");
                            target.scrollIntoView({ block: "center" });
                        }
                    });
                    results.appendChild(row);
                });
            })
            .catch(function (error) {
                results.hidden = false;
                if (close) close.hidden = false;
                results.innerHTML = "";
                var failure = document.createElement("p");
                failure.className = "mm-empty";
                failure.textContent = MM.errorText(error);
                results.appendChild(failure);
            });
    };

    MM.closeSearch = function () {
        var results = document.getElementById("mm-search-results");
        var close = document.getElementById("mm-close-search");
        var input = document.getElementById("mm-search");
        if (results) {
            results.hidden = true;
            results.innerHTML = "";
        }
        if (close) close.hidden = true;
        if (input) input.value = "";
    };
})();
