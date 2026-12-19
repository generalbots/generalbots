"use strict";

/*
 * Lists — fallback member modal for the standalone fragment.
 *
 * The full membership panel (#3479) in 07_membership.js + 08_membership_panel.js
 * overrides window.showMembersModal/hideMembersModal when those modules load.
 * This module keeps the lightweight modal usable before/without them, and fixes
 * the response shape: /api/xrm/lists/:id/members returns { members, unique_count }.
 */
(function (window, document) {
  if (window.GBListsMembers) return;

  var membersListId = null;
  var opener = null;

  function t(key, fallback, params) {
    var text = typeof window.gbT === "function" ? window.gbT(key, fallback) : (fallback === undefined ? key : fallback);
    if (params) {
      Object.keys(params).forEach(function (name) {
        text = String(text).split("{" + name + "}").join(String(params[name]));
      });
    }
    return text;
  }

  function esc(value) {
    if (value == null) return "";
    return String(value).replace(/&/g, "&amp;").replace(/</g, "&lt;")
      .replace(/>/g, "&gt;").replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }

  function toast(message, kind) {
    if (message && window.GBToasts && typeof window.GBToasts.show === "function") {
      window.GBToasts.show("Lists", message, kind || "success");
    }
  }

  async function loadMembers(listId) {
    var id = listId || membersListId;
    var content = document.getElementById("members-content");
    if (!content || !id) return;
    try {
      var resp = await fetch("/api/xrm/lists/" + encodeURIComponent(id) + "/members");
      if (membersListId && String(id) !== String(membersListId)) return;
      if (!resp.ok) {
        content.innerHTML = '<div style="color:var(--id-danger-icon)">' +
          esc(t("lists-load-failed", "Failed to load lists.")) + "</div>";
        return;
      }
      var data = await resp.json();
      if (membersListId && String(id) !== String(membersListId)) return;
      var members = Array.isArray(data) ? data : (data && Array.isArray(data.members) ? data.members : []);
      if (members.length === 0) {
        content.innerHTML = '<div style="text-align:center;color:var(--text-secondary);padding:20px">' +
          esc(t("lists-members-empty", "No members yet.")) + "</div>";
        return;
      }
      content.innerHTML = members.map(function (m) {
        return '<div class="member-row"><div><div class="member-name">' +
          esc(m.name || m.email || "Unknown") + '</div><div class="member-email">' +
          esc(m.email || "") + '</div></div><button class="btn-secondary" style="padding:4px 8px;font-size: var(--id-text-xs)" data-remove-list="' +
          esc(String(id)) + '" data-remove-id="' + esc(String(m.id || "")) + '">Remove</button></div>';
      }).join("");
      content.querySelectorAll("[data-remove-list]").forEach(function (btn) {
        btn.addEventListener("click", function () {
          removeMember(this.getAttribute("data-remove-list"), this.getAttribute("data-remove-id"));
        });
      });
    } catch (error) {
      if (membersListId && String(id) !== String(membersListId)) return;
      content.innerHTML = '<div style="color:var(--id-danger-icon)">' +
        esc(t("lists-members-load-error", "Error loading members.")) + "</div>";
    }
  }

  async function removeMember(listId, contactId) {
    try {
      var resp = await fetch("/api/xrm/lists/" + encodeURIComponent(listId) + "/members/" + encodeURIComponent(contactId), { method: "DELETE" });
      if (!resp.ok) {
        var text = "";
        try { text = await resp.text(); } catch (error) { void error; }
        toast(text || t("lists-members-change-failed", "Could not update membership."), "error");
        return;
      }
      loadMembers(listId);
    } catch (error) {
      console.error("removeMember:", error);
      toast(t("lists-members-change-failed", "Could not update membership."), "error");
    }
  }

  async function addMember() {
    var input = document.getElementById("add-member-search");
    if (!input) return;
    var email = input.value.trim();
    if (!email) return;
    if (!membersListId) { toast(t("lists-no-list-selected", "No list selected"), "error"); return; }
    try {
      var resp = await fetch("/api/xrm/lists/" + encodeURIComponent(membersListId) + "/members", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ email: email })
      });
      if (!resp.ok) {
        var text = "";
        try { text = await resp.text(); } catch (error) { void error; }
        toast(text || t("lists-members-add-failed", "Could not add that contact."), "error");
        return;
      }
      input.value = "";
      loadMembers(membersListId);
    } catch (error) {
      console.error("addMember:", error);
      toast(t("lists-members-add-failed", "Could not add that contact."), "error");
    }
  }

  function open(listId) {
    var modal = document.getElementById("members-modal");
    if (!modal || !listId) return;
    opener = document.activeElement;
    membersListId = listId;
    var list = (window.allLists || []).filter(function (item) { return String(item.id) === String(listId); })[0];
    var title = document.getElementById("members-modal-title");
    if (title) title.textContent = (list ? list.name : t("lists-unnamed", "List")) + " " + t("lists-members-title", "Members");
    var content = document.getElementById("members-content");
    if (content) content.innerHTML = '<p class="lm-empty" role="status">' + esc(t("lists-members-loading", "Loading members…")) + "</p>";
    modal.style.display = "flex";
    loadMembers(listId);
  }

  function close() {
    var modal = document.getElementById("members-modal");
    if (modal) modal.style.display = "none";
    membersListId = null;
    var target = opener;
    opener = null;
    if (target && typeof target.focus === "function") {
      try { target.focus(); } catch (error) { void error; }
    }
  }

  function onKeydown(event) {
    var modal = document.getElementById("members-modal");
    if (!event || !modal || modal.style.display === "none") return;
    if (event.key === "Escape") {
      event.preventDefault();
      close();
    }
  }

  if (typeof window.addEventListener === "function") window.addEventListener("keydown", onKeydown);
  window.GBListsMembers = {
    open: open,
    close: close,
    load: loadMembers,
    add: addMember,
    remove: removeMember
  };
})(window, document);
