"use strict";

(function () {
    var slot = document.getElementById("attendantMainSlot");
    if (!slot) return;
    slot.outerHTML = `
    <main class="chat-area" id="chatArea">
        <div class="no-conversation" id="noConversation" role="status" aria-live="polite">
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">
                <path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z" />
            </svg>
            <h3 data-i18n="attendant-select-conversation">Select a conversation</h3>
            <p data-i18n="attendant-select-conversation-desc">Choose a conversation from the queue to start responding</p>
            <button type="button" class="action-btn primary attendant-open-queue" id="attendantOpenQueue"
                data-i18n="attendant-open-queue">Open conversation queue</button>
        </div>

        <div id="activeChat" style="display: none; flex-direction: column; height: 100%">
            <div class="chat-header">
                <div class="customer-info">
                    <div class="customer-avatar" id="customerAvatar" aria-hidden="true">?</div>
                    <div class="customer-details">
                        <h3 id="customerName">—</h3>
                        <div class="customer-status-line">
                            <span class="channel-tag" id="customerChannel">web</span>
                            <span id="customerStatusText" aria-live="polite"></span>
                        </div>
                    </div>
                </div>
                <div class="chat-actions">
                    <button type="button" class="action-btn" id="btnTags" data-i18n-title="attendant-tags-edit" data-i18n-aria-label="attendant-tags-edit">
                        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
                            <path d="M20.59 13.41l-7.17 7.17a2 2 0 0 1-2.83 0L2 12V2h10l8.59 8.59a2 2 0 0 1 0 2.82z" />
                            <line x1="7" y1="7" x2="7.01" y2="7" />
                        </svg>
                        <span data-i18n="attendant-customer-tags">Tags</span>
                    </button>
                    <button type="button" class="action-btn" id="btnTransfer" data-i18n-title="attendant-transfer" data-i18n-aria-label="attendant-transfer">
                        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
                            <path d="M17 1l4 4-4 4" />
                            <path d="M3 11V9a4 4 0 0 1 4-4h14" />
                            <path d="M7 23l-4-4 4-4" />
                            <path d="M21 13v2a4 4 0 0 1-4 4H3" />
                        </svg>
                        <span data-i18n="attendant-transfer">Transfer</span>
                    </button>
                    <button type="button" class="action-btn primary" id="btnResolve" data-i18n-title="attendant-resolve" data-i18n-aria-label="attendant-resolve">
                        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
                            <path d="M20 6L9 17l-5-5" />
                        </svg>
                        <span data-i18n="attendant-resolve">Resolve</span>
                    </button>
                </div>
            </div>

            <div class="chat-messages" id="chatMessages" role="log" aria-live="polite" aria-relevant="additions text"></div>

            <div class="chat-input-area">
                <div class="quick-responses" id="quickResponses">
                    <button type="button" class="quick-response-btn" data-reply-key="attendant-quick-greeting"
                        data-reply-fallback="Hello! How can I help you today?" data-i18n="attendant-quick-greeting">Hello! How can I help you today?</button>
                    <button type="button" class="quick-response-btn" data-reply-key="attendant-quick-thanks"
                        data-reply-fallback="Thank you for your patience." data-i18n="attendant-quick-thanks">Thank you for your patience.</button>
                    <button type="button" class="quick-response-btn" data-reply-key="attendant-quick-checking"
                        data-reply-fallback="Let me check that for you." data-i18n="attendant-quick-checking">Let me check that for you.</button>
                    <button type="button" class="quick-response-btn" data-reply-key="attendant-quick-anything"
                        data-reply-fallback="Is there anything else I can help you with?" data-i18n="attendant-quick-anything">Is there anything else I can help you with?</button>
                </div>
                <div class="input-wrapper">
                    <div class="input-actions">
                        <button type="button" class="input-action-btn" id="btnPolish"
                            data-i18n-title="attendant-polish" data-i18n-aria-label="attendant-polish">
                            <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
                                <path d="M12 3l1.5 4.5L18 9l-4.5 1.5L12 15l-1.5-4.5L6 9l4.5-1.5L12 3z" />
                                <path d="M19 13l1 3 3 1-3 1-1 3-1-3-3-1 3-1 1-3z" />
                            </svg>
                        </button>
                        <button type="button" class="input-action-btn" id="btnEmoji"
                            data-i18n-title="attendant-insert-emoji" data-i18n-aria-label="attendant-insert-emoji">
                            <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
                                <circle cx="12" cy="12" r="10" />
                                <path d="M8 14s1.5 2 4 2 4-2 4-2" />
                                <line x1="9" y1="9" x2="9.01" y2="9" />
                                <line x1="15" y1="9" x2="15.01" y2="9" />
                            </svg>
                        </button>
                    </div>
                    <div class="emoji-picker" id="emojiPicker" style="display:none;"></div>
                    <textarea class="chat-input" id="chatInput" rows="1"
                        data-i18n-placeholder="attendant-message-placeholder"></textarea>
                    <button type="button" class="send-btn" id="sendBtn" data-i18n-title="attendant-send" data-i18n-aria-label="attendant-send">
                        <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
                            <line x1="22" y1="2" x2="11" y2="13" />
                            <polygon points="22 2 15 22 11 13 2 9 22 2" />
                        </svg>
                    </button>
                </div>
            </div>
        </div>
    </main>`;

    var bind = function (id, handler) {
        var node = document.getElementById(id);
        if (node) node.addEventListener("click", handler);
    };
    bind("btnTransfer", function () { showTransferModal(); });
    bind("btnTags", function () { openTagModal(); });
    bind("btnResolve", function () { showWrapUpModal(); });
    bind("btnPolish", function () { polishMessage(); });
    bind("btnEmoji", function () { insertEmoji(); });
    bind("sendBtn", function () { sendMessage(); });
    document.querySelectorAll("#quickResponses .quick-response-btn").forEach(function (button) {
        button.addEventListener("click", function () {
            var key = button.getAttribute("data-reply-key");
            var fallback = button.getAttribute("data-reply-fallback") || button.textContent;
            useQuickResponse(at(key, fallback));
        });
    });
})();
