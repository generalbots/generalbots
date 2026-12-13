"use strict";

if (window.GBAppLifecycle) GBAppLifecycle.begin("research");
(function () {
        function researchT(key, fallback, params) {
            return window.gbT ? window.gbT(key, fallback, params) : fallback;
        }

        const searchInput = document.getElementById("search-input");
        const suggestionsPanel = document.getElementById("suggestions-panel");
        const resultsContainer = document.getElementById("main-results");
        const sourcesPanel = document.getElementById("sources-panel");
        const root = document.getElementById("research-app");
        const sources = root.querySelector("#sources-list");
        const categorySources = root.querySelector("#category-sources");
        const toggle = root.querySelector("#toggle-sources");
        const compact = window.matchMedia("(max-width: 1024px)");
        function showSources(open, category = false) {
            sourcesPanel.classList.toggle("hidden", !open);
            toggle.setAttribute("aria-expanded", String(open));
            sources.hidden = category;
            categorySources.hidden = !category;
        }
        showSources(!compact.matches);
        toggle.addEventListener("click", () => showSources(sourcesPanel.classList.contains("hidden")));
        const sidebar = document.getElementById("research-sidebar");

        searchInput.addEventListener("input", function () {
            this.style.height = "auto";
            this.style.height = Math.min(this.scrollHeight, 120) + "px";
        });

        searchInput.addEventListener("keydown", function (e) {
            if (e.key === "Enter" && !e.shiftKey) {
                e.preventDefault();
                document.getElementById("research-form").requestSubmit();
            }
        });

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

        document
            .getElementById("pro-search-toggle")
            .addEventListener("change", function () {
                document.getElementById("pro-mode").value = this.checked;
            });

        document.querySelectorAll(".suggestion-card").forEach((card) => {
            card.addEventListener("click", function () {
                searchInput.value = this.dataset.query;
                searchInput.style.height = "auto";
                searchInput.style.height = searchInput.scrollHeight + "px";
                document.getElementById("research-form").requestSubmit();
            });
        });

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

        document
            .getElementById("toggle-research-sidebar")
            .addEventListener("click", function () {
                if (window.matchMedia("(max-width: 768px)").matches) sidebar.classList.remove("open");
                else sidebar.classList.toggle("collapsed");
            });

        root.addEventListener("click", function (e) {
            if (
                e.target.id === "view-all-sources" ||
                e.target.closest("#view-all-sources")
            ) {
                showSources(true);
            }
        });

        document
            .getElementById("close-sources")
            .addEventListener("click", function () {
                showSources(false);
                toggle.focus();
            });

        const exportButton = document.getElementById("export-citations");
        if (exportButton) {
            exportButton.addEventListener("click", function () {
                const query = resultsContainer.querySelector(".search-results")?.dataset.query?.trim();
                if (!query) {
                    if (window.showNotification) {
                        window.showNotification(researchT("research-search-first", "Run a search first"));
                    }
                    return;
                }
                fetch(
                    `/api/ui/research/export/citations?format=json&q=${encodeURIComponent(query)}`,
                    { credentials: "same-origin" },
                )
                    .then((response) => {
                        if (!response.ok) throw new Error(researchT("research-export-failed", "Export failed"));
                        return response.json();
                    })
                    .then((data) => {
                        return navigator.clipboard
                            .writeText(data.bibtex || "")
                            .then(() => {
                                if (window.showNotification) {
                                    window.showNotification(
                                        researchT("research-bibtex-copied", "BibTeX for {count} results copied", { count: data.count || 0 }),
                                    );
                                }
                            });
                    })
                    .catch(() => {
                        if (window.showNotification) {
                            window.showNotification(researchT("research-export-failed", "Export failed"));
                        }
                    });
            });
        }

        function revealSource(item) {
            if (!item || !sourcesPanel) return;
            showSources(true);
            item.scrollIntoView({ behavior: "smooth", block: "center" });
            item.classList.add("highlight");
            setTimeout(() => item.classList.remove("highlight"), 2000);
        }

        root.addEventListener("click", function (e) {
            const citation = e.target.closest(".citation, .source-card[data-source]");
            const action = e.target.closest(".btn-view, .btn-cite");
            if (citation || action) {
                const id = action?.closest(".result-item")?.dataset.id;
                const card = Array.from(sources.querySelectorAll(".source-detail-card")).find(
                    node => citation ? node.dataset.source === citation.dataset.source : node.dataset.id === id,
                );
                if (!card) return;
                revealSource(card);
                const link = card.querySelector("a.source-action-btn");
                if (action?.matches(".btn-view") && link) link.click();
                else if (!link) card.classList.add("is-open");
                card.querySelector(".source-action-btn")?.focus({ preventScroll: true });
                return;
            }

            const openBtn = e.target.closest(".btn-open-source");
            if (openBtn) {
                const card = openBtn.closest(".source-detail-card");
                if (card) card.classList.toggle("is-open");
                return;
            }

            const category = e.target.closest(".source-category");
            if (category) {
                const value = category.dataset.category || "all";
                htmx.ajax(
                    "GET",
                    `/api/ui/research/sources?category=${encodeURIComponent(value)}`,
                    { target: "#category-sources" },
                );
                sidebar.classList.remove("open");
                showSources(true, true);
            }
        });

        root.addEventListener("click", function (e) {
            const relatedItem = e.target.closest(".related-item");
            if (relatedItem) {
                searchInput.value = relatedItem.textContent.trim();
                document.getElementById("research-form").requestSubmit();
                window.scrollTo({ top: 0, behavior: "smooth" });
            }
        });

        root.addEventListener("click", function (e) {
            const trendingTag = e.target.closest(".trending-tag");
            if (trendingTag) {
                searchInput.value =
                    trendingTag.dataset.query || trendingTag.textContent.trim();
                document.getElementById("research-form").requestSubmit();
            }
        });

        root.addEventListener("click", function (e) {
            const copyBtn = e.target.closest('.action-btn[title="Copy"]');
            if (copyBtn) {
                const content = document.getElementById("answer-content");
                if (content) {
                    navigator.clipboard.writeText(content.innerText);

                    const originalTitle = copyBtn.title;
                    copyBtn.title = "Copied!";
                    setTimeout(() => (copyBtn.title = originalTitle), 2000);
                }
            }
        });

        root.addEventListener("click", function (e) {
            const exportBtn = e.target.closest(
                '.action-btn[title="Export to Paper"]',
            );
            if (exportBtn) {
                const content = document.getElementById("answer-content");
                if (content) {
                    htmx.ajax("POST", "/api/ui/paper/import", {
                        values: {
                            content: content.innerHTML,
                            title: searchInput.value,
                        },
                    }).then(() => {
                        window.location.hash = "#paper";
                    });
                }
            }
        });

        htmx.on("#main-results", "htmx:afterSwap", function () {
            suggestionsPanel.classList.add("hidden");
            sidebar.classList.remove("open");
            showSources(!compact.matches);
            const cards = sources.querySelectorAll(".source-detail-card");
            const preview = document.querySelector("#result-template")?.content.querySelector(".sources-preview")?.cloneNode(true);
            if (cards.length && preview && !resultsContainer.querySelector("#sources-preview")) {
                const list = preview.querySelector("#sources-preview");
                for (const card of Array.from(cards).slice(0, 3)) {
                    const button = document.createElement("button");
                    button.type = "button";
                    button.className = "source-card";
                    button.dataset.source = card.dataset.source;
                    button.textContent = card.querySelector(".source-detail-title").textContent;
                    list.appendChild(button);
                }
                const results = resultsContainer.querySelector(".results-list");
                if (results) results.before(preview);
            }

            useResultTemplate();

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

        function currentSourcesText() {
            const list = document.getElementById("sources-list");
            return list ? list.innerText.trim() : "";
        }

        function saveCurrentResult(btn) {
            const result = btn.closest(".result-item");
            const ans = result?.querySelector(".result-snippet")?.innerText || currentAnswerText(btn);
            const title = result?.querySelector(".result-title")?.innerText || searchInput.value;
            const source = Array.from(sources.querySelectorAll(".source-detail-card")).find(
                node => node.dataset.id === result?.dataset.id,
            );
            const url = source?.querySelector("a.source-action-btn")?.href || "";
            fetch("/api/ui/research/collections/save", {
                method: "POST",
                headers: { "Content-Type": "application/json" },
                body: JSON.stringify({ title, content: ans, url }),
            })
                .then(function (r) { return r.json(); })
                .then(function (d) {
                    researchToast(d && d.ok
                        ? researchT("research-save-saved", "Saved to collection")
                        : researchT("research-save-failed", "Save failed"));
                })
                .catch(function () { researchToast(researchT("research-save-failed", "Save failed")); });
        }

        function shareCurrentResult(btn) {
            const ans = currentAnswerText(btn);
            const payload = {
                title: searchInput.value.trim() || researchT("research-shared-title", "Research result"),
                content: JSON.stringify({ answer: ans, sources: currentSourcesText() }),
                url: location.href,
            };
            fetch("/api/ui/research/share", {
                method: "POST",
                headers: { "Content-Type": "application/json" },
                body: JSON.stringify(payload),
            })
                .then(function (r) { return r.json(); })
                .then(function (d) {
                    if (d && d.ok && d.share_url) {
                        if (navigator.clipboard) {
                            navigator.clipboard.writeText(location.origin + d.share_url);
                        }
                        researchToast(researchT("research-share-copied", "Share link copied"));
                    } else {
                        researchToast(researchT("research-share-failed", "Share failed"));
                    }
                })
                .catch(function () { researchToast(researchT("research-share-failed", "Share failed")); });
        }

        function renderSharedResult(title, answer, sources) {
            resultsContainer.innerHTML = "";
            const card = document.createElement("div");
            card.className = "result-card";
            const answerWrap = document.createElement("div");
            answerWrap.className = "result-answer";
            const heading = document.createElement("h3");
            heading.textContent = title;
            const content = document.createElement("div");
            content.className = "answer-content";
            content.textContent = answer;
            answerWrap.appendChild(heading);
            answerWrap.appendChild(content);
            card.appendChild(answerWrap);
            resultsContainer.appendChild(card);

            suggestionsPanel.classList.add("hidden");
            if (sources) {
                const sourcesList = document.getElementById("sources-list");
                if (sourcesList) sourcesList.textContent = sources;
                if (sourcesPanel) sourcesPanel.classList.remove("hidden");
            }
        }

        function openSharedResult(shareId) {
            fetch("/api/ui/research/share/" + encodeURIComponent(shareId), {
                credentials: "same-origin",
            })
                .then(function (r) { return r.ok ? r.json() : null; })
                .then(function (d) {
                    if (!d || !d.ok) {
                        researchToast(researchT("research-share-failed", "Share failed"));
                        return;
                    }
                    let answer = d.content || "";
                    let sources = "";
                    try {
                        const parsed = JSON.parse(answer);
                        if (parsed && typeof parsed === "object") {
                            answer = parsed.answer || "";
                            sources = parsed.sources || "";
                        }
                    } catch (_error) {
                        // Older shares stored the answer as plain text.
                    }
                    renderSharedResult(
                        d.title || researchT("research-shared-title", "Research result"),
                        answer,
                        sources,
                    );
                })
                .catch(function () { researchToast(researchT("research-share-failed", "Share failed")); });
        }

        root.addEventListener("click", function (e) {
            const saveBtn = e.target.closest('.btn-save, .action-btn[title="Save to Collection"]');
            const shareBtn = e.target.closest('.action-btn[title="Share"]');
            if (saveBtn) {
                e.preventDefault();
                saveCurrentResult(saveBtn);
            } else if (shareBtn) {
                e.preventDefault();
                shareCurrentResult(shareBtn);
            }
        });

        async function updateSourceCounts() {
            try {
                const response = await fetch("/api/ui/research/source-counts");
                if (!response.ok) return;
                const counts = await response.json();
                for (const key of ["all", "docs", "web", "kb"]) {
                    const label = root.querySelector("#count-" + key);
                    if (label) label.textContent = counts[key] ?? "—";
                }
            } catch {
                // The search results remain usable if counts are unavailable.
            }
        }
        updateSourceCounts();

        root.addEventListener("click", function (e) {
            const collectionItem = e.target.closest(".collection-item");
            if (collectionItem && !e.target.closest("[hx-get]")) {
                const collectionId = collectionItem.dataset.id;
                htmx.ajax("GET", `/api/ui/research/collections/${collectionId}`, {
                    target: "#main-results",
                });
            }
        });

        root.addEventListener("click", function (e) {
            const recentItem = e.target.closest(".recent-item");
            if (recentItem) {
                searchInput.value = recentItem.dataset.query;
                document.getElementById("research-form").requestSubmit();
            }
        });

        root.querySelector("#research-menu").addEventListener("click", () => sidebar.classList.toggle("open"));
        const shareParam = new URLSearchParams(location.search).get("share");
        if (shareParam) openSharedResult(shareParam);

        window.toggleResearchSidebar = function () {
            sidebar.classList.toggle("open");
        };
    })();
