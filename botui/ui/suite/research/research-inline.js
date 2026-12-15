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
        const sidebar = document.getElementById("research-sidebar");
        const shareStates = new WeakMap();
        let sharePanelSequence = 0;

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
                sidebar.classList.toggle("collapsed");
            });

        document.addEventListener("click", function (e) {
            const viewAll = e.target.closest("#view-all-sources");
            if (!viewAll) return;
            sourcesPanel.classList.remove("hidden");
            sourcesPanel.classList.add("is-expanded");
            viewAll.setAttribute("aria-expanded", "true");
            htmx.ajax("GET", "/api/ui/research/sources?category=all", {
                target: "#sources-list",
            });
        });

        document
            .getElementById("close-sources")
            .addEventListener("click", function () {
                sourcesPanel.classList.add("hidden");
            });

        const exportButton = document.getElementById("export-citations");
        if (exportButton) {
            exportButton.addEventListener("click", function () {
                const query = searchInput.value.trim();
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
            sourcesPanel.classList.remove("hidden");
            item.classList.add("is-open");
            item.scrollIntoView({ behavior: "smooth", block: "center" });
            item.classList.add("highlight");
            setTimeout(() => item.classList.remove("highlight"), 2000);
        }

        document.addEventListener("click", function (e) {
            const citation = e.target.closest(".citation");
            if (citation) {
                const sourceNum = citation.textContent.replace(/[^0-9]/g, "");
                revealSource(
                    sourcesPanel.querySelector(`[data-source="${sourceNum}"]`),
                );
                return;
            }

            const citeBtn = e.target.closest(".btn-cite");
            if (citeBtn) {
                const result = citeBtn.closest(".result-item");
                const id = result ? result.dataset.id : "";
                revealSource(
                    sourcesPanel.querySelector(
                        `.source-detail-card[data-id="${id}"]`,
                    ),
                );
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
                    { target: "#sources-list" },
                );
                if (sourcesPanel) sourcesPanel.classList.remove("hidden");
            }
        });

        document.addEventListener("click", function (e) {
            const relatedItem = e.target.closest(".related-item");
            if (relatedItem) {
                searchInput.value = relatedItem.textContent.trim();
                document.getElementById("research-form").requestSubmit();
                window.scrollTo({ top: 0, behavior: "smooth" });
            }
        });

        document.addEventListener("click", function (e) {
            const trendingTag = e.target.closest(".trending-tag");
            if (trendingTag) {
                searchInput.value =
                    trendingTag.dataset.query || trendingTag.textContent.trim();
                document.getElementById("research-form").requestSubmit();
            }
        });

        document.addEventListener("click", function (e) {
            const copyBtn = e.target.closest('.action-btn[data-research-action="copy"]');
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

        document.addEventListener("click", function (e) {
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
            if (sourcesPanel) sourcesPanel.classList.remove("hidden");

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

        function showManualShareLink(card, shareURL) {
            let panel = card.querySelector(".research-share-link");
            if (!panel) {
                panel = document.createElement("div");
                panel.className = "research-share-link";
                const label = document.createElement("span");
                label.className = "research-share-link-label";
                label.textContent = researchT("research-share-link-label", "Share link");
                const input = document.createElement("input");
                input.type = "url";
                input.readOnly = true;
                input.className = "research-share-link-input";
                input.id = "research-share-link-" + (++sharePanelSequence);
                input.setAttribute("aria-label", researchT("research-share-link-label", "Share link"));
                const copyButton = document.createElement("button");
                copyButton.type = "button";
                copyButton.className = "btn-text research-share-copy-again";
                copyButton.textContent = researchT("research-share-copy-again", "Copy again");
                copyButton.addEventListener("click", function () {
                    copyShareLink(card, input.value);
                });
                panel.append(label, input, copyButton);
                const actions = card.querySelector(".answer-actions");
                if (actions) actions.insertAdjacentElement("afterend", panel);
                else card.appendChild(panel);
            }
            const input = panel.querySelector(".research-share-link-input");
            if (input) {
                input.value = shareURL;
                input.focus();
                input.select();
            }
        }

        function copyShareLink(card, shareURL) {
            if (!navigator.clipboard || typeof navigator.clipboard.writeText !== "function") {
                showManualShareLink(card, shareURL);
                researchToast(researchT("research-share-manual", "Link created. Copy it manually."));
                return Promise.resolve(false);
            }
            return navigator.clipboard.writeText(shareURL).then(function () {
                researchToast(researchT("research-share-copied", "Share link copied"));
                return true;
            }).catch(function () {
                showManualShareLink(card, shareURL);
                researchToast(researchT("research-share-manual", "Link created. Copy it manually."));
                return false;
            });
        }

        function saveCurrentResult(btn) {
            const ans = currentAnswerText(btn);
            fetch("/api/ui/research/collections/save", {
                method: "POST",
                headers: { "Content-Type": "application/json" },
                body: JSON.stringify({ title: researchT("research-shared-title", "Research result"), content: ans, url: "" }),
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
            const card = btn.closest(".result-card");
            if (!card) return;
            const existingState = shareStates.get(card);
            if (existingState && existingState.shareURL) {
                copyShareLink(card, existingState.shareURL);
                return;
            }
            if (existingState && existingState.request) return existingState.request;
            const ans = currentAnswerText(btn);
            const payload = {
                title: searchInput.value.trim() || researchT("research-shared-title", "Research result"),
                content: JSON.stringify({ answer: ans, sources: currentSourcesText() }),
                url: location.href,
            };
            const state = { request: null, shareURL: "" };
            const request = fetch("/api/ui/research/share", {
                method: "POST",
                headers: { "Content-Type": "application/json" },
                body: JSON.stringify(payload),
            })
                .then(function (r) {
                    if (!r.ok) throw new Error("share-request-failed");
                    return r.json();
                })
                .then(function (d) {
                    if (!d || !d.ok || !d.share_url) throw new Error("share-url-missing");
                    state.shareURL = new URL(d.share_url, window.location.origin).href;
                    return copyShareLink(card, state.shareURL);
                })
                .catch(function () {
                    researchToast(researchT("research-share-failed", "Share failed"));
                    return false;
                });
            state.request = request;
            shareStates.set(card, state);
            request.then(function () {
                if (!state.shareURL) shareStates.delete(card);
            });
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

        document.addEventListener("click", function (e) {
            const saveBtn = e.target.closest('.action-btn[data-research-action="save"]');
            const shareBtn = e.target.closest('.action-btn[data-research-action="share"]');
            if (saveBtn) {
                e.preventDefault();
                saveCurrentResult(saveBtn);
            } else if (shareBtn) {
                e.preventDefault();
                shareCurrentResult(shareBtn);
            }
        });

        function updateSourceCounts() {
            fetch("/api/ui/research/source-counts", { credentials: "same-origin" })
                .then(function (response) {
                    return response.ok ? response.json() : null;
                })
                .then(function (counts) {
                    if (!counts) return;
                    [
                        ["count-all", counts.all],
                        ["count-web", counts.web],
                        ["count-docs", counts.docs],
                        ["count-kb", counts.kb],
                    ].forEach(function (entry) {
                        const node = document.getElementById(entry[0]);
                        if (node) node.textContent = String(entry[1] || 0);
                    });
                })
                .catch(function () {});
        }

        document.addEventListener("click", function (e) {
            const collectionItem = e.target.closest(".collection-item");
            if (collectionItem) {
                const collectionId = collectionItem.dataset.id;
                htmx.ajax("GET", `/api/ui/research/collections/${collectionId}`, {
                    target: "#main-results",
                });
            }
        });

        document.addEventListener("click", function (e) {
            const recentItem = e.target.closest(".recent-item");
            if (recentItem) {
                searchInput.value = recentItem.dataset.query;
                document.getElementById("research-form").requestSubmit();
            }
        });

        const shareParam = new URLSearchParams(location.search).get("share");
        if (shareParam) openSharedResult(shareParam);

        // #3464 — the failed-search state lives in research-pins.js; resubmitting
        // belongs to the module that owns the form. It only runs from the
        // explicit Retry click, never automatically.
        window.GBResearchRetrySearch = function (query) {
            if (query !== null && query !== undefined) searchInput.value = query;
            const form = document.getElementById("research-form");
            if (form) form.requestSubmit();
        };

        window.toggleResearchSidebar = function () {
            sidebar.classList.toggle("open");
        };
    })();
