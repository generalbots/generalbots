(function () {
    "use strict";

    function wsT(key, fallback, params) {
        return window.gbT ? window.gbT(key, fallback, params) : fallback;
    }

    var currentPageId = null;
    var currentBlocks = [];
    var saveTimer = null;
    var pendingSave = null;
    var saveChain = Promise.resolve();
    var pageRequestSeq = 0;

    function normalizedPageTitle(value) {
        return String(value == null ? "" : value).trim() || wsT("workspace-untitled", "Untitled");
    }

    function status(text) {
        var host = document.getElementById("page-save-status");
        if (!host) return;
        host.textContent = text;
        if (text) {
            setTimeout(function () {
                if (host.textContent === text) host.textContent = "";
            }, 2500);
        }
    }

    function showEmptyBlocks() {
        var container = document.getElementById("blocks-container");
        if (!container) return;
        container.innerHTML =
            '<div class="empty-page"><p>' + wsT("workspace-empty-command-hint", "Press / for commands or start typing...") + "</p></div>";
    }

    function blockType(block) {
        if (!block) return "text";
        if (block.type) return String(block.type);
        if (block.block_type) return String(block.block_type);
        if (block.content && typeof block.content === "object" && block.content.type) return String(block.content.type);
        return "text";
    }

    function textOfRich(rich) {
        if (!rich || !Array.isArray(rich.segments)) return "";
        return rich.segments.map(function (segment) {
            return (segment && segment.text) || "";
        }).join("");
    }

    function blockText(block) {
        if (!block) return "";
        if (typeof block.content === "string") return block.content;
        var content = block.content;
        if (!content || typeof content !== "object") return "";
        if (content.type === "text") return textOfRich(content.text);
        if (content.type === "callout") return textOfRich(content.text);
        if (content.type === "code") return content.code || "";
        if (content.type === "toggle") return textOfRich(content.title);
        if (content.type === "media") return content.caption || content.url || content.src || "";
        if (content.type === "embed") return content.url || "";
        if (content.type === "checklist") {
            return (content.items || []).map(function (item) {
                return textOfRich(item && item.text);
            }).filter(Boolean).join("\n");
        }
        if (content.type === "table") {
            return (content.rows || []).length + " " + wsT("workspace-table-rows", "rows");
        }
        return "";
    }

    // #3456 — only rich/text blocks are contenteditable. Media, tables and
    // checklists keep their original JSON untouched so an edit never turns
    // them into an empty paragraph.
    function isTextBlock(block) {
        var type = blockType(block);
        return [
            "text", "paragraph", "heading1", "heading_1", "heading2", "heading_2",
            "heading3", "heading_3", "quote", "callout", "code", "toggle",
            "bulleted_list", "bulletedlist", "numbered_list", "numberedlist",
            "bullet", "numbered", "todo"
        ].indexOf(type) !== -1;
    }

    function mediaUrl(block) {
        if (!block) return "";
        var content = block.content;
        if (content && typeof content === "object") {
            if (content.url) return String(content.url);
            if (content.src) return String(content.src);
        }
        if (typeof content === "string" && /^(https?:|\/|data:|blob:)/i.test(content)) return content;
        return block.url || block.src || "";
    }

    function safeBlockLinkUrl(value) {
        var url = String(value || "").trim();
        if (!url) return "";
        if (/^https?:\/\//i.test(url) || url.charAt(0) === "/" || url.indexOf("./") === 0 || url.indexOf("../") === 0) {
            return url;
        }
        return /^[a-z][a-z0-9+.-]*:/i.test(url) ? "" : url;
    }

    function blockNode(block, index) {
        var type = blockType(block);
        var item = document.createElement("div");
        item.className = "block block-" + type;
        item.dataset.blockIndex = String(index);
        var url = mediaUrl(block);
        var caption = block && block.content && typeof block.content === "object"
            ? (block.content.caption || "") : "";
        if (type === "image" || (url && /^image\//i.test(type))) {
            var img = document.createElement("img");
            img.src = url;
            img.alt = caption || wsT("workspace-media-alt", "Media");
            item.appendChild(img);
            if (caption) item.appendChild(document.createTextNode(caption));
            return item;
        }
        if (type === "video") {
            var video = document.createElement("video");
            video.src = url;
            video.controls = true;
            item.appendChild(video);
            return item;
        }
        if (type === "file" || type === "embed" || type === "bookmark") {
            var safeUrl = safeBlockLinkUrl(url);
            if (!safeUrl) {
                item.textContent = caption || url || wsT("workspace-media-alt", "Media");
                item.setAttribute("data-block-opaque", "1");
                return item;
            }
            var link = document.createElement("a");
            link.href = safeUrl;
            link.target = "_blank";
            link.rel = "noopener noreferrer";
            link.textContent = caption || url || wsT("workspace-media-alt", "Media");
            item.appendChild(link);
            return item;
        }
        if (!isTextBlock(block)) {
            item.textContent = blockText(block) || caption;
            item.setAttribute("data-block-opaque", "1");
            return item;
        }
        item.setAttribute("contenteditable", "true");
        item.setAttribute("data-placeholder", wsT("workspace-start-typing", "Start typing…"));
        item.textContent = blockText(block);
        return item;
    }

    function renderBlocks(blocks) {
        var container = document.getElementById("blocks-container");
        if (!container) return;
        container.innerHTML = "";
        currentBlocks = Array.isArray(blocks) ? blocks.slice() : [];
        if (currentBlocks.length === 0) {
            currentBlocks.push({ type: "paragraph", content: "" });
        }
        var list = document.createElement("div");
        list.className = "blocks";
        currentBlocks.forEach(function (block, index) {
            list.appendChild(blockNode(block, index));
        });
        container.appendChild(list);
    }

    function focusBlock(index) {
        var node = document.querySelector('#blocks-container .block[data-block-index="' + index + '"]');
        if (node && typeof node.focus === "function") {
            node.focus();
            if (window.getSelection && document.createRange) {
                var range = document.createRange();
                range.selectNodeContents(node);
                range.collapse(false);
                var selection = window.getSelection();
                if (selection) {
                    selection.removeAllRanges();
                    selection.addRange(range);
                }
            }
        }
    }

    function insertBlockAfter(index, type) {
        var blocks = collectBlocks();
        currentBlocks = blocks;
        currentBlocks.splice(index + 1, 0, { type: type || "paragraph", content: "" });
        renderBlocks(currentBlocks);
        scheduleBlockSave();
        focusBlock(index + 1);
    }

    function commandBlockType(command) {
        var map = {
            "/text": "paragraph",
            "/heading1": "heading1",
            "/heading2": "heading2",
            "/todo": "todo",
            "/bullet": "bullet",
            "/numbered": "numbered",
            "/quote": "quote",
            "/code": "code",
            "/divider": "divider",
            "/callout": "callout"
        };
        return map[command] || "paragraph";
    }

    function resetEditor() {
        // A workspace switch or trash action supersedes any page still opening.
        pageRequestSeq += 1;
        currentPageId = null;
        currentBlocks = [];
        var title = document.getElementById("page-title");
        if (title) {
            title.value = "";
            title.dataset.pageId = "";
        }
        renderBlocks([]);
        setActivePage(null);
        setEditorBusy(false);
        setWorkspaceHomeVisible(true);
        renderWorkspaceOrgHome();
        status("");
        var results = document.getElementById("search-results");
        if (results) results.innerHTML = "";
        var input = document.getElementById("workspace-search-input");
        if (input) input.value = "";
    }

    function updateRichText(rich, text) {
        var segments = rich && Array.isArray(rich.segments) ? rich.segments.slice() : [];
        if (!segments.length) return { segments: [{ text: text, annotations: {} }] };
        segments[0] = Object.assign({}, segments[0], { text: text });
        for (var i = 1; i < segments.length; i += 1) {
            segments[i] = Object.assign({}, segments[i], { text: "" });
        }
        return Object.assign({}, rich, { segments: segments });
    }

    function collectBlocks() {
        var nodes = document.querySelectorAll("#blocks-container .block");
        if (!nodes.length) return currentBlocks;
        var blocks = currentBlocks.slice();
        nodes.forEach(function (node, index) {
            var original = blocks[index] || { type: "text", content: "" };
            if (!isTextBlock(original) || node.querySelector("img, video, a")) {
                blocks[index] = original;
                return;
            }
            var text = node.textContent || "";
            if (text === blockText(original)) {
                blocks[index] = original;
                return;
            }
            var content = original.content;
            if (content && typeof content === "object") {
                if (content.type === "text") {
                    content = Object.assign({}, content, { text: updateRichText(content.text, text) });
                } else if (content.type === "callout") {
                    content = Object.assign({}, content, { text: updateRichText(content.text, text) });
                } else if (content.type === "toggle") {
                    content = Object.assign({}, content, { title: updateRichText(content.title, text) });
                } else if (content.type === "code") {
                    content = Object.assign({}, content, { code: text });
                } else {
                    content = original.content;
                }
            } else {
                content = text;
            }
            blocks[index] = Object.assign({}, original, {
                type: original.type || original.block_type || "text",
                content: content,
            });
        });
        return blocks;
    }

    function updateFavorite(favorite) {
        var button = document.getElementById("favorite-page-btn");
        if (!button) return;
        button.dataset.favorite = favorite ? "true" : "false";
        button.textContent = favorite ? "★" : "☆";
        button.setAttribute("aria-pressed", favorite ? "true" : "false");
    }

    function refreshSidebar() {
        ["recent-pages", "favorite-pages"].forEach(function (id) {
            var host = document.getElementById(id);
            if (host && window.htmx) {
                htmx.ajax("GET", host.getAttribute("hx-get"), {
                    target: host,
                    swap: "innerHTML",
                });
            }
        });
    }

    // #4542 — show the user's role-visible, enabled app shortcuts while no
    // Workspace page is selected. The launcher registry remains authoritative
    // for preview/admin visibility, so this list cannot reveal hidden apps.
    function renderWorkspacePinnedApps() {
        var section = document.getElementById("workspace-pinned-apps-section");
        var grid = document.getElementById("workspace-pinned-apps-grid");
        var launcher = window.GBSidebarApps;
        if (!section || !grid || !launcher || typeof launcher.railApps !== "function" ||
            typeof window.openDeepLink !== "function") return;

        var pinnedIds = ["xrm", "people", "campaigns", "products", "tasks", "project", "plan", "docs", "research", "mail", "calendar", "settings"];
        var preferences = window.GBLauncherAppsPrefs;
        var visible = launcher.railApps().filter(function (app) {
            return pinnedIds.indexOf(app.id) !== -1 && !app.unavailable_reason &&
                (!preferences || preferences.isEnabled(app.id));
        });
        grid.innerHTML = "";
        section.hidden = visible.length === 0;
        visible.forEach(function (app) {
            var button = document.createElement("button");
            button.type = "button";
            button.className = "btn-secondary workspace-pinned-app";
            button.textContent = app.title || app.id;
            button.addEventListener("click", function () {
                window.openDeepLink(app.id, {});
            });
            grid.appendChild(button);
        });
    }

    function renderWorkspaceOrgHome() {
        if (window.GBWorkspaceOrgHome && typeof window.GBWorkspaceOrgHome.render === "function") {
            try { window.GBWorkspaceOrgHome.render(); } catch (error) { /* home extras are best-effort */ }
        }
    }

    function setWorkspaceHomeVisible(visible) {
        var home = document.getElementById("empty-state");
        var pageContent = document.getElementById("page-content");
        if (home) home.classList.toggle("hidden", !visible);
        if (pageContent) pageContent.classList.toggle("hidden", visible);
        if (visible && typeof renderWorkspaceOrgHome === "function") renderWorkspaceOrgHome();
    }

    function setEditorBusy(busy) {
        var content = document.getElementById("page-content");
        var title = document.getElementById("page-title");
        var favorite = document.getElementById("favorite-page-btn");
        var blocks = document.getElementById("blocks-container");
        if (content) content.setAttribute("aria-busy", busy ? "true" : "false");
        if (title) title.disabled = busy;
        if (favorite) favorite.disabled = busy;
        if (!blocks) return;
        blocks.setAttribute("aria-busy", busy ? "true" : "false");
        blocks.querySelectorAll(".block").forEach(function (block) {
            if (block.getAttribute("data-block-opaque") === "1") return;
            block.setAttribute("contenteditable", busy ? "false" : "true");
        });
    }

    function setActivePage(pageId) {
        document.querySelectorAll(".page-title").forEach(function (link) {
            link.classList.toggle("active", Boolean(pageId) && link.dataset.pageId === pageId);
        });
    }

    function openWorkspacePage(pageId) {
        if (!pageId) return;
        var previousPageId = currentPageId;
        var ticket = ++pageRequestSeq;
        var titleNode = document.getElementById("page-title");
        if (titleNode && document.activeElement === titleNode && typeof titleNode.blur === "function") {
            titleNode.blur();
        }
        setEditorBusy(true);
        status(wsT("workspace-opening", "Opening page…"));
        Promise.resolve(flushPendingSave()).then(function () {
            return fetch("/api/ui/pages/" + encodeURIComponent(pageId) + "/editor", {
                credentials: "same-origin",
                headers: { Accept: "application/json" },
            });
        }).then(function (response) {
            if (!response.ok) {
                var error = new Error(wsT("workspace-open-failed", "Could not open page"));
                error.status = response.status;
                throw error;
            }
            return response.json();
        }).then(function (page) {
            if (ticket !== pageRequestSeq) return;
            currentPageId = pageId;
            setActivePage(pageId);
            setWorkspaceHomeVisible(false);
            var title = document.getElementById("page-title");
            if (title) {
                title.value = page.title || wsT("workspace-untitled", "Untitled");
                title.dataset.pageId = pageId;
            }
            renderBlocks(page.blocks || []);
            updateFavorite(Boolean(page.favorite));
            setEditorBusy(false);
            status(wsT("workspace-opened", "Opened"));
            refreshSidebar();
        }).catch(function (error) {
            if (ticket !== pageRequestSeq) return;
            currentPageId = previousPageId;
            setActivePage(previousPageId);
            setWorkspaceHomeVisible(!previousPageId);
            setEditorBusy(false);
            status(
                error && error.status === 403
                    ? wsT("workspace-permission-denied", "You do not have permission for this action.")
                    : error && error.code === "save-failed"
                        ? wsT("workspace-save-failed", "Save failed")
                        : wsT("workspace-open-failed", "Could not open page")
            );
        });
    }

    function savePage(payload, pageId) {
        var targetPageId = pageId || currentPageId;
        if (!targetPageId) return Promise.resolve();
        var send = function () {
            return fetch("/api/ui/pages/" + encodeURIComponent(targetPageId) + "/editor", {
                method: "PUT",
                credentials: "same-origin",
                headers: { "Content-Type": "application/json", Accept: "application/json" },
                body: JSON.stringify(payload),
            }).then(function (response) {
                if (!response.ok) {
                    var error = new Error(wsT("workspace-save-failed", "Save failed"));
                    error.status = response.status;
                    throw error;
                }
                if (targetPageId === currentPageId) status(wsT("workspace-saved", "Saved"));
                return response.json();
            });
        };
        var request = saveChain.then(send, send);
        saveChain = request.then(function () {}, function () {});
        return request;
    }

    function scheduleBlockSave() {
        var pageId = currentPageId;
        if (!pageId) return;
        pendingSave = { pageId: pageId, blocks: collectBlocks() };
        clearTimeout(saveTimer);
        saveTimer = setTimeout(function () {
            var save = pendingSave;
            saveTimer = null;
            pendingSave = null;
            if (!save) return;
            savePage({ blocks: save.blocks }, save.pageId).catch(function (error) {
                if (save.pageId === currentPageId) {
                    status(error && error.status === 403
                        ? wsT("workspace-permission-denied", "You do not have permission for this action.")
                        : wsT("workspace-save-failed", "Save failed"));
                }
            });
        }, 600);
    }

    // Tree moves flush any debounced block edit first, so the move never races
    // a pending save and the server can keep writing placement columns only (#3550).
    function flushPendingSave() {
        var pending = null;
        var savePageId = null;
        if (saveTimer) clearTimeout(saveTimer);
        saveTimer = null;
        var save = pendingSave;
        pendingSave = null;
        if (save) {
            savePageId = save.pageId;
            pending = savePage({ blocks: save.blocks }, save.pageId);
        }
        var wait = pending ? pending.catch(function () {
            if (savePageId && savePageId === currentPageId) {
                if (!pendingSave) pendingSave = save;
                status(wsT("workspace-save-failed", "Save failed"));
            }
            var error = new Error("save-failed");
            error.code = "save-failed";
            throw error;
        }) : Promise.resolve();
        return wait.then(function () {
            return saveChain;
        });
    }

    function refreshPageTree() {
        var host = document.getElementById("page-tree");
        if (!host || !window.htmx) return;
        htmx.ajax("GET", host.getAttribute("hx-get"), {
            target: host,
            swap: "innerHTML",
        });
    }

    document.addEventListener("click", function (e) {
        var link = e.target.closest(".page-title[data-page-id]");
        if (link) {
            e.preventDefault();
            openWorkspacePage(link.dataset.pageId);
            return;
        }

        var titleNode = e.target.closest(".page-row");
        if (titleNode && !e.target.closest("button")) {
            var id = titleNode.querySelector(".page-title[data-page-id]");
            if (id) openWorkspacePage(id.dataset.pageId);
        }
    });

    function initWorkspace() {
        renderWorkspacePinnedApps();
        renderWorkspaceOrgHome();
        setWorkspaceHomeVisible(!currentPageId);
        document.addEventListener("workspaceChanged", renderWorkspaceOrgHome);
        var title = document.getElementById("page-title");
        if (title) {
            title.addEventListener("blur", function () {
                var targetPageId = title.dataset.pageId || currentPageId;
                if (!targetPageId) return;
                var editedValue = title.value;
                var savedValue = normalizedPageTitle(editedValue);
                savePage({ title: savedValue }, targetPageId).then(function () {
                    // Do not replace a newer draft while an older blur save is in flight.
                    if (title.value === editedValue) title.value = savedValue;
                    refreshSidebar();
                }).catch(function (error) {
                    if (targetPageId === currentPageId) {
                        status(error && error.status === 403
                            ? wsT("workspace-permission-denied", "You do not have permission for this action.")
                            : wsT("workspace-save-failed", "Save failed"));
                    }
                });
            });
            title.addEventListener("keydown", function (e) {
                if (e.key === "Enter") {
                    e.preventDefault();
                    title.blur();
                }
            });
        }

        var favoriteBtn = document.getElementById("favorite-page-btn");
        if (favoriteBtn) {
            favoriteBtn.addEventListener("click", function () {
                var targetPageId = currentPageId;
                if (!targetPageId) return;
                var next = favoriteBtn.dataset.favorite !== "true";
                updateFavorite(next);
                savePage({ favorite: next }, targetPageId)
                    .then(refreshSidebar)
                    .catch(function (error) {
                        if (targetPageId === currentPageId) {
                            updateFavorite(!next);
                            status(error && error.status === 403
                                ? wsT("workspace-permission-denied", "You do not have permission for this action.")
                                : wsT("workspace-save-failed", "Save failed"));
                        }
                    });
            });
        }

        var blocksContainer = document.getElementById("blocks-container");
        if (blocksContainer) {
            blocksContainer.addEventListener("keydown", function (e) {
                if (e.key === "/") {
                    var slashMenu = document.getElementById("slash-menu");
                    if (slashMenu) slashMenu.classList.remove("hidden");
                }
                if (e.key === "Escape") {
                    var slashMenu = document.getElementById("slash-menu");
                    if (slashMenu) slashMenu.classList.add("hidden");
                }
                if (!e.target.classList.contains("block")) return;
                var index = Number(e.target.dataset.blockIndex || "0");
                if (e.key === "Enter" && !e.shiftKey) {
                    e.preventDefault();
                    var slashMenu = document.getElementById("slash-menu");
                    if (slashMenu) slashMenu.classList.add("hidden");
                    insertBlockAfter(index, "paragraph");
                    return;
                }
                if (
                    e.key === "Backspace" &&
                    (e.target.textContent || "") === "" &&
                    currentBlocks.length > 1
                ) {
                    e.preventDefault();
                    var blocks = collectBlocks();
                    blocks.splice(index, 1);
                    currentBlocks = blocks;
                    renderBlocks(currentBlocks);
                    scheduleBlockSave();
                    focusBlock(Math.max(0, index - 1));
                }
            });
            blocksContainer.addEventListener("input", function (e) {
                if (e.target.classList.contains("block")) scheduleBlockSave();
            });
            blocksContainer.addEventListener("blur", function (e) {
                if (e.target.classList.contains("block")) scheduleBlockSave();
            }, true);
        }

        document.addEventListener("click", function (e) {
            var command = e.target.closest(".command-item[data-command]");
            if (!command || !command.closest(".workspace-app")) return;
            if (!currentPageId) return;
            var blocks = collectBlocks();
            currentBlocks = blocks;
            currentBlocks.push({
                type: commandBlockType(command.dataset.command),
                content: ""
            });
            renderBlocks(currentBlocks);
            scheduleBlockSave();
            var slashMenu = document.getElementById("slash-menu");
            if (slashMenu) slashMenu.classList.add("hidden");
            focusBlock(currentBlocks.length - 1);
        });

        var newPageButton = document.getElementById("new-page-btn");
        if (newPageButton) {
            newPageButton.addEventListener("htmx:afterRequest", function (e) {
                if (!e.detail || !e.detail.successful) return;
                setTimeout(function () {
                    var items = document.querySelectorAll("#page-tree .page-title[data-page-id]");
                    if (items.length) openWorkspacePage(items[items.length - 1].dataset.pageId);
                }, 250);
            });
        }

        document.body.addEventListener("pageCreated", function (e) {
            var detail = e.detail || {};
            var id = detail.id || (detail.value && detail.value.id);
            if (id) {
                // The form's inline HTMX handler may be disabled by the host.
                var modal = document.getElementById("workspace-modal");
                if (modal && modal.contains(e.target) &&
                    e.target.matches("form.page-form, button.workspace-template-btn")) {
                    window.closeWorkspaceModal();
                }
                openWorkspacePage(id);
            }
            refreshSidebar();
        });

        document.body.addEventListener("htmx:afterSwap", function (e) {
            if (e.target && e.target.id === "workspace-modal") {
                var userId = e.target.querySelector("#workspace-invite-user");
                if (userId) userId.pattern = "[a-fA-F0-9]{8}(-[a-fA-F0-9]{4}){3}-[a-fA-F0-9]{12}";
            }
            if (e.target && e.target.id === "page-tree" && !currentPageId) {
                var first = e.target.querySelector(".page-title[data-page-id]");
                if (first) openWorkspacePage(first.dataset.pageId);
                else setWorkspaceHomeVisible(true);
            }
        });
    }

    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", initWorkspace);
    } else {
        initWorkspace();
    }

    window.openWorkspacePage = openWorkspacePage;
    window.WorkspaceEditor = {
        flushSave: flushPendingSave,
        status: status,
        refreshTree: refreshPageTree,
        getPageId: function () { return currentPageId; },
        openPage: openWorkspacePage,
        resetEditor: resetEditor
    };
    window.closeWorkspaceModal = function () {
        var modal = document.getElementById("workspace-modal");
        if (modal) modal.innerHTML = "";
    };

    /* #3596 — the collapsed panel used to hide its meaning behind an
       aria-hidden icon. The toggle now names the panel, mirrors aria-expanded
       and keeps the contents out of the focus order while collapsed. */
    function setMembersPanel(open, focusToggle) {
        var panel = document.getElementById("members-panel");
        var toggle = document.getElementById("members-panel-toggle");
        var content = document.getElementById("members-panel-content");
        if (!panel || !toggle || !content) return;
        panel.classList.toggle("collapsed", !open);
        toggle.setAttribute("aria-expanded", open ? "true" : "false");
        content.inert = !open;
        content.setAttribute("aria-hidden", open ? "false" : "true");
        if (open) {
            var heading = document.getElementById("members-panel-title");
            if (heading) heading.focus();
        } else if (focusToggle) {
            toggle.focus();
        }
    }

    window.toggleMembersPanel = function () {
        var panel = document.getElementById("members-panel");
        if (!panel) return;
        var open = panel.classList.contains("collapsed");
        setMembersPanel(open, !open);
    };

    window.closeMembersPanel = function () {
        setMembersPanel(false, true);
    };

    /* #3596 — workspace-members.js owns the toggle/close/load bindings. Only
       mirror the initial collapsed state here; binding the same controls twice
       made one click open and immediately close the panel. */
    function initMembersPanel() {
        var panel = document.getElementById("members-panel");
        if (panel) setMembersPanel(!panel.classList.contains("collapsed"), false);
    }

    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", initMembersPanel);
    } else {
        initMembersPanel();
    }
})();
