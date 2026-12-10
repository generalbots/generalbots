(function () {
    "use strict";

    var MM = window.GBMeetMessaging;
    MM.state.pendingAttachments = [];

    MM.loadIdentity = function () {
        var token =
            window.localStorage.getItem("gb-access-token") ||
            window.sessionStorage.getItem("gb-access-token");
        var headers = token ? { Authorization: "Bearer " + token } : {};
        return fetch("/api/auth/me", { headers: headers, credentials: "same-origin" })
            .then(function (response) {
                return response.ok ? response.json() : null;
            })
            .then(function (me) {
                MM.state.me = me || null;
            })
            .catch(function () {
                MM.state.me = null;
            });
    };

    function isMine(message) {
        var me = MM.state.me;
        if (!me || !message) return false;
        var id = me.user_id || me.id || me.sub;
        return !!id && String(id) === String(message.sender_id);
    }

    function highlightMentions(container, text) {
        var safe = MM.escape(text);
        var html = safe.replace(
            /(^|[\s(])@([A-Za-z0-9_.\-]{1,64})/g,
            function (match, lead, name) {
                return lead + '<mark class="mm-mention">@' + name + "</mark>";
            }
        );
        container.innerHTML = html;
    }

    MM.loadMessages = function () {
        if (!MM.state.roomId) return Promise.resolve();
        return MM.api("/" + MM.state.roomId + "/messages")
            .then(function (messages) {
                MM.state.messages = Array.isArray(messages) ? messages : [];
                MM.renderMessages();
                restoreDraft();
            })
            .catch(function (error) {
                MM.setStatus(MM.errorText(error));
                throw error;
            });
    };

    function restoreDraft() {
        var input = document.getElementById("mm-input");
        if (!input || !MM.state.roomId) return;
        var draft = MM.loadDraft(MM.state.roomId, null);
        if (draft && !input.value) {
            input.value = draft;
            MM.setStatus(MM.t("meet-msg-draft-restored", "Draft restored"));
        }
    }

    MM.renderMessages = function () {
        var list = document.getElementById("mm-messages");
        if (!list) return;
        list.innerHTML = "";
        if (!MM.state.messages.length) {
            var empty = document.createElement("li");
            empty.className = "mm-empty";
            empty.textContent = MM.t("meet-msg-empty", "No messages yet");
            list.appendChild(empty);
            return;
        }
        MM.state.messages.forEach(function (message) {
            list.appendChild(MM.messageItem(message));
        });
        list.scrollTop = list.scrollHeight;
    };

    MM.messageItem = function (message) {
        var item = document.createElement("li");
        item.className = "mm-message" + (message.is_deleted ? " is-deleted" : "");
        item.dataset.messageId = message.id;

        var head = document.createElement("div");
        head.className = "mm-message-head";
        var author = document.createElement("span");
        author.className = "mm-author";
        author.textContent = message.sender_name;
        if (typeof MM.presenceDot === "function") {
            var dot = MM.presenceDot(message.sender_id);
            if (dot) author.insertBefore(dot, author.firstChild);
        }
        head.appendChild(author);
        if (message.sender_kind && message.sender_kind !== "user") {
            var badge = document.createElement("span");
            badge.className = "mm-bot-badge is-" + message.sender_kind;
            badge.textContent = message.sender_badge ||
                (message.sender_kind === "app" ? "APP" : "BOT");
            head.appendChild(badge);
        }
        var time = document.createElement("time");
        time.className = "mm-time";
        time.dateTime = message.created_at;
        time.textContent = MM.formatTime(message.created_at);
        head.appendChild(time);
        if (message.is_edited && !message.is_deleted) {
            var edited = document.createElement("span");
            edited.className = "mm-edited";
            edited.textContent = MM.t("meet-msg-edited", "edited");
            head.appendChild(edited);
        }
        if (typeof MM.pinnedChip === "function") {
            var pinnedChip = MM.pinnedChip(message);
            if (pinnedChip) head.appendChild(pinnedChip);
        }
        item.appendChild(head);

        var body = document.createElement("div");
        body.className = "mm-body";
        if (message.is_deleted) {
            body.textContent = MM.t("meet-msg-deleted", "Message deleted");
        } else {
            highlightMentions(body, message.content);
        }
        item.appendChild(body);

        if (!message.is_deleted && message.attachments && message.attachments.length) {
            item.appendChild(attachmentList(message.attachments));
        }
        if (message.reactions && message.reactions.length) {
            item.appendChild(reactionRow(message));
        }
        item.appendChild(actionRow(message));
        return item;
    };

    function attachmentList(attachments) {
        var wrap = document.createElement("div");
        wrap.className = "mm-attachments";
        attachments.forEach(function (reference) {
            var chip = document.createElement("span");
            chip.className = "mm-attachment";
            chip.title = reference;
            var parts = String(reference).split("/");
            chip.textContent = parts[parts.length - 1] || reference;
            wrap.appendChild(chip);
        });
        return wrap;
    }

    function reactionRow(message) {
        var row = document.createElement("div");
        row.className = "mm-reactions";
        var summary = message.reaction_summary && message.reaction_summary.length
            ? message.reaction_summary
            : [];
        summary.forEach(function (reaction) {
            var button = document.createElement("button");
            button.type = "button";
            button.className = "mm-reaction";
            button.textContent = reaction.reaction + " " + reaction.count;
            button.addEventListener("click", function () {
                MM.react(message.id, reaction.reaction);
            });
            row.appendChild(button);
        });
        return row;
    }

    function actionRow(message) {
        var row = document.createElement("div");
        row.className = "mm-actions";
        if (!message.is_deleted) {
            if (!message.thread_root_id) {
                var reply = document.createElement("button");
                reply.type = "button";
                reply.className = "mm-btn-link";
                reply.textContent = MM.t("meet-msg-reply", "Reply");
                reply.addEventListener("click", function () {
                    MM.openThread(message.id);
                });
                row.appendChild(reply);
                if (message.reply_count > 0) {
                    var count = document.createElement("button");
                    count.type = "button";
                    count.className = "mm-btn-link mm-replies";
                    count.textContent =
                        message.reply_count +
                        " " +
                        MM.t("meet-msg-replies", "replies");
                    count.addEventListener("click", function () {
                        MM.openThread(message.id);
                    });
                    row.appendChild(count);
                }
                if (typeof MM.threadUnread === "function") {
                    var unread = MM.threadUnread(message.id);
                    if (unread > 0) {
                        var unreadChip = document.createElement("span");
                        unreadChip.className = "mm-badge mm-badge-mention";
                        unreadChip.textContent =
                            unread + " " + MM.t("meet-msg-thread-unread", "unread replies");
                        row.appendChild(unreadChip);
                    }
                }
            }
            var quick = document.createElement("button");
            quick.type = "button";
            quick.className = "mm-btn-link";
            quick.textContent = MM.t("meet-msg-reaction", "React");
            quick.addEventListener("click", function () {
                MM.react(message.id, "👍");
            });
            row.appendChild(quick);
            if (typeof MM.pinAction === "function") {
                var pinButton = MM.pinAction(message);
                if (pinButton) row.appendChild(pinButton);
            }
        }
        if (isMine(message) && !message.is_deleted) {
            var edit = document.createElement("button");
            edit.type = "button";
            edit.className = "mm-btn-link";
            edit.textContent = MM.t("meet-msg-edit", "Edit");
            edit.addEventListener("click", function () {
                startEdit(message);
            });
            row.appendChild(edit);
            var remove = document.createElement("button");
            remove.type = "button";
            remove.className = "mm-btn-link mm-danger";
            remove.textContent = MM.t("meet-msg-delete", "Delete");
            remove.addEventListener("click", function () {
                confirmDelete(remove, message);
            });
            row.appendChild(remove);
        }
        return row;
    }

    function startEdit(message) {
        var item = document.querySelector('[data-message-id="' + message.id + '"]');
        if (!item) return;
        var body = item.querySelector(".mm-body");
        if (!body) return;
        var form = document.createElement("form");
        form.className = "mm-edit";
        var area = document.createElement("textarea");
        area.value = message.content;
        area.rows = 2;
        var save = document.createElement("button");
        save.type = "submit";
        save.className = "mm-btn";
        save.textContent = MM.t("meet-msg-save", "Save");
        form.appendChild(area);
        form.appendChild(save);
        form.addEventListener("submit", function (event) {
            event.preventDefault();
            MM.api("/" + MM.state.roomId + "/messages/" + message.id + "/edit", {
                method: "POST",
                body: JSON.stringify({ content: area.value })
            })
                .then(function () {
                    return MM.loadMessages();
                })
                .catch(function (error) {
                    MM.setStatus(MM.errorText(error));
                });
        });
        body.replaceWith(form);
        area.focus();
    }

    function confirmDelete(button, message) {
        if (button.dataset.armed !== "1") {
            button.dataset.armed = "1";
            button.textContent = MM.t("meet-msg-confirm-delete", "Confirm delete?");
            return;
        }
        MM.api("/" + MM.state.roomId + "/messages/" + message.id + "/delete", {
            method: "POST",
            body: JSON.stringify({})
        })
            .then(function (result) {
                if (result && result.retained_attachments && result.retained_attachments.length) {
                    MM.setStatus(
                        MM.t(
                            "meet-msg-files-retained",
                            "Files kept in Drive after the delete"
                        )
                    );
                }
                return MM.loadMessages();
            })
            .catch(function (error) {
                MM.setStatus(MM.errorText(error));
            });
    }

    MM.react = function (messageId, reaction) {
        return MM.api("/" + MM.state.roomId + "/messages/" + messageId + "/react", {
            method: "POST",
            body: JSON.stringify({ reaction: reaction })
        })
            .then(function () {
                return MM.loadMessages();
            })
            .catch(function (error) {
                MM.setStatus(MM.errorText(error));
            });
    };

    MM.send = function (text, threadRoot, replyTo) {
        var content = (text || "").trim();
        var attachments = MM.state.pendingAttachments.slice();
        if (!content && !attachments.length) {
            MM.setStatus(MM.t("meet-error-empty-body", "Write a message first"));
            return Promise.resolve();
        }
        if (MM.state.sending) return Promise.resolve();
        MM.state.sending = true;
        MM.setStatus(MM.t("meet-msg-sending", "Sending…"));
        var payload = {
            content: content,
            attachments: attachments,
            channel_id: MM.state.channelId || null,
            client_message_id: makeClientId(),
            reply_to: replyTo || null,
            thread_root_id: threadRoot || null
        };
        return MM.api("/" + MM.state.roomId + "/messages", {
            method: "POST",
            body: JSON.stringify(payload)
        })
            .then(function () {
                MM.state.pendingAttachments = [];
                MM.clearDraft(MM.state.roomId, threadRoot || null);
                MM.setStatus("");
                MM.loadMentionCount();
                if (threadRoot) {
                    return MM.refreshThread().then(function () {
                        return MM.loadMessages();
                    });
                }
                return MM.loadMessages();
            })
            .catch(function (error) {
                MM.setStatus(MM.errorText(error));
            })
            .then(function () {
                MM.state.sending = false;
            });
    };

    function makeClientId() {
        if (window.crypto && typeof window.crypto.randomUUID === "function") {
            return window.crypto.randomUUID();
        }
        return String(Date.now()) + "-" + Math.random().toString(16).slice(2);
    }

    MM.uploadFiles = function (files) {
        if (!files || !files.length || !MM.state.roomId) return Promise.resolve();
        MM.setStatus(MM.t("meet-msg-attachment-uploading", "Uploading…"));
        var bot = window.__INITIAL_BOT_NAME__ || window.__BOT_NAME__ || "default";
        var bucket = bot + ".gbai";
        var jobs = Array.prototype.map.call(files, function (file) {
            return MM.readBase64(file).then(function (encoded) {
                var safeName = String(file.name || "file").replace(/[^\w.\-]+/g, "_");
                var path = "meet/" + MM.state.roomId + "/" + Date.now() + "-" + safeName;
                return fetch("/api/files/write", {
                    method: "POST",
                    credentials: "same-origin",
                    headers: MM.authHeaders({ "Content-Type": "application/json" }),
                    body: JSON.stringify({ bucket: bucket, path: path, content: encoded })
                }).then(function (response) {
                    if (!response.ok) throw new Error("upload_refused");
                    MM.state.pendingAttachments.push(bucket + "/" + path);
                });
            });
        });
        return Promise.all(jobs)
            .then(function () {
                MM.setStatus(
                    MM.state.pendingAttachments.length +
                        " " +
                        MM.t("meet-msg-attachments-ready", "attachment(s) ready")
                );
            })
            .catch(function () {
                MM.setStatus(MM.t("meet-msg-attachment-failed", "Upload failed"));
            });
    };

    MM.suggestMentions = function (input) {
        var menu = document.getElementById("mm-mention-menu");
        if (!menu) return;
        var value = input.value.slice(0, input.selectionStart || input.value.length);
        var match = /(^|\s)@([A-Za-z0-9_.\-]*)$/.exec(value);
        if (!match) {
            menu.hidden = true;
            menu.innerHTML = "";
            return;
        }
        var term = match[2].toLowerCase();
        var names = ["channel"].concat(
            MM.state.members.map(function (member) {
                return member.display_name || member.username;
            })
        );
        var unique = names.filter(function (name, index) {
            return name && names.indexOf(name) === index;
        });
        var filtered = unique.filter(function (name) {
            return name.toLowerCase().indexOf(term) === 0;
        });
        if (!filtered.length) {
            menu.hidden = true;
            menu.innerHTML = "";
            return;
        }
        menu.innerHTML = "";
        filtered.slice(0, 6).forEach(function (name) {
            var button = document.createElement("button");
            button.type = "button";
            button.className = "mm-mention-option";
            button.textContent = "@" + name;
            button.addEventListener("click", function () {
                var start = input.value.lastIndexOf("@");
                input.value = input.value.slice(0, start) + "@" + name + " ";
                input.focus();
                menu.hidden = true;
                menu.innerHTML = "";
            });
            menu.appendChild(button);
        });
        menu.hidden = false;
    };
})();
