/* The same drawer is reached from grid rows, search, and suite deep links. */
(() => {
    "use strict";
    const t = (key, fallback) => window.gbT?.(key, fallback) || fallback;
    window.renderXrmRecordActions = function (panel, entity, id) {
        const detail = panel.querySelector(".record-detail");
        const title = detail?.querySelector(".record-detail-head strong");
        if (!title || detail.dataset.id !== id || detail.dataset.entity !== entity) return;
        const actions = document.createElement("div");
        actions.className = "xrm-record-actions";
        function button(label) {
            const el = document.createElement("button");
            el.type = "button";
            el.textContent = label;
            el.className = "btn-secondary";
            actions.append(el);
            return el;
        }
        function chat(label, intent) {
            const el = button(label);
            el.onclick = () => {
                panel.classList.remove("open");
                window.GBEntityChat.open({ type: entity, id, name: title.textContent, intent });
            };
            return el;
        }
        if (window.GBEntityChat) {
            chat(t("entity-chat-open", "Open in Chat")).className = "btn-primary";
            chat(t("entity-chat-outreach", "Draft follow-up"), "followup");
            chat(t("entity-chat-change", "Update in Chat"), "update");
        }
        const edit = button(t("action-edit", "Edit"));
        Object.assign(edit.dataset, {action: "edit", entity, id});
        title.parentElement.after(actions);
    };
})();
