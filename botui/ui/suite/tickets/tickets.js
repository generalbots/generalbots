if (window.GBAppLifecycle) GBAppLifecycle.begin("tickets");
(function () {
    function t(key, fallback, params) {
        return window.gbT ? window.gbT(key, fallback, params) : fallback;
    }
    function esc(value) {
        return String(value == null ? "" : value)
            .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
            .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
    }
    function ticketWriteHeaders(headers) {
        const out = Object.assign({}, headers || {});
        if (!out["X-CSRF-Token"] && !out["x-csrf-token"]) {
            const match = String(document.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
            if (match && match[1]) {
                try { out["X-CSRF-Token"] = decodeURIComponent(match[1]); }
                catch (_error) { out["X-CSRF-Token"] = match[1]; }
            }
        }
        return out;
    }
    const tabs = document.querySelectorAll(".tickets-header .tickets-tab");
    const filters = document.querySelectorAll(".tickets-list-header .list-filters select");
    function loadFilteredTickets() {
        const active = document.querySelector(".tickets-header .tickets-tab.active");
        const params = new URLSearchParams({ status: active?.dataset.view || "all" });
        filters.forEach(filter => params.set(filter.name, filter.value));
        htmx.ajax("GET", "/api/ui/tickets?" + params.toString(), "#tickets-list-body");
    }
    tabs.forEach(tab => {
        tab.addEventListener("click", function () {
            tabs.forEach(item => item.classList.toggle("active", item === this));
            const cases = document.querySelector('.itsm-tab[data-view="tickets"]');
            if (cases && !cases.classList.contains("active")) window.showItSmSection("tickets", cases);
            else loadFilteredTickets();
        });
    });
    filters.forEach(filter => filter.addEventListener("change", loadFilteredTickets));

    const search = document.querySelector('.tickets-search input[name="q"]');
    const results = document.getElementById("tickets-search-results");
    if (search && results) {
        let requested = "";
        function clearResults() {
            requested = "";
            results.replaceChildren();
        }
        search.addEventListener("input", clearResults);
        search.addEventListener("keydown", function (event) {
            if (event.key === "Escape") clearResults();
        });
        search.addEventListener("htmx:beforeRequest", function (event) {
            requested = search.value;
            if (!requested.trim()) event.preventDefault();
        });
        results.addEventListener("htmx:beforeSwap", function (event) {
            if (!requested || requested !== search.value) event.detail.shouldSwap = false;
        });
    }

    const __dl = window.__gbAppParams__ || {};
    let selectedTicketId = null;
    let latestDetailPath = "";
    const noteAttempts = {};

    function noteRequestId(ticketId, text) {
        const previous = noteAttempts[ticketId];
        if (previous && previous.text === text) return previous.requestId;
        const suffix = window.crypto && typeof window.crypto.randomUUID === "function"
            ? window.crypto.randomUUID()
            : Date.now().toString(36) + "-" + Math.random().toString(36).slice(2);
        const requestId = "note-" + suffix;
        noteAttempts[ticketId] = { text: text, requestId: requestId };
        return requestId;
    }

    function pathOnly(url) {
        let text = String(url || "");
        const absolute = /^[a-z]+:\/\/[^/]+(\/.*)$/i.exec(text);
        if (absolute) text = absolute[1];
        const cut = text.indexOf("?");
        if (cut >= 0) text = text.slice(0, cut);
        return text;
    }

    function markSelected(ticketId) {
        document.querySelectorAll(".ticket-card").forEach(function (item) {
            const active = item.dataset.id === ticketId;
            if (active) {
                item.classList.add("selected");
                item.setAttribute("aria-current", "true");
            } else {
                item.classList.remove("selected");
                item.removeAttribute("aria-current");
            }
        });
        document.querySelectorAll(".sla-queue-item").forEach(function (item) {
            const active = item.dataset.id === ticketId;
            if (active) {
                item.classList.add("selected");
                item.setAttribute("aria-current", "true");
            } else {
                item.classList.remove("selected");
                item.removeAttribute("aria-current");
            }
        });
    }

    function requireSuccessfulTicketAction(response) {
        if (!response.ok) throw new Error("HTTP " + response.status);
        return response;
    }

    function reportTicketActionFailure(error, action) {
        if (window.gbLogError) window.gbLogError(error, action);
        else console.error(action, error);
        const message = window.gbT
            ? window.gbT("tickets-action-failed", "Could not update the ticket. Try again.")
            : "Could not update the ticket. Try again.";
        if (window.GBModal && typeof window.GBModal.alert === "function") {
            window.GBModal.alert(message);
        }
    }

    if (__dl.ticket_id) {
        const __target = __dl.ticket_id;
        let __tries = 0;
        const __try = function () {
            const target = Array.prototype.find.call(
                document.querySelectorAll('.ticket-card'),
                function (item) { return item.dataset.id === __target; }
            );
            if (window.selectTicket && target) {
                window.selectTicket(__target);
                return;
            }
            if (__tries++ < 15) { setTimeout(__try, 500); }
        };
        setTimeout(__try, 400);
    }

    document.getElementById("tickets-new-btn").addEventListener("click", function () {
        openTicketsModal();
    });

    window.openTicketsModal = function () {
        var modal = document.getElementById("tickets-modal");
        if (!modal) return;
        modal.classList.add("open");
    };

    window.closeTicketsModal = function () {
        var modal = document.getElementById("tickets-modal");
        if (!modal) return;
        modal.classList.remove("open");
    };

    window.selectTicket = function (ticketId) {
        selectedTicketId = ticketId;
        markSelected(ticketId);
        htmx.ajax("GET", "/api/ui/tickets/" + ticketId, "#ticket-detail");
        // #3219 — the Related panel mounts on the same detail surface.
        document.dispatchEvent(new CustomEvent("ticket:opened", {
            detail: { id: ticketId }
        }));
    };

    window.getSelectedTicketId = function () {
        return selectedTicketId;
    };

    // Compare requests per target so a delayed response cannot replace newer filters.
    const latestLists = new WeakMap();
    function listTarget(target) {
        return target && (target.id === "tickets-list-body" || target.id === "itsm-content");
    }
    document.body.addEventListener("htmx:beforeRequest", function (event) {
        const detail = event && event.detail;
        if (listTarget(detail?.target)) latestLists.set(detail.target, detail.xhr);
        if (!detail || !detail.target || detail.target.id !== "ticket-detail") return;
        const path = detail.requestConfig && detail.requestConfig.path;
        if (typeof path === "string" && path) latestDetailPath = pathOnly(path);
    });
    document.body.addEventListener("htmx:beforeSwap", function (event) {
        const detail = event && event.detail;
        if (listTarget(detail?.target) && latestLists.has(detail.target) &&
            latestLists.get(detail.target) !== detail.xhr) detail.shouldSwap = false;
        if (!detail || !detail.target || detail.target.id !== "ticket-detail") return;
        let path = detail.requestConfig && detail.requestConfig.path;
        if ((typeof path !== "string" || !path) && detail.xhr && detail.xhr.responseURL) {
            path = pathOnly(detail.xhr.responseURL);
        }
        if (typeof path !== "string" || !path || !latestDetailPath) return;
        if (pathOnly(path) !== latestDetailPath) detail.shouldSwap = false;
    });

    // #3515 — the rendered list uses `.ticket-card`; selecting with the mouse
    // or keyboard goes through the same path and keeps the row anchored.
    document.addEventListener("click", function (event) {
        var card = event.target.closest(".ticket-card");
        if (!card || event.target.closest("button, a")) return;
        if (card.dataset.id) window.selectTicket(card.dataset.id);
    });
    document.addEventListener("keydown", function (event) {
        if (event.key !== "Enter" && event.key !== " ") return;
        var card = event.target.closest(".ticket-card");
        if (!card || event.target.closest("button, a")) return;
        event.preventDefault();
        if (card.dataset.id) window.selectTicket(card.dataset.id);
    });

    window.changeTicketStatus = function (ticketId, newStatus) {
        fetch("/api/tickets/" + ticketId + "/status", {
            method: "PUT",
            credentials: "same-origin",
            headers: ticketWriteHeaders({ "Content-Type": "application/json" }),
            body: JSON.stringify({ status: newStatus })
        }).then(requireSuccessfulTicketAction).then(function() {
            htmx.ajax("GET", "/api/ui/tickets/" + ticketId, "#ticket-detail");
            refreshTicketsList();
        })
          .catch(function (fetchError) {
            reportTicketActionFailure(fetchError, "changeTicketStatus");
          });
    };

    window.assignTicket = function (ticketId) {
        GBModal.prompt(t("tickets-assign-prompt", "Assign to (email or name):"), function (assignee) {
            var normalizedAssignee = String(assignee || "").trim();
            if (!normalizedAssignee) return;
            fetch("/api/tickets/" + ticketId + "/assign", {
                method: "PUT",
                credentials: "same-origin",
                headers: ticketWriteHeaders({ "Content-Type": "application/json" }),
                body: JSON.stringify({ assignee: normalizedAssignee })
            }).then(requireSuccessfulTicketAction).then(function() {
                htmx.ajax("GET", "/api/ui/tickets/" + ticketId, "#ticket-detail");
                refreshTicketsList();
            })
              .catch(function (fetchError) {
                reportTicketActionFailure(fetchError, "assignTicket");
              });
        });
    };

    window.addTicketNote = function (ticketId) {
        var note = document.getElementById("note-input-" + ticketId);
        if (!note || !note.value.trim()) return;
        var submitted = note.value;
        var trimmed = submitted.trim();
        var requestId = noteRequestId(ticketId, trimmed);
        fetch("/api/tickets/" + ticketId + "/activities", {
            method: "POST",
            credentials: "same-origin",
            headers: ticketWriteHeaders({ "Content-Type": "application/json" }),
            body: JSON.stringify({
                activity_type: "internal_note",
                description: trimmed,
                actor_name: (window.gbCurrentUser && window.gbCurrentUser.email) || "User",
                client_request_id: requestId
            })
        }).then(function(response) {
            if (!response.ok) throw new Error("HTTP " + response.status);
            if (noteAttempts[ticketId] && noteAttempts[ticketId].requestId === requestId) {
                delete noteAttempts[ticketId];
            }
            if (note.value === submitted) note.value = "";
            if (note.isConnected && !note.value.trim()) {
                htmx.ajax("GET", "/api/ui/tickets/" + ticketId, "#ticket-detail");
            }
        })
          .catch(function (fetchError) {
            window.gbLogError ? gbLogError(fetchError, "addTicketNote")
                                : console.error("addTicketNote", fetchError);
          });
    };

    window.deleteTicket = function (ticketId) {
        GBModal.confirm(t("tickets-delete-confirm", "Are you sure you want to delete this ticket?"), function () {
            fetch("/api/tickets/" + ticketId, {
                method: "DELETE",
                credentials: "same-origin",
                headers: ticketWriteHeaders()
            }).then(requireSuccessfulTicketAction).then(function() {
                document.getElementById("ticket-detail").innerHTML =
                    '<div class="ticket-detail-empty"><p>' +
                    t("tickets-select-case", "Select a case to view details") + '</p></div>';
                refreshTicketsList();
            })
              .catch(function (fetchError) {
                reportTicketActionFailure(fetchError, "deleteTicket");
              });
        });
    };

    window.resolveTicket = function (ticketId) {
        fetch("/api/tickets/" + ticketId + "/resolve", {
            method: "PUT", credentials: "same-origin", headers: ticketWriteHeaders()
        }).then(requireSuccessfulTicketAction).then(function() {
            htmx.ajax("GET", "/api/ui/tickets/" + ticketId, "#ticket-detail");
            refreshTicketsList();
        })
          .catch(function (fetchError) {
            reportTicketActionFailure(fetchError, "resolveTicket");
          });
    };

    window.closeTicket = function (ticketId) {
        fetch("/api/tickets/" + ticketId + "/close", {
            method: "PUT", credentials: "same-origin", headers: ticketWriteHeaders()
        }).then(requireSuccessfulTicketAction).then(function() {
            htmx.ajax("GET", "/api/ui/tickets/" + ticketId, "#ticket-detail");
            refreshTicketsList();
        })
          .catch(function (fetchError) {
            reportTicketActionFailure(fetchError, "closeTicket");
          });
    };

    window.reopenTicket = function (ticketId) {
        fetch("/api/tickets/" + ticketId + "/reopen", {
            method: "PUT", credentials: "same-origin", headers: ticketWriteHeaders()
        }).then(requireSuccessfulTicketAction).then(function() {
            htmx.ajax("GET", "/api/ui/tickets/" + ticketId, "#ticket-detail");
            refreshTicketsList();
        })
          .catch(function (fetchError) {
            reportTicketActionFailure(fetchError, "reopenTicket");
          });
    };

    window.refreshTicketsList = function () {
        loadFilteredTickets();
        if (window.refreshSlaQueue) window.refreshSlaQueue();
    };

    window.showItSmSection = function (section, btn) {
        document.querySelectorAll(".itsm-tab").forEach(function (t) {
            t.classList.remove("active");
        });
        if (btn) btn.classList.add("active");

        var container = document.getElementById("itsm-content");
        var main = document.querySelector(".tickets-container .tickets-main");
        if (main) main.style.display = section === "tickets" ? "" : "none";

        if (section === "tickets") {
            if (container) {
                latestLists.set(container, null);
                container.innerHTML = "";
            }
            refreshTicketsList();
            return;
        }

        if (section === "problems" || section === "changes") {
            htmx.ajax("GET", "/api/ui/tickets?record_type=" + section, { target: "#itsm-content" });
        } else if (section === "cis") {
            htmx.ajax("GET", "/api/ui/tickets/cis", { target: "#itsm-content" });
        } else if (section === "kb") {
            htmx.ajax("GET", "/api/ui/tickets/kb", { target: "#itsm-content" });
        }
    };

    window.requestAiSuggestion = function (ticketId) {
        var el = document.getElementById("ai-suggestions");
        if (el) el.textContent = t("tickets-ai-analyzing", "Analyzing...");
        fetch("/api/tickets/" + ticketId + "/ai-suggest", { credentials: "same-origin" }).then(function(r) { return r.json(); }).then(function(data) {
            if (el) {
                var suggestion = data.reasoning
                    || t("tickets-ai-category-priority", "Category: {category}, Priority: {priority}", {
                        category: data.suggested_category || "-",
                        priority: data.suggested_priority || "-"
                    }) + " — " + t("tickets-ai-unavailable", "No suggestion available.");
                var card = document.createElement("div");
                card.className = "ai-suggestion-result";
                var heading = document.createElement("strong");
                heading.textContent = window.gbT
                    ? window.gbT("tickets-ai-suggestion", "AI Suggestion")
                    : t("tickets-ai-suggestion", "AI Suggestion");
                var detail = document.createElement("span");
                detail.textContent = String(suggestion);
                card.appendChild(heading);
                card.appendChild(document.createElement("br"));
                card.appendChild(detail);
                el.replaceChildren(card);
            }
        })
          .catch(function (fetchError) {
            window.gbLogError ? gbLogError(fetchError, "requestAiSuggestion")
                                : console.error("requestAiSuggestion", fetchError);
          });
    };

    document.addEventListener("keydown", function (e) {
        if (e.key === "Escape") closeTicketsModal();
    });

    // #3515 — a list or queue refresh must keep the focused case anchored.
    document.body.addEventListener("htmx:afterSwap", function (event) {
        var target = event && event.detail && event.detail.target;
        if (!target || !selectedTicketId) return;
        if (target.id !== "tickets-list-body" && target.id !== "sla-queue-body") return;
        markSelected(selectedTicketId);
    });

    if (window.GBTicketsPane && typeof window.GBTicketsPane.mount === "function") {
        window.GBTicketsPane.mount();
    }

    if (window.i18n && window.i18n.translatePage) window.i18n.translatePage();
})();
