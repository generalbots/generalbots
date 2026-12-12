
            (function(){ var __cb = async () => {
                await checkXRMEnabled();
                setupEventListeners();
            }; if (document.readyState === "loading") { document.addEventListener("DOMContentLoaded", __cb); } else { __cb(); } })();

            async function checkXRMEnabled() {
                try {
                    const response = await fetch(
                        `${API_BASE}/api/attendance/attendants`,
                    );
                    const data = await response.json();

                    if (response.ok && Array.isArray(data)) {
                        attendants = data;
                        if (attendants.length > 0) {
                            currentAttendantId = attendants[0].attendant_id;
                            document.getElementById(
                                "attendantName",
                            ).textContent = attendants[0].attendant_name;
                        } else {
                            document.getElementById(
                                "attendantName",
                            ).textContent = "Agent";
                        }
                    } else {
                        document.getElementById(
                            "attendantName",
                        ).textContent = "Agent";
                    }

                    await loadQueue();
                    connectWebSocket();
                } catch (error) {
                    console.error("Failed to load attendants:", error);
                    document.getElementById("attendantName").textContent = "Agent";
                    await loadQueue();
                    connectWebSocket();
                }
            }

            function showXRMDisabled() {
                document.getElementById("xrmDisabled").classList.add("active");
                document.getElementById("xrmDisabled").style.display = "flex";
                document.getElementById("mainLayout").style.display = "none";
            }

            function setupEventListeners() {
                const chatInput = document.getElementById("chatInput");
                chatInput.addEventListener("input", function () {
                    this.style.height = "auto";
                    this.style.height = Math.min(this.scrollHeight, 120) + "px";
                });

                chatInput.addEventListener("keydown", (e) => {
                    if (e.key === "Enter" && !e.shiftKey) {
                        e.preventDefault();
                        sendMessage();
                    }
                });

                document.addEventListener("click", (e) => {
                    if (!e.target.closest("#attendantStatus")) {
                        const dropdown = document.getElementById("statusDropdown");
                        if (dropdown) {
                            dropdown.classList.remove("show");
                        }
                    }
                });
            }

            async function loadQueue() {
                try {
                    const response = await fetch(
                        `${API_BASE}/api/attendance/queue`,
                    );
                    if (response.ok) {
                        conversations = await response.json();
                        renderConversations();
                        updateStats();
                    }
                } catch (error) {
                    console.error("Failed to load queue:", error);
                    showToast("Failed to load queue", "error");
                }
            }

            function renderConversations() {
                const list = document.getElementById("conversationList");
                const emptyState = document.getElementById("emptyQueue");

                if (conversations.length === 0) {
                    emptyState.style.display = "flex";
                    return;
                }

                emptyState.style.display = "none";

                conversations.sort((a, b) => {
                    if (b.priority !== a.priority)
                        return b.priority - a.priority;
                    return b.waiting_time_seconds - a.waiting_time_seconds;
                });

                list.innerHTML =
                    conversations
                        .map(
                            (conv) => `
                <div class="conversation-item ${conv.session_id === currentSessionId ? "active" : ""} ${conv.status === "waiting" ? "unread" : ""}"
                     onclick="selectConversation('${conv.session_id}')"
                     data-session-id="${conv.session_id}">
                    <div class="conversation-header">
                        <span class="customer-name">${escapeHtml(conv.user_name || "Anonymous")}</span>
                        <span class="conversation-time">${formatTime(conv.last_message_time)}</span>
                    </div>
                    <div class="conversation-preview">${escapeHtml(conv.last_message || "No messages")}</div>
                    <div class="conversation-meta">
                        <span class="channel-tag channel-${conv.channel.toLowerCase()}">${conv.channel}</span>
                        ${conv.priority >= 2 ? `<span class="priority-tag priority-${conv.priority >= 3 ? "urgent" : "high"}">🔥 ${conv.priority >= 3 ? "Urgent" : "High"}</span>` : ""}
                        <span class="waiting-time ${conv.waiting_time_seconds > 300 ? "long" : ""}">${formatWaitTime(conv.waiting_time_seconds)}</span>
                    </div>
                </div>
            `,
                        )
                        .join("") +
                    `<div class="empty-queue" id="emptyQueue" style="display: none;">
                    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5">
                        <path d="M20 6L9 17l-5-5"/>
                    </svg>
                    <p>No conversations in queue</p>
                    <small>New conversations will appear here</small>
                </div>`;
            }

            function updateStats() {
                const waiting = conversations.filter(
                    (c) => c.status === "waiting",
                ).length;
                const active = conversations.filter(
                    (c) => c.status === "active",
                ).length;
                const resolved = conversations.filter(
                    (c) => c.status === "resolved",
                ).length;
                const mine = conversations.filter(
                    (c) => c.assigned_to === currentAttendantId,
                ).length;

                document.getElementById("waitingCount").textContent = waiting;
                document.getElementById("activeCount").textContent = active;
                document.getElementById("resolvedCount").textContent = resolved;

                document.getElementById("allBadge").textContent =
                    conversations.length;
                document.getElementById("waitingBadge").textContent = waiting;
                document.getElementById("mineBadge").textContent = mine;
            }

            function filterQueue(filter) {
                document.querySelectorAll(".filter-btn").forEach((btn) => {
                    btn.classList.toggle(
                        "active",
                        btn.dataset.filter === filter,
                    );
                });

                const items = document.querySelectorAll(".conversation-item");
                items.forEach((item) => {
                    const sessionId = item.dataset.sessionId;
                    const conv = conversations.find(
                        (c) => c.session_id === sessionId,
                    );
                    if (!conv) return;

                    let show = true;
                    switch (filter) {
                        case "waiting":
                            show = conv.status === "waiting";
                            break;
                        case "mine":
                            show = conv.assigned_to === currentAttendantId;
                            break;
                        case "high":
                            show = conv.priority >= 2;
                            break;
                    }
                    item.style.display = show ? "block" : "none";
                });
            }

            async function selectConversation(sessionId) {
                currentSessionId = sessionId;
                conversationHistory = [];  
                const conv = conversations.find(
                    (c) => c.session_id === sessionId,
                );
                if (!conv) return;

                document
                    .querySelectorAll(".conversation-item")
                    .forEach((item) => {
                        item.classList.toggle(
                            "active",
                            item.dataset.sessionId === sessionId,
                        );
                        if (item.dataset.sessionId === sessionId) {
                            item.classList.remove("unread");
                        }
                    });

                document.getElementById("noConversation").style.display =
                    "none";
                document.getElementById("activeChat").style.display = "flex";

                document.getElementById("customerAvatar").textContent =
                    (conv.user_name || "A")[0].toUpperCase();
                document.getElementById("customerName").textContent =
                    conv.user_name || "Anonymous";
                document.getElementById("customerChannel").textContent =
                    conv.channel;
                document.getElementById("customerChannel").className =
                    `channel-tag channel-${conv.channel.toLowerCase()}`;

                document.getElementById("customerDetails").style.display =
                    "block";
                document.getElementById("detailEmail").textContent =
                    conv.user_email || "-";

                await loadMessages(sessionId);

                await loadInsights(sessionId);

                try {
                    const sessionResp = await fetch(
                        `${API_BASE}/api/attendant/sessions/${encodeURIComponent(sessionId)}`,
                    );
                    if (sessionResp.ok) {
                        const sessionData = await sessionResp.json();
                        const s = sessionData && sessionData.session ? sessionData.session : null;
                        if (s) {
                            const detailEmail = document.getElementById("detailEmail");
                            const detailPhone = document.getElementById("detailPhone");
                            const detailLocation = document.getElementById("detailLocation");
                            const detailTags = document.getElementById("detailTags");
                            if (detailEmail) {
                                detailEmail.textContent = s.customer_email || conv.user_email || "-";
                            }
                            if (detailPhone) {
                                detailPhone.textContent = s.customer_phone || "-";
                            }
                            if (detailLocation) {
                                const loc =
                                    s.metadata && s.metadata.location ? s.metadata.location : "-";
                                detailLocation.textContent = loc;
                            }
                            if (detailTags) {
                                const tags = Array.isArray(s.tags) ? s.tags : [];
                                detailTags.innerHTML = tags.length
                                    ? tags
                                          .map(
                                              (t) =>
                                                  `<span class="tag">${escapeHtml(t)}</span>`,
                                          )
                                          .join("")
                                    : '<span class="tag tag-empty">no tags</span>';
                            }
                        }
                    }
                } catch (e) {
                    console.warn("Failed to load customer details", e);
                }

                loadHistoricalConversation(sessionId);

                if (!conv.assigned_to && currentAttendantId) {
                    await assignConversation(sessionId, currentAttendantId);
                }
            }

