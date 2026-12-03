"use strict";

if (window.GBAppLifecycle) GBAppLifecycle.begin("research");
(function () {
        const searchInput = document.getElementById("search-input");
        const suggestionsPanel = document.getElementById("suggestions-panel");
        const resultsContainer = document.getElementById("main-results");
        const sourcesPanel = document.getElementById("sources-panel");
        const sidebar = document.getElementById("research-sidebar");

        // Auto-resize textarea
        searchInput.addEventListener("input", function () {
            this.style.height = "auto";
            this.style.height = Math.min(this.scrollHeight, 120) + "px";
        });

        // Handle Enter to submit (Shift+Enter for new line)
        searchInput.addEventListener("keydown", function (e) {
            if (e.key === "Enter" && !e.shiftKey) {
                e.preventDefault();
                document.getElementById("research-form").requestSubmit();
            }
        });

        // Focus modes
        document.querySelectorAll(".focus-btn").forEach((btn) => {
            btn.addEventListener("click", function () {
                document
                    .querySelectorAll(".focus-btn")
                    .forEach((b) => b.classList.remove("active"));
                this.classList.add("active");
                document.getElementById("focus-mode").value =
                    this.dataset.focus;
            });
        });

        // Pro search toggle
        document
            .getElementById("pro-search-toggle")
            .addEventListener("change", function () {
                document.getElementById("pro-mode").value = this.checked;
            });

        // Suggestion cards
        document.querySelectorAll(".suggestion-card").forEach((card) => {
            card.addEventListener("click", function () {
                searchInput.value = this.dataset.query;
                searchInput.style.height = "auto";
                searchInput.style.height = searchInput.scrollHeight + "px";
                document.getElementById("research-form").requestSubmit();
            });
        });

        // Prompt chips
        document.querySelectorAll(".prompt-chip").forEach((chip) => {
            chip.addEventListener("click", function () {
                const prompt = this.dataset.prompt;
                const currentValue = searchInput.value.trim();

                const prefixes = {
                    explain: "Explain ",
                    compare: "Compare ",
                    summarize: "Summarize ",
                    analyze: "Analyze ",
                    "pros-cons": "What are the pros and cons of ",
                    "how-to": "How to ",
                };

                searchInput.value = prefixes[prompt] + currentValue;
                searchInput.focus();
            });
        });

        // Toggle sidebar
        document
            .getElementById("toggle-research-sidebar")
            .addEventListener("click", function () {
                sidebar.classList.toggle("collapsed");
            });

        // View all sources
        document.addEventListener("click", function (e) {
            if (
                e.target.id === "view-all-sources" ||
                e.target.closest("#view-all-sources")
            ) {
                sourcesPanel.classList.remove("hidden");
            }
        });

        // Close sources panel
        document
            .getElementById("close-sources")
            .addEventListener("click", function () {
                sourcesPanel.classList.add("hidden");
            });

        // Citation click handler
        document.addEventListener("click", function (e) {
            if (e.target.classList.contains("citation")) {
                const sourceNum = e.target.textContent;
                sourcesPanel.classList.remove("hidden");

                // Scroll to source in panel
                const sourceCard = sourcesPanel.querySelector(
                    `[data-source="${sourceNum}"]`,
                );
                if (sourceCard) {
                    sourceCard.scrollIntoView({
                        behavior: "smooth",
                        block: "center",
                    });
                    sourceCard.classList.add("highlight");
                    setTimeout(
                        () => sourceCard.classList.remove("highlight"),
                        2000,
                    );
                }
            }
        });

        // Related question click
        document.addEventListener("click", function (e) {
            const relatedItem = e.target.closest(".related-item");
            if (relatedItem) {
                searchInput.value = relatedItem.textContent.trim();
                document.getElementById("research-form").requestSubmit();
                window.scrollTo({ top: 0, behavior: "smooth" });
            }
        });

        // Trending tag click
        document.addEventListener("click", function (e) {
            const trendingTag = e.target.closest(".trending-tag");
            if (trendingTag) {
                searchInput.value =
                    trendingTag.dataset.query || trendingTag.textContent.trim();
                document.getElementById("research-form").requestSubmit();
            }
        });

        // Copy answer
        document.addEventListener("click", function (e) {
            const copyBtn = e.target.closest('.action-btn[title="Copy"]');
            if (copyBtn) {
                const content = document.getElementById("answer-content");
                if (content) {
                    navigator.clipboard.writeText(content.innerText);

                    // Show feedback
                    const originalTitle = copyBtn.title;
                    copyBtn.title = "Copied!";
                    setTimeout(() => (copyBtn.title = originalTitle), 2000);
                }
            }
        });

        // Export to Paper
        document.addEventListener("click", function (e) {
            const exportBtn = e.target.closest(
                '.action-btn[title="Export to Paper"]',
            );
            if (exportBtn) {
                const content = document.getElementById("answer-content");
                if (content) {
                    // Send to Paper via HTMX
                    htmx.ajax("POST", "/api/ui/paper/import", {
                        values: {
                            content: content.innerHTML,
                            title: searchInput.value,
                        },
                    }).then(() => {
                        // Navigate to Paper
                        window.location.hash = "#paper";
                    });
                }
            }
        });

        // Source category click
        document.querySelectorAll(".source-category").forEach((cat) => {
            cat.addEventListener("click", function () {
                const category = this.dataset.category;
                htmx.ajax("GET", `/api/ui/research/sources?category=${category}`, {
                    target: "#sources-list",
                });
                sourcesPanel.classList.remove("hidden");
            });
        });

        // Handle search results display
        htmx.on("#main-results", "htmx:afterSwap", function () {
            // Hide suggestions when results are shown
            suggestionsPanel.classList.add("hidden");

            // Use the result-template to ensure every rendered card carries the
            // answer action buttons (Save to Collection / Share / etc.).
            useResultTemplate();

            // Update source counts
            updateSourceCounts();
        });

        function useResultTemplate() {
            const tpl = document.getElementById("result-template");
            if (!tpl) return;
            document.querySelectorAll("#main-results .result-card").forEach(function (card) {
                if (card.querySelector(".answer-actions")) return;
                const content = card.querySelector(".answer-content");
                const actions = tpl.content.querySelector(".answer-actions");
                if (actions && content) {
                    card.appendChild(actions.cloneNode(true));
                }
            });
        }

        function researchToast(msg) {
            let host = document.getElementById("research-toast");
            if (!host) {
                host = document.createElement("div");
                host.id = "research-toast";
                host.setAttribute("role", "status");
                host.setAttribute("aria-live", "polite");
                host.setAttribute("aria-atomic", "true");
                host.style.cssText =
                    "position:fixed;bottom:16px;left:16px;background:var(--id-ink);color:var(--id-gray-200);" +
                    "padding:8px 12px;border-radius: var(--id-radius-sm);font-size: var(--id-text-xs);z-index:var(--z-system);opacity:0;" +
                    "transition:opacity .2s;box-shadow:0 4px 12px color-mix(in srgb, var(--id-ink) 30%, transparent)";
                document.body.appendChild(host);
            }
            host.textContent = msg;
            host.style.opacity = "1";
            setTimeout(function () { host.style.opacity = "0"; }, 2600);
        }

        function currentAnswerText(btn) {
            const card = btn.closest(".result-card");
            const ac = card ? card.querySelector(".answer-content") : null;
            return ac ? ac.innerText.trim() : "";
        }

        function saveCurrentResult(btn) {
            const ans = currentAnswerText(btn);
            fetch("/api/ui/research/collections/save", {
                method: "POST",
                headers: { "Content-Type": "application/json" },
                body: JSON.stringify({ title: "Research result", content: ans, url: "" }),
            })
                .then(function (r) { return r.json(); })
                .then(function (d) {
                    researchToast(d && d.ok ? "Saved to collection" : "Save failed");
                })
                .catch(function () { researchToast("Save failed"); });
        }

        function shareCurrentResult(btn) {
            const ans = currentAnswerText(btn);
            fetch("/api/ui/research/share", {
                method: "POST",
                headers: { "Content-Type": "application/json" },
                body: JSON.stringify({ title: "Research result", content: ans, url: "" }),
            })
                .then(function (r) { return r.json(); })
                .then(function (d) {
                    if (d && d.ok && d.share_url) {
                        if (navigator.clipboard) {
                            navigator.clipboard.writeText(location.origin + d.share_url);
                        }
                        researchToast("Share link copied");
                    } else {
                        researchToast("Share failed");
                    }
                })
                .catch(function () { researchToast("Share failed"); });
        }

        document.addEventListener("click", function (e) {
            const saveBtn = e.target.closest('.action-btn[title="Save to Collection"]');
            const shareBtn = e.target.closest('.action-btn[title="Share"]');
            if (saveBtn) {
                e.preventDefault();
                saveCurrentResult(saveBtn);
            } else if (shareBtn) {
                e.preventDefault();
                shareCurrentResult(shareBtn);
            }
        });

        function updateSourceCounts() {
            htmx.ajax("GET", "/api/ui/research/source-counts", {
                swap: "none",
            }).then((response) => {
                // Update counts in sidebar
            });
        }

        // Collection item click
        document.addEventListener("click", function (e) {
            const collectionItem = e.target.closest(".collection-item");
            if (collectionItem) {
                const collectionId = collectionItem.dataset.id;
                htmx.ajax("GET", `/api/ui/research/collections/${collectionId}`, {
                    target: "#main-results",
                });
            }
        });

        // Recent item click
        document.addEventListener("click", function (e) {
            const recentItem = e.target.closest(".recent-item");
            if (recentItem) {
                searchInput.value = recentItem.dataset.query;
                document.getElementById("research-form").requestSubmit();
            }
        });

        // Mobile sidebar toggle
        window.toggleResearchSidebar = function () {
            sidebar.classList.toggle("open");
        };
    })();
