(function (window) {
  "use strict";
  const S = window.__GBSettingsMain;
  const { t, byId, button, request, confirmAction, editor, directory, bindCreate, add,
    editLabel, deleteLabel, message } = S._ugCommon;
  const path = id => "/groups/" + encodeURIComponent(id);
  let groups, rows = [], members;

  function initGroupManagement() {
    const list = byId("groups-list");
    if (!list || list.dataset.bound) return;
    list.dataset.bound = "1";
    const search = byId("group-search");
    groups = directory("groups", list, () => ({ q: search.value.trim() }),
      renderGroups, t("admin-no-groups", "No groups found"));
    search.oninput = S.debounce(() => groups.load(1), 220);
    bindCreate("groups", () => { search.value = ""; groups.load(1); });
  }

  function renderGroups(list, records) {
    rows = records;
    const grid = add(list, "div", null, "ad-grid");
    for (const group of records) {
      const item = add(grid, "article", null, "ad-card");
      add(item, "h3", group.display_name || group.name);
      if (group.description) add(item, "p", group.description);
      add(item, "small", group.member_count + " " + t("admin-members-suffix", "members"));
      const actions = add(item, "div", null, "ad-actions");
      button(actions, t("admin-view-members", "View Members"), () => viewGroupMembers(group.id));
      button(actions, editLabel(), () => editGroup(group.id));
      button(actions, deleteLabel(), () => deleteGroup(group.id), "btn-secondary btn-sm ad-danger");
    }
  }

  function editGroup(id) {
    const group = rows.find(row => row.id === id);
    if (!group) return;
    editor(t("admin-groups-edit", "Edit Group"), [
      ["display_name", t("settings-display-name", "Display Name"), group.display_name || group.name, true],
      ["description", t("label-description", "Description"), group.description]
    ], async data => {
      await request(path(id) + "/update", "PUT", data);
      groups.load();
    }, t("admin-groups-saved", "Group saved successfully"), group.name);
  }

  function deleteGroup(id) {
    const group = rows.find(row => row.id === id);
    if (!group) return;
    confirmAction(t("admin-confirm-delete-group", "Delete this group?") + " " + group.name, async () => {
      await request(path(id) + "/delete", "DELETE");
      S.showToast(t("admin-group-deleted", "Group deleted"), "success");
      groups.load();
    });
  }

  function viewGroupMembers(id) {
    const group = rows.find(row => row.id === id);
    const dialog = byId("ad-members");
    if (!group || dialog.open) return;
    byId("ad-members-title").textContent = group.display_name || group.name;
    const list = byId("ad-members-list");
    const search = byId("ad-member-search");
    const form = dialog.querySelector("form");
    const notice = form.querySelector('[role="status"]');
    const submit = form.querySelector('[type="submit"]');
    if (submit.disabled) return;
    notice.textContent = search.value = "";
    form.reset();
    list.nextElementSibling.replaceChildren();
    const current = directory("users", list, () => ({ group: id, q: search.value.trim() }),
      (container, users) => {
        for (const user of users) {
          const line = add(container, "div", null, "ad-member");
          const profile = add(line, "div");
          add(profile, "strong", user.username);
          add(profile, "small", user.email);
          button(line, t("action-remove", "Remove"), () => removeGroupMember(id, user.id, user.email));
        }
      }, t("admin-no-users", "No users found"));
    members = current;
    search.oninput = S.debounce(() => { if (members === current && dialog.open) current.load(1); }, 220);
    form.onsubmit = async event => {
      event.preventDefault();
      if (submit.disabled) return;
      submit.disabled = true;
      notice.textContent = t("admin-loading", "Loading…");
      try {
        await request(path(id) + "/members/add", "POST", { email: form.elements.email.value.trim() });
        notice.textContent = t("admin-workspace-added", "Member added");
        form.reset();
        search.value = "";
        current.load(1);
        groups.load();
      } catch (error) { notice.textContent = message(error); }
      finally { submit.disabled = false; }
    };
    dialog.onclose = () => {
      current.invalidate();
      form.reset();
      list.replaceChildren();
    };
    dialog.showModal();
    current.load();
  }

  function removeGroupMember(groupId, userId, email) {
    confirmAction(t("admin-confirm-remove-member", "Remove member?") + " " + (email || ""), async () => {
      await request(path(groupId) + "/members/remove", "POST", { user_id: userId });
      S.showToast(t("admin-member-removed", "Member removed"), "success");
      groups.load();
      members?.load();
    });
  }

  S.initGroupManagement = initGroupManagement;
  S.loadGroups = () => groups?.load(1);
  S.editGroup = editGroup;
  S.deleteGroup = deleteGroup;
  S.viewGroupMembers = viewGroupMembers;
  S.removeGroupMember = removeGroupMember;
})(window);
