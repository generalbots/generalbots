"use strict";

// #3719 — what authorized participants may see about one another.
//
// Presence, cursor, typing, activity and comment metadata are separate
// permissions from "may open the document". This module is the single client
// policy: the collaboration socket, presence overlays, activity panel and
// comment panel all ask it before rendering or sending peer metadata.
//
// The default is deliberately permissive: a document with no classification
// metadata keeps the historical collaboration behaviour. A classified
// document narrows the audience; it never broadens it. The server is expected
// to enforce the same audience before it broadcasts, so this module is a
// rendering/sending guard, not the only line of defence.
(function (window) {
  var LEVELS = {
    unclassified: { presence: "full", cursor: true, selection: true, typing: "full", follow: true, activity: "full", comments: "full", mentions: true, colors: true },
    public: { presence: "full", cursor: true, selection: true, typing: "full", follow: true, activity: "full", comments: "full", mentions: true, colors: true },
    internal: { presence: "full", cursor: true, selection: true, typing: "full", follow: true, activity: "full", comments: "full", mentions: true, colors: true },
    confidential: { presence: "coarse", cursor: false, selection: false, typing: "aggregate", follow: false, activity: "aggregate", comments: "minimal", mentions: false, colors: false },
    restricted: { presence: "count", cursor: false, selection: false, typing: "none", follow: false, activity: "none", comments: "minimal", mentions: false, colors: false }
  };

  var ROLES = {
    owner: { presence: "full", cursor: true, selection: true, typing: "full", follow: true, activity: "full", comments: "full", mentions: true, colors: true },
    editor: { presence: "full", cursor: true, selection: true, typing: "full", follow: true, activity: "full", comments: "full", mentions: true, colors: true },
    member: { presence: "full", cursor: true, selection: true, typing: "full", follow: true, activity: "full", comments: "full", mentions: true, colors: true },
    commenter: { presence: "full", cursor: false, selection: false, typing: "aggregate", follow: false, activity: "aggregate", comments: "full", mentions: true, colors: true },
    viewer: { presence: "coarse", cursor: false, selection: false, typing: "none", follow: false, activity: "aggregate", comments: "minimal", mentions: false, colors: false },
    guest: { presence: "count", cursor: false, selection: false, typing: "none", follow: false, activity: "none", comments: "minimal", mentions: false, colors: false },
    anonymous: { presence: "count", cursor: false, selection: false, typing: "none", follow: false, activity: "none", comments: "minimal", mentions: false, colors: false }
  };

  var PRESENCE_RANK = { none: 0, count: 1, coarse: 2, full: 3 };
  var ACTIVITY_RANK = { none: 0, aggregate: 1, full: 2 };
  var COMMENTS_RANK = { none: 0, minimal: 1, full: 2 };
  var TYPING_RANK = { none: 0, aggregate: 1, full: 2 };

  function t(key, fallback, params) {
    if (window.gbT) return window.gbT(key, fallback, params);
    if (window.i18n && typeof window.i18n.t === "function") {
      var value = window.i18n.t(key, params);
      if (value && value !== key) return value;
    }
    if (params) {
      Object.keys(params).forEach(function (name) {
        fallback = String(fallback).replace(new RegExp("\\{\\s*\\$?" + name + "\\s*\\}", "g"), params[name]);
      });
    }
    return fallback;
  }

  function levelOf(value) {
    var level = String(value == null ? "" : value).trim().toLowerCase();
    return Object.prototype.hasOwnProperty.call(LEVELS, level) ? level : "unclassified";
  }

  function roleOf(value) {
    var role = String(value == null ? "" : value).trim().toLowerCase();
    return Object.prototype.hasOwnProperty.call(ROLES, role) ? role : "member";
  }

  function strictestPresence(a, b) {
    return PRESENCE_RANK[a] <= PRESENCE_RANK[b] ? a : b;
  }
  function strictestActivity(a, b) {
    return ACTIVITY_RANK[a] <= ACTIVITY_RANK[b] ? a : b;
  }
  function strictestComments(a, b) {
    return COMMENTS_RANK[a] <= COMMENTS_RANK[b] ? a : b;
  }
  function strictestTyping(a, b) {
    return TYPING_RANK[a] <= TYPING_RANK[b] ? a : b;
  }

  function policy(input) {
    input = input || {};
    var level = levelOf(input.classification || input.classificationLevel || input.level);
    var role = roleOf(input.role || input.audienceRole || input.membership);
    var base = LEVELS[level];
    var cap = ROLES[role];
    var out = {
      level: level,
      role: role,
      presence: strictestPresence(base.presence, cap.presence),
      cursor: base.cursor && cap.cursor,
      selection: base.selection && cap.selection,
      typing: strictestTyping(base.typing, cap.typing),
      follow: base.follow && cap.follow,
      activity: strictestActivity(base.activity, cap.activity),
      comments: strictestComments(base.comments, cap.comments),
      mentions: base.mentions && cap.mentions,
      colors: base.colors && cap.colors,
      identities: base.presence === "full",
      normal: level === "unclassified" || level === "public" || level === "internal",
      countOnly: strictestPresence(base.presence, cap.presence) === "count" || strictestPresence(base.presence, cap.presence) === "none"
    };
    return out;
  }

  function safeIdentity(index, color) {
    return {
      user_id: "participant-" + (index + 1),
      user_name: t("collab-audience-participant", "Participant"),
      user_color: color || "#64748b"
    };
  }

  function visibleUsers(pol, users, selfId) {
    if (!pol || pol.presence === "count" || pol.presence === "none") return [];
    var list = (users || []).filter(function (user) {
      return user && (!selfId || user.user_id !== selfId);
    });
    if (pol.presence === "full" && pol.identities) return list.slice();
    return list.map(function (user, index) {
      var safe = safeIdentity(index, pol.colors ? user.user_color : null);
      safe.status = user.status;
      return safe;
    });
  }

  function presenceView(pol, users, selfId) {
    return visibleUsers(pol, users, selfId);
  }

  function count(pol, users) {
    if (!pol || pol.presence === "none") return 0;
    return Array.isArray(users) ? users.length : 0;
  }

  function cursorAllowed(pol) { return Boolean(pol && pol.cursor); }
  function selectionAllowed(pol) { return Boolean(pol && pol.selection); }
  function typingAllowed(pol) { return Boolean(pol && pol.typing !== "none"); }
  function followAllowed(pol) { return Boolean(pol && pol.follow); }
  function mentionsAllowed(pol) { return Boolean(pol && pol.mentions); }

  function activityView(pol, item) {
    if (!item) return null;
    if (!pol || pol.activity === "none") return null;
    if (pol.activity === "full") return item;
    var copy = {};
    copy.id = item.id;
    copy.action = item.action;
    copy.created_at = coarseDate(item.created_at);
    copy.actor_id = "";
    copy.actor_name = t("comments-someone", "someone");
    copy.payload = null;
    copy.ip = null;
    return copy;
  }

  function commentView(pol, comment) {
    if (!comment) return null;
    if (!pol || pol.comments === "none") return null;
    if (pol.comments === "full") return comment;
    var copy = {};
    Object.keys(comment).forEach(function (key) { copy[key] = comment[key]; });
    copy.author_id = "";
    copy.author_name = t("comments-someone", "someone");
    copy.mentions = [];
    copy.resolved_by = null;
    copy.reactions = [];
    copy.resource_id = "";
    copy.created_at = coarseDate(comment.created_at);
    copy.updated_at = coarseDate(comment.updated_at);
    copy.metadataHidden = true;
    copy.replies = (comment.replies || []).map(function (reply) {
      return commentView(pol, reply);
    }).filter(Boolean);
    return copy;
  }

  function coarseDate(value) {
    var text = String(value == null ? "" : value);
    if (!text) return text;
    var date = new Date(text);
    if (isNaN(date.getTime())) return "";
    return date.toISOString().slice(0, 10);
  }

  var context = null;

  function setContext(input) {
    context = policy(input || {});
    return context;
  }

  function current() {
    return context || policy({});
  }

  window.GBCollabAudience = {
    levels: Object.keys(LEVELS),
    roles: Object.keys(ROLES),
    policy: policy,
    setContext: setContext,
    current: current,
    presenceView: presenceView,
    visibleUsers: visibleUsers,
    count: count,
    cursorAllowed: cursorAllowed,
    selectionAllowed: selectionAllowed,
    typingAllowed: typingAllowed,
    followAllowed: followAllowed,
    mentionsAllowed: mentionsAllowed,
    activityView: activityView,
    commentView: commentView,
    coarseDate: coarseDate
  };
})(window);
