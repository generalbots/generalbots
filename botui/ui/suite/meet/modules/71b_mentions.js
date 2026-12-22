"use strict";

(function () {
    var MM = window.GBMeetMessaging;
    var revision = 0;

    MM.loadMentionCount = function () {
        var active = MM.sessionKey(), request = ++revision;
        return MM.request("/api/meet/mentions?unread=true")
            .then(function (response) {
                return response.ok ? response.json() : [];
            })
            .then(function (items) {
                if (active !== MM.sessionKey() || request !== revision) return;
                MM.state.mentions = Array.isArray(items) ? items : [];
                var badge = document.getElementById("mm-mentions-count");
                if (!badge) return;
                badge.textContent = String(MM.state.mentions.length);
                badge.hidden = MM.state.mentions.length === 0;
            })
            .catch(function (error) {
                void error;
            });
    };

    MM.toggleMentions = function () {
        var panel = document.getElementById("mm-mentions-panel");
        if (!panel) return;
        if (!panel.hidden) {
            MM.closeMentions();
            return;
        }
        panel.hidden = false;
        panel.innerHTML = "";
        if (!MM.state.mentions.length) {
            var empty = document.createElement("p");
            empty.className = "mm-empty";
            empty.textContent = MM.t("meet-msg-no-mentions", "No mentions");
            panel.appendChild(empty);
            return;
        }
        var active = MM.sessionKey();
        MM.state.mentions.forEach(function (item) {
            var row = document.createElement("button");
            row.type = "button";
            row.className = "mm-mention-row";
            row.innerHTML =
                '<span class="mm-mention-room">' +
                MM.escape(item.conversation_name) +
                "</span><span class=\"mm-mention-text\">" +
                MM.escape(item.content || "") +
                "</span>";
            row.addEventListener("click", function () {
                if (active !== MM.sessionKey() || !row.isConnected) return;
                revision++;
                MM.request("/api/meet/mentions/" + encodeURIComponent(item.id) + "/read", {
                    method: "POST",
                    credentials: "same-origin",
                    headers: { "Content-Type": "application/json" },
                    body: "{}"
                }).catch(function (error) {
                    void error;
                });
                MM.state.mentions = MM.state.mentions.filter(function (other) {
                    return other.id !== item.id;
                });
                var badge = document.getElementById("mm-mentions-count");
                if (badge) {
                    badge.textContent = String(MM.state.mentions.length);
                    badge.hidden = MM.state.mentions.length === 0;
                }
                MM.selectRoom(item.conversation_id);
            });
            panel.appendChild(row);
        });
    };

    MM.closeMentions = function () {
        var panel = document.getElementById("mm-mentions-panel");
        if (panel) panel.hidden = true;
    };
})();
