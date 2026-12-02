(function (window, document) {
  "use strict";
  var N = document.__gb_mod_collab_comments;
  if (!N) return;
  var S = N.s;
  var state = N.state;
  var req = N.req;
  var schedule = N.schedule;
  var node = N.node;
  var esc = N.esc;
  var T = N.T;
  var HEARTBEAT_MS = N.HEARTBEAT_MS;
  function load() {
    if (!S.listEl || !state.resourceId) return;
    S.listEl.innerHTML = '<div class="gbc-loading">' +
      esc(T("comments-loading", "Loading comments…")) + '</div>';
    var qs = "/comments?resource_type=" + encodeURIComponent(state.resourceType) + "&resource_id=" + encodeURIComponent(state.resourceId);
    if (state.includeChildren) qs += "&include_children=true";
    req(qs)
      .then(function (items) {
        S.listEl.innerHTML = "";
        S.commentAuthors = [];
        var all = items || [];
        var seen = {};
        all.forEach(function (c) {
          if (c.author_name && !seen[c.author_name]) {
            seen[c.author_name] = true;
            S.commentAuthors.push({ author_id: c.author_id, author_name: c.author_name });
          }
        });
        // #3052 — the API returns a thread as its root plus `replies[]`, but
        // the list also carried each reply as a flat row, so a reply rendered
        // twice (nested and as a second root). Render only roots here.
        var ids = {};
        all.forEach(function (c) { ids[c.id] = true; });
        var nested = {};
        all.forEach(function (c) {
          (c.replies || []).forEach(function (r) { nested[r.id] = true; });
        });
        var visible = all.filter(function (c) {
          if (nested[c.id]) return false;
          if (c.parent_id && ids[c.parent_id]) return false;
          if (state.filter === "open") return !c.resolved;
          if (state.filter === "resolved") return !!c.resolved;
          return true;
        });
        if (!visible.length) {
          S.listEl.innerHTML = '<div class="gbc-empty">' +
            esc(state.filter === "resolved"
              ? T("comments-empty-resolved",
                "No resolved comments. Use @name to mention someone.")
              : T("comments-empty-open",
                "No open comments. Use @name to mention someone.")) + '</div>';
        } else {
          visible.forEach(function (c) { S.listEl.appendChild(node(c, false)); });
        }
        refreshMentionCandidates();
        loadPresence();
      })
      .catch(function (e) {
        S.listEl.innerHTML = '<div class="gbc-error">' +
          esc(T("comments-load-failed", "Failed to load comments: " + e.message,
            { error: e.message })) + "</div>";
      });
  }

  function loadPresence() {
    if (!S.presenceEl || !state.resourceId) return;
    req("/presence?resource_type=" + encodeURIComponent(state.resourceType) + "&resource_id=" + encodeURIComponent(state.resourceId))
      .then(function (items) {
        S.presenceUsers = items || [];
        refreshMentionCandidates();
        if (!items || !items.length) { S.presenceEl.style.display = "none"; S.presenceEl.textContent = ""; return; }
        var typing = items.filter(function (p) { return p.typing; });
        var names = items.map(function (p) { return p.user_name; });
        S.presenceEl.textContent = typing.length
          ? T("collab-presence-typing", "typing: { $names }", { names: names.join(", ") })
          : T("collab-presence-viewing", "viewing: { $names }", { names: names.join(", ") });
        S.presenceEl.style.display = "inline-block";
      })
      .catch(function (err) {
        /* Best-effort presence refresh. */
        console.debug("[gb-collab-comments] Presence fetch failed:", err);
      });
  }

  function sendPresence(typing) {
    if (!state.resourceId) return;
    req("/presence", {
      method: "POST",
      body: JSON.stringify({ resource_type: state.resourceType, resource_id: state.resourceId, typing: !!typing })
    }).catch(function () { /* presence is best-effort */ });
  }

  function heartbeat() {
    stopHeartbeat();
    if (!state.resourceId) return;
    S.heartbeatTimer = schedule(function () { sendPresence(S.typingSent); }, HEARTBEAT_MS);
  }

  function stopHeartbeat() {
    if (S.heartbeatTimer) { clearInterval(S.heartbeatTimer); S.heartbeatTimer = null; }
    S.typingSent = false;
  }

  function addComment(body, parentId) {
    var payload = { resource_type: state.resourceType, resource_id: state.resourceId, body: body };
    if (parentId) payload.parent_id = parentId;
    return req("/comments", { method: "POST", body: JSON.stringify(payload) });
  }

  function post() {
    if (!S.inputEl) return;
    var body = S.inputEl.value.trim();
    if (!body) return;
    var parentId = state.replyTo || null;
    S.inputEl.value = "";
    S.typingSent = false;
    if (state.replyTo) setReplyTarget(null);
    addComment(body, parentId)
      .then(function () {
        load();
        if (window.GBCollabA11y) {
          window.GBCollabA11y.announce(T("comments-added", "Comment added"));
        }
      })
      .catch(function (e) {
        notify(T("comments-post-failed", "Comment failed: " + e.message, { error: e.message }), "error");
      });
  }

  function react(commentId, emoji) {
    req("/comments/" + commentId + "/reactions", { method: "POST", body: JSON.stringify({ emoji: emoji }) })
      .then(load)
      .catch(function (e) {
        notify(T("comments-reaction-failed", "Reaction failed: " + e.message, { error: e.message }), "error");
      });
  }

  function del(commentId) {
    var remove = function () {
      req("/comments/" + commentId, { method: "DELETE" })
        .then(load)
        .catch(function (e) {
          notify(T("comments-delete-failed", "Delete failed: " + e.message, { error: e.message }), "error");
        });
    };
    if (window.WindowManager && window.WindowManager.confirmFloating) {
      window.WindowManager.confirmFloating(
        T("comments-delete-title", "Delete comment"),
        T("comments-delete-confirm", "Delete this comment?"),
        remove,
        null,
        T("action-delete", "Delete")
      );
    } else if ((window.GBModal || { confirm: confirm }).confirm(
      T("comments-delete-confirm", "Delete this comment?"))) {
      remove();
    }
  }

  // #3052 — replying used to raise a floating prompt from inside a click that
  // immediately dismissed it, so a reply could never be typed. The reply target
  // is now a state of the panel's own composer: the input focuses and its
  // placeholder names the target until the reply is posted or cancelled.
  function setReplyTarget(commentId) {
    state.replyTo = commentId || null;
    if (!S.inputEl) return;
    S.inputEl.placeholder = commentId
      ? T("comments-reply-prompt", "Reply to comment:")
      : T("comments-input-placeholder", "Add a comment…");
    if (commentId) S.inputEl.focus();
  }

  function reply(commentId) {
    setReplyTarget(commentId);
  }

  function resolve(commentId, resolved) {
    req("/comments/" + commentId + "/resolve", { method: "POST", body: JSON.stringify({ resolved: resolved }) })
      .then(function () {
        load();
        if (window.GBCollabA11y) {
          window.GBCollabA11y.announce(resolved
            ? T("comments-resolved-announce", "Comment resolved")
            : T("comments-reopened-announce", "Comment reopened"));
        }
      })
      .catch(function (e) {
        notify(T("comments-resolve-failed", "Resolve failed: " + e.message, { error: e.message }), "error");
      });
  }

  function markRead() {
    if (!state.resourceId) return;
    req("/comments/read", {
      method: "POST",
      body: JSON.stringify({ resource_type: state.resourceType, resource_id: state.resourceId })
    }).then(function () { if (S.badgeRefreshFn) S.badgeRefreshFn(); }).catch(function (err) {
      /* Best-effort read marker; unread state can refresh later. */
      console.debug("[gb-collab-comments] Mark-read failed:", err);
    });
  }

  function notify(msg, type) {
    if (typeof state.notify === "function") { state.notify(msg, type); return; }
    // Minimal fallback toast.
    var t = document.createElement("div");
    t.style.cssText = "position:fixed;bottom:24px;right:24px;z-index:var(--z-blocker);padding:10px 16px;border-radius:8px;color:#fff;font-size:13px;box-shadow:0 4px 12px rgba(0,0,0,.3);background:" + (type === "error" ? "#ef4444" : "#3b82f6");
    t.textContent = msg;
    document.body.appendChild(t);
    setTimeout(function () { t.remove(); }, 4000);
  }

  // Merge active presence users with the thread's authors into the
  // autocomplete candidate list (deduplicated by display name).
  function refreshMentionCandidates() {
    var seen = {};
    var out = [];
    function add(id, name) {
      if (!name || seen[name]) return;
      seen[name] = true;
      out.push({ id: id || name, name: name });
    }
    S.presenceUsers.forEach(function (p) { add(p.user_id, p.user_name); });
    S.commentAuthors.forEach(function (a) { add(a.author_id, a.author_name); });
    S.mentionCandidates = out;
  }

  // The partial @token being typed at the caret, or null when not mentioning.
  function currentMentionToken() {
    if (!S.inputEl) return null;
    var value = S.inputEl.value;
    var pos = S.inputEl.selectionStart == null ? value.length : S.inputEl.selectionStart;
    var before = value.slice(0, pos);
    var at = before.lastIndexOf("@");
    if (at === -1) return null;
    var partial = before.slice(at + 1);
    if (!/^[\w.@-]*$/.test(partial)) return null;
    return { at: at, partial: partial };
  }

  function hideMentions() {
    if (S.mentionBox) { S.mentionBox.style.display = "none"; S.mentionBox.innerHTML = ""; }
    S.mentionItems = [];
    S.mentionIndex = -1;
    S.activeMention = null;
  }

  function highlightMention(idx) {
    if (!S.mentionBox) return;
    var children = S.mentionBox.children;
    for (var i = 0; i < children.length; i++) {
      children[i].style.background = i === idx ? "#334155" : "none";
    }
  }

  function renderMentions(token) {
    if (!S.mentionBox) return;
    var lower = token.partial.toLowerCase();
    var matches = S.mentionCandidates.filter(function (c) {
      return c.name.toLowerCase().indexOf(lower) === 0;
    }).slice(0, 8);
    if (!matches.length) { hideMentions(); return; }
    S.mentionBox.innerHTML = "";
    S.mentionItems = [];
    matches.forEach(function (c) {
      var b = document.createElement("button");
      b.type = "button";
      b.className = "gbc-mention-item";
      b.textContent = c.name;
      b.style.cssText = "display:block;width:100%;text-align:left;background:none;border:none;color:#f8fafc;font-size:13px;padding:8px 12px;cursor:pointer;";
      b.addEventListener("mouseover", function () {
        S.mentionIndex = S.mentionItems.indexOf(b);
        highlightMention(S.mentionIndex);
      });
      b.addEventListener("pointerdown", function (e) { e.preventDefault(); applyMention(token.at, c.name); });
      S.mentionBox.appendChild(b);
      S.mentionItems.push(b);
    });
    S.activeMention = token;
    S.mentionIndex = 0;
    highlightMention(0);
    S.mentionBox.style.display = "block";
  }

  function selectMentionIndex() {
    if (S.mentionIndex < 0 || S.mentionIndex >= S.mentionItems.length || !S.activeMention) return false;
    applyMention(S.activeMention.at, S.mentionItems[S.mentionIndex].textContent);
    return true;
  }

  function applyMention(at, name) {
    if (!S.inputEl) return;
    var value = S.inputEl.value;
    var pos = S.inputEl.selectionStart == null ? value.length : S.inputEl.selectionStart;
    var newValue = value.slice(0, at) + "@" + name + " " + value.slice(pos);
    S.inputEl.value = newValue;
    var caret = at + name.length + 2; // after "@name "
    S.inputEl.focus();
    try { S.inputEl.setSelectionRange(caret, caret); } catch (_) { window.gbLogError ? gbLogError(_, "applyMention") : console.error("applyMention", _); }
    hideMentions();
  }


  N.load = load;
  N.loadPresence = loadPresence;
  N.sendPresence = sendPresence;
  N.heartbeat = heartbeat;
  N.stopHeartbeat = stopHeartbeat;
  N.addComment = addComment;
  N.post = post;
  N.react = react;
  N.del = del;
  N.reply = reply;
  N.setReplyTarget = setReplyTarget;
  N.resolve = resolve;
  N.markRead = markRead;
  N.notify = notify;
  N.refreshMentionCandidates = refreshMentionCandidates;
  N.currentMentionToken = currentMentionToken;
  N.hideMentions = hideMentions;
  N.highlightMention = highlightMention;
  N.renderMentions = renderMentions;
  N.selectMentionIndex = selectMentionIndex;
  N.applyMention = applyMention;
})(window, document);
