(function () {
    "use strict";

    const root = document.querySelector('[data-gb-app="workspace"]');
    if (!root || root.dataset.editorReady) return;
    root.dataset.editorReady = "true";
    const find = selector => root.querySelector(selector);
    const title = find("#page-title");
    const editor = find("#page-content");
    const blocks = find("#blocks-container");
    const star = find("#favorite-page-btn");
    const sidebar = find(".workspace-sidebar");
    const modal = find("#workspace-modal");
    const menu = find("#slash-menu");
    const tree = find("#page-tree");
    const status = find("#page-save-status");
    const t = (key, fallback) => window.gbT ? window.gbT(key, fallback) : fallback;
    const endpoint = id => "/api/ui/pages/" + encodeURIComponent(id) + "/editor";
    let current = null;
    let selection = 0;
    let changes = {};
    let writing = null;
    let timer;
    let commandTarget;
    let records = [];

    function announce(text) {
        status.textContent = text;
        find("#empty-state p").textContent = text;
    }

    function refresh(includeTree) {
        if (!root.isConnected || !window.htmx) return;
        const hosts = [find("#recent-pages"), find("#favorite-pages")];
        if (includeTree) hosts.push(tree);
        for (const host of hosts) {
            window.htmx.ajax("GET", host.getAttribute("hx-get"), { target: host, swap: "innerHTML" });
        }
    }

    function highlight() {
        root.querySelectorAll(".page-title[data-page-id]").forEach(link => {
            link.classList.toggle("active", link.dataset.pageId === current);
        });
    }

    function render(data) {
        blocks.replaceChildren();
        records = data.length ? data : [{ type: "text", content: "" }];
        records.forEach((block, index) => {
            const item = document.createElement("div");
            const content = block.content;
            item.className = "block block-" + (block.block_type || block.type || "text");
            item.dataset.blockIndex = index;
            item.dataset.placeholder = t("workspace-start-typing", "Start typing…");
            // Preserve structured REST blocks and their annotations. Editing
            // adjacent plain text must never stringify a media or rich block.
            if (typeof content === "string") {
                item.setAttribute("contenteditable", "plaintext-only");
                item.textContent = content;
            } else {
                item.textContent = content?.text?.segments?.map(s => s.text).join("") ||
                    content?.code || content?.caption || content?.url || block.block_type || "";
            }
            blocks.appendChild(item);
        });
    }

    async function write(id, patch) {
        const body = JSON.stringify(patch);
        const response = await fetch(endpoint(id), {
            method: "PUT", credentials: "same-origin",
            headers: { "Content-Type": "application/json", Accept: "application/json" },
            body, keepalive: body.length < 16000,
        });
        if (!response.ok || !(await response.json()).ok) throw new Error("Save failed");
    }

    // Each save owns a page id and an immutable snapshot. A failed write
    // leaves the edits pending and blocks navigation until retry succeeds.
    async function flush() {
        clearTimeout(timer);
        if (writing) return writing;
        if (!current || !Object.keys(changes).length) return true;
        const id = current;
        writing = (async () => {
            let reload = false;
            while (Object.keys(changes).length) {
                const patch = changes;
                changes = {};
                try {
                    await write(id, patch);
                    reload ||= "title" in patch || "favorite" in patch;
                } catch {
                    changes = { ...patch, ...changes };
                    announce(t("workspace-save-failed", "Save failed"));
                    return false;
                }
            }
            announce(t("workspace-saved", "Saved"));
            if (reload) refresh(true);
            return true;
        })().finally(() => { writing = null; });
        return writing;
    }

    root.gbBeforeClose = flush;

    function edit(patch) {
        Object.assign(changes, patch);
        status.textContent = "…";
        clearTimeout(timer);
        timer = setTimeout(flush, 450);
    }

    function toggleSidebar(open) {
        sidebar.classList.toggle("open", open);
        find(".workspace-mobile-toggle").setAttribute("aria-expanded", String(open));
    }

    function favorite(on) {
        star.setAttribute("aria-pressed", String(on));
        star.dataset.favorite = String(on);
        star.textContent = on ? "★" : "☆";
    }

    async function openWorkspacePage(id) {
        if (!id) return;
        const request = ++selection;
        editor.inert = true;
        toggleSidebar(false);
        menu.classList.add("hidden");
        try {
            if (!(await flush()) || request !== selection || id === current) return;
            const response = await fetch(endpoint(id), {
                credentials: "same-origin", headers: { Accept: "application/json" },
            });
            if (!response.ok) throw new Error("Open failed");
            const page = await response.json();
            if (request !== selection || !root.isConnected) return;
            if (page.id !== id || !Array.isArray(page.blocks)) throw new Error("Invalid page");
            render(page.blocks);
            current = id;
            editor.scrollTop = 0;
            editor.hidden = false;
            find("#empty-state").hidden = true;
            title.value = page.title || t("workspace-untitled", "Untitled");
            favorite(Boolean(page.favorite));
            announce(t("workspace-opened", "Opened"));
            highlight();
            refresh(false);
        } catch {
            if (request === selection) announce(t("workspace-open-failed", "Could not open page"));
        } finally {
            if (request === selection) editor.inert = false;
        }
    }

    function selectFirst() {
        const first = tree.querySelector(".page-title[data-page-id]");
        if (!current && !editor.inert && first) openWorkspacePage(first.dataset.pageId);
        highlight();
    }

    async function archive(id, trashed) {
        if (trashed && !window.confirm(t("workspace-trash", "Trash") + "?")) return;
        const request = ++selection;
        editor.inert = true;
        try {
            if (!(await flush()) || request !== selection) return;
            await write(id, { trashed });
            if (trashed && current === id) {
                current = null;
                editor.inert = false;
                editor.hidden = true;
                find("#empty-state").hidden = false;
                announce(t("workspace-state-empty-pages-desc", "Create a new page."));
            }
            find("#search-results").replaceChildren();
            modal.replaceChildren();
            if (!trashed) openWorkspacePage(id);
            refresh(true);
        } catch {
            announce(t("workspace-save-failed", "Save failed"));
        } finally {
            if (selection === request) editor.inert = false;
        }
    }

    title.addEventListener("input", () => {
        edit({ title: title.value.trim() || t("workspace-untitled", "Untitled") });
    });
    title.addEventListener("blur", () => {
        title.value = title.value.trim() || t("workspace-untitled", "Untitled");
        flush();
    });
    title.addEventListener("keydown", e => { if (e.key === "Enter") title.blur(); });
    find("#workspace-save").addEventListener("click", flush);
    star.addEventListener("click", () => {
        const next = star.dataset.favorite !== "true";
        favorite(next);
        edit({ favorite: next });
        flush();
    });
    blocks.addEventListener("input", e => {
        const node = e.target.closest(".block[contenteditable]");
        if (!node) return;
        const index = Number(node.dataset.blockIndex);
        records = records.slice();
        records[index] = { ...records[index], content: node.innerText };
        edit({ blocks: records });
    });
    blocks.addEventListener("focusout", flush);
    blocks.addEventListener("keydown", e => {
        if (e.key === "/" && !e.target.textContent) {
            e.preventDefault();
            commandTarget = e.target;
            menu.classList.remove("hidden");
        }
    });
    root.addEventListener("keydown", e => {
        if (e.key === "Escape") {
            menu.classList.add("hidden");
            toggleSidebar(false);
            modal.replaceChildren();
        }
        if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "s") {
            e.preventDefault();
            flush();
        }
    });
    root.addEventListener("click", e => {
        const action = e.target.closest("button, a, .command-item");
        if (action?.dataset.pageId) {
            e.preventDefault();
            openWorkspacePage(action.dataset.pageId);
        } else if (action?.dataset.trashPage) archive(action.dataset.trashPage, true);
        else if (action?.dataset.restorePage) archive(action.dataset.restorePage, false);
        else if (action?.matches(".workspace-mobile-toggle")) toggleSidebar(!sidebar.classList.contains("open"));
        else if (action?.matches(".panel-toggle")) {
            action.setAttribute("aria-expanded", String(!find("#members-panel").classList.toggle("collapsed")));
        } else if (action?.matches("[data-workspace-close]") || e.target === modal) modal.replaceChildren();
        else if (action?.dataset.command && commandTarget?.isConnected) {
            const index = Number(commandTarget.dataset.blockIndex);
            const type = action.dataset.command.slice(1);
            commandTarget.className = "block block-" + type;
            records = records.slice();
            records[index] = { ...records[index], type };
            edit({ blocks: records });
            menu.classList.add("hidden");
            commandTarget.focus();
        }
    });
    root.addEventListener("pageCreated", e => {
        const id = e.detail?.id || e.detail?.value?.id;
        modal.replaceChildren();
        if (id) openWorkspacePage(id);
        refresh(true);
    });
    root.addEventListener("htmx:afterSwap", e => {
        if (e.target === tree) selectFirst();
        else highlight();
    });
    root.addEventListener("htmx:responseError", () => announce(t("workspace-save-failed", "Save failed")));
    function beforeUnload(e) {
        if (!writing && !Object.keys(changes).length) return;
        flush();
        e.preventDefault();
        e.returnValue = "";
    }
    window.addEventListener("beforeunload", beforeUnload);
    const observer = new MutationObserver(() => {
        if (root.isConnected) return;
        observer.disconnect();
        if (window.openWorkspacePage === openWorkspacePage) {
            delete window.openWorkspacePage;
            delete window.closeWorkspaceModal;
        }
        window.removeEventListener("beforeunload", beforeUnload);
        flush();
    });
    observer.observe(document.body, { subtree: true, childList: true });
    window.openWorkspacePage = openWorkspacePage;
    window.closeWorkspaceModal = () => modal.replaceChildren();
    selectFirst();
})();
