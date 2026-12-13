(function () {
    "use strict";

    function wsT(key, fallback, params) {
        return window.gbT ? window.gbT(key, fallback, params) : fallback;
    }

    var currentPageId = null;
    var currentBlocks = [];
    var saveTimer = null;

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

    function renderBlocks(blocks) {
        var container = document.getElementById("blocks-container");
        if (!container) return;
        container.innerHTML = "";
        currentBlocks = Array.isArray(blocks) ? blocks.slice() : [];
        if (currentBlocks.length === 0) {
            currentBlocks.push({ type: "text", content: "" });
        }
        var list = document.createElement("div");
        list.className = "blocks";
        currentBlocks.forEach(function (block, index) {
            var item = document.createElement("div");
            var type = (block && block.type) || "text";
            item.className = "block block-" + type;
            item.dataset.blockIndex = String(index);
            item.setAttribute("contenteditable", "true");
            item.setAttribute("data-placeholder", wsT("workspace-start-typing", "Start typing…"));
            item.textContent = (block && block.content) || "";
            list.appendChild(item);
        });
        container.appendChild(list);
    }

    function collectBlocks() {
        var nodes = document.querySelectorAll("#blocks-container .block");
        if (!nodes.length) return currentBlocks;
        var blocks = currentBlocks.slice();
        nodes.forEach(function (node, index) {
            var original = blocks[index] || { type: "text" };
            blocks[index] = Object.assign({}, original, {
                type: original.type || "text",
                content: node.textContent || "",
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

    function openWorkspacePage(pageId) {
        if (!pageId) return;
        currentPageId = pageId;
        document.querySelectorAll(".page-title").forEach(function (link) {
            link.classList.toggle("active", link.dataset.pageId === pageId);
        });
        fetch("/api/ui/pages/" + encodeURIComponent(pageId) + "/editor", {
            credentials: "same-origin",
            headers: { Accept: "application/json" },
        })
            .then(function (response) {
                if (!response.ok) throw new Error(wsT("workspace-open-failed", "Could not open page"));
                return response.json();
            })
            .then(function (page) {
                var title = document.getElementById("page-title");
                if (title) title.value = page.title || wsT("workspace-untitled", "Untitled");
                renderBlocks(page.blocks || []);
                updateFavorite(Boolean(page.favorite));
                status(wsT("workspace-opened", "Opened"));
                refreshSidebar();
            })
            .catch(function () {
                status(wsT("workspace-open-failed", "Could not open page"));
            });
    }

    function savePage(payload) {
        if (!currentPageId) return Promise.resolve();
        return fetch("/api/ui/pages/" + encodeURIComponent(currentPageId) + "/editor", {
            method: "PUT",
            credentials: "same-origin",
            headers: { "Content-Type": "application/json", Accept: "application/json" },
            body: JSON.stringify(payload),
        }).then(function (response) {
            if (!response.ok) throw new Error(wsT("workspace-save-failed", "Save failed"));
            status(wsT("workspace-saved", "Saved"));
            return response.json();
        });
    }

    function scheduleBlockSave() {
        clearTimeout(saveTimer);
        saveTimer = setTimeout(function () {
            savePage({ blocks: collectBlocks() }).catch(function () {
                status(wsT("workspace-save-failed", "Save failed"));
            });
        }, 600);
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
        var title = document.getElementById("page-title");
        if (title) {
            title.addEventListener("blur", function () {
                savePage({ title: title.value.trim() || wsT("workspace-untitled", "Untitled") }).catch(function () {
                    status(wsT("workspace-save-failed", "Save failed"));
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
                var next = favoriteBtn.dataset.favorite !== "true";
                updateFavorite(next);
                savePage({ favorite: next })
                    .then(refreshSidebar)
                    .catch(function () {
                        updateFavorite(!next);
                        status(wsT("workspace-save-failed", "Save failed"));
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
            });
            blocksContainer.addEventListener("input", function (e) {
                if (e.target.classList.contains("block")) scheduleBlockSave();
            });
            blocksContainer.addEventListener("blur", function (e) {
                if (e.target.classList.contains("block")) scheduleBlockSave();
            }, true);
        }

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
            if (id) openWorkspacePage(id);
            refreshSidebar();
        });

        document.body.addEventListener("htmx:afterSwap", function (e) {
            if (e.target && e.target.id === "page-tree" && !currentPageId) {
                var first = e.target.querySelector(".page-title[data-page-id]");
                if (first) openWorkspacePage(first.dataset.pageId);
            }
        });
    }

    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", initWorkspace);
    } else {
        initWorkspace();
    }

    window.openWorkspacePage = openWorkspacePage;
    window.closeWorkspaceModal = function () {
        var modal = document.getElementById("workspace-modal");
        if (modal) modal.innerHTML = "";
    };
})();
