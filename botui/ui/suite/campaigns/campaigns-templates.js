"use strict";

/* #4732 — the Create Campaign form is injected into #campaignsTplSlot1.
   This file is loaded from <head>, so the slot does not exist yet while the
   document is still parsing; waiting for DOMContentLoaded (or a bounded
   observer when HTMX injects the fragment after load) prevents the empty
   overlay that the live Campaigns UAT observed. */
(function (window, document) {
    var TEMPLATE = [
        '<div class="xrm-modal-content studio-modal-content">',
        '  <div class="xrm-modal-header">',
        '    <h2 id="campaign-modal-title" data-i18n="campaign-create">Create Campaign</h2>',
        '    <button type="button" class="xrm-modal-close" onclick="hideCampaignModal()"',
        '            data-i18n-aria-label="action-close" aria-label="Close">',
        '      <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">',
        '        <line x1="18" y1="6" x2="6" y2="18"/><line x1="6" y1="6" x2="18" y2="18"/>',
        '      </svg>',
        '    </button>',
        '  </div>',
        '  <form id="campaign-form">',
        '    <div class="xrm-form-group">',
        '      <label for="campaign-name" data-i18n="campaign-name">Campaign Name</label>',
        '      <input type="text" id="campaign-name" name="name" required',
        '             placeholder="e.g., Welcome Series" data-i18n-placeholder="campaigns-mvp-name-placeholder">',
        '    </div>',
        '    <div class="xrm-form-row">',
        '      <div class="xrm-form-group">',
        '        <label for="campaign-channel" data-i18n="campaign-channel">Channel</label>',
        '        <select id="campaign-channel" name="channel" required>',
        '          <option value="email" data-i18n="campaigns-mvp-channel-email">📧 Email</option>',
        '          <option value="whatsapp" data-i18n="campaigns-mvp-channel-whatsapp">💬 WhatsApp</option>',
        '          <option value="instagram" data-i18n="campaigns-mvp-channel-instagram">📸 Instagram</option>',
        '          <option value="facebook" data-i18n="campaigns-mvp-channel-facebook">📘 Facebook</option>',
        '          <option value="multi" data-i18n="campaigns-mvp-channel-multi">🔄 Multi-Channel</option>',
        '        </select>',
        '      </div>',
        '      <div class="xrm-form-group">',
        '        <label for="campaign-budget" data-i18n="campaign-budget">Budget (optional)</label>',
        '        <input type="number" id="campaign-budget" name="budget" step="0.01" placeholder="0.00">',
        '      </div>',
        '      <div class="xrm-form-group">',
        '        <label for="campaign-schedule" data-i18n="campaign-schedule">Schedule (optional)</label>',
        '        <input type="datetime-local" id="campaign-schedule" name="scheduled_at">',
        '      </div>',
        '    </div>',
        '    <div class="xrm-form-group" id="campaign-subject-row">',
        '      <label for="campaign-subject" data-i18n="campaigns-mvp-subject">Subject</label>',
        '      <input type="text" id="campaign-subject"',
        '             placeholder="e.g., Special offer inside — {{name}}" data-i18n-placeholder="campaigns-mvp-subject-placeholder">',
        '    </div>',
        '    <div class="studio-editor-area">',
        '      <div class="studio-editor-toolbar">',
        '        <button type="button" class="studio-tool-btn" data-editor-cmd="bold"',
        '                title="Bold" aria-label="Bold" data-i18n-title="campaigns-mvp-toolbar-bold" data-i18n-aria-label="campaigns-mvp-toolbar-bold"><b>B</b></button>',
        '        <button type="button" class="studio-tool-btn" data-editor-cmd="italic"',
        '                title="Italic" aria-label="Italic" data-i18n-title="campaigns-mvp-toolbar-italic" data-i18n-aria-label="campaigns-mvp-toolbar-italic"><i>I</i></button>',
        '        <button type="button" class="studio-tool-btn" data-editor-cmd="underline"',
        '                title="Underline" aria-label="Underline" data-i18n-title="campaigns-mvp-toolbar-underline" data-i18n-aria-label="campaigns-mvp-toolbar-underline"><u>U</u></button>',
        '        <span class="studio-tool-sep"></span>',
        '        <button type="button" class="studio-tool-btn" data-editor-cmd="formatBlock" data-editor-value="h2"',
        '                title="Heading" aria-label="Heading" data-i18n-title="campaigns-mvp-toolbar-heading" data-i18n-aria-label="campaigns-mvp-toolbar-heading">H2</button>',
        '        <button type="button" class="studio-tool-btn" data-editor-cmd="formatBlock" data-editor-value="h3"',
        '                title="Subheading" aria-label="Subheading" data-i18n-title="campaigns-mvp-toolbar-subheading" data-i18n-aria-label="campaigns-mvp-toolbar-subheading">H3</button>',
        '        <span class="studio-tool-sep"></span>',
        '        <button type="button" class="studio-tool-btn" data-editor-cmd="insertUnorderedList"',
        '                title="Bullets" aria-label="Bullets" data-i18n-title="campaigns-mvp-toolbar-bullets" data-i18n-aria-label="campaigns-mvp-toolbar-bullets"><span data-i18n="campaigns-mvp-toolbar-bullets">• List</span></button>',
        '        <button type="button" class="studio-tool-btn" data-editor-cmd="insertOrderedList"',
        '                title="Numbered list" aria-label="Numbered list" data-i18n-title="campaigns-mvp-toolbar-numbers" data-i18n-aria-label="campaigns-mvp-toolbar-numbers"><span data-i18n="campaigns-mvp-toolbar-numbers">1. List</span></button>',
        '        <button type="button" class="studio-tool-btn" data-editor-cmd="createLink" data-editor-value="https://"',
        '                title="Link" aria-label="Link" data-i18n-title="campaigns-mvp-toolbar-link" data-i18n-aria-label="campaigns-mvp-toolbar-link">🔗</button>',
        '        <button type="button" class="studio-tool-btn" data-editor-cmd="removeFormat"',
        '                title="Clear formatting" aria-label="Clear formatting" data-i18n-title="campaigns-mvp-toolbar-clear" data-i18n-aria-label="campaigns-mvp-toolbar-clear">⌫</button>',
        '        <span class="studio-tool-sep"></span>',
        '        <button type="button" class="studio-tool-btn studio-ai-tool-btn" id="studio-ai-btn"',
        '                title="Generate with AI" aria-label="Generate with AI" data-i18n-title="campaigns-mvp-toolbar-ai-write" data-i18n-aria-label="campaigns-mvp-toolbar-ai-write">',
        '          <span data-i18n="campaigns-mvp-toolbar-ai-write">✨ AI Write</span>',
        '        </button>',
        '        <button type="button" class="studio-tool-btn studio-img-tool-btn" id="studio-img-btn"',
        '                title="Generate image" aria-label="Generate image" data-i18n-title="campaigns-mvp-toolbar-ai-image" data-i18n-aria-label="campaigns-mvp-toolbar-ai-image">',
        '          <span data-i18n="campaigns-mvp-toolbar-ai-image">🖼 AI Image</span>',
        '        </button>',
        '        <span class="studio-tool-sep"></span>',
        '        <span class="studio-var-label" data-i18n="campaigns-mvp-toolbar-variables">Variables:</span>',
        '        <button type="button" class="studio-var-btn" data-var="{{name}}">{{name}}</button>',
        '        <button type="button" class="studio-var-btn" data-var="{{company}}">{{company}}</button>',
        '        <button type="button" class="studio-var-btn" data-var="{{email}}">{{email}}</button>',
        '      </div>',
        '      <div class="studio-editor" id="studio-editor" contenteditable="true"',
        '           data-placeholder="Write your message here…" data-i18n-placeholder="campaigns-mvp-editor-placeholder"></div>',
        '    </div>',
        '    <div class="studio-preview-area">',
        '      <div class="studio-preview-header">',
        '        <span class="studio-preview-title" data-i18n="campaigns-mvp-preview-title">📺 Channel preview</span>',
        '        <button type="button" class="btn-secondary studio-device-btn" id="studio-device-toggle"',
        '                data-i18n="campaigns-mvp-device-desktop">🖥 Desktop</button>',
        '        <button type="button" class="btn-secondary studio-device-btn" id="studio-social-btn" style="display:none;"',
        '                data-i18n="campaigns-mvp-to-ig">🚀 Publish to IG</button>',
        '      </div>',
        '      <div class="studio-preview-frame" id="studio-preview-frame">',
        '        <div style="padding:24px;color:var(--text-secondary,var(--id-muted));text-align:center;"',
        '             data-i18n="campaigns-mvp-preview-final-placeholder">Your preview appears here</div>',
        '      </div>',
        '    </div>',
        '    <div class="studio-media-strip" id="studio-media-strip">',
        '      <span class="studio-media-empty" data-i18n="campaigns-mvp-media-empty">No images yet — click 🖼 AI Image.</span>',
        '    </div>',
        '    <div class="xrm-form-actions">',
        '      <button type="button" class="btn-secondary" onclick="hideCampaignModal()" data-i18n="action-cancel">Cancel</button>',
        '      <button type="submit" class="btn-primary" data-i18n="campaign-save">Save Campaign</button>',
        '    </div>',
        '  </form>',
        '</div>'
    ].join("\n");

    function translate(root) {
        if (window.__gbI18nShared && typeof window.__gbI18nShared.translatePage === "function") {
            window.__gbI18nShared.translatePage(root);
        }
        var editor = document.getElementById("studio-editor");
        if (!editor) return;
        var label = "Write your message here…";
        if (typeof window.gbT === "function") {
            label = window.gbT("campaigns-mvp-editor-placeholder", label);
        }
        editor.setAttribute("data-placeholder", label);
    }

    function mount() {
        if (document.getElementById("campaign-form")) return true;
        var slot = document.getElementById("campaignsTplSlot1");
        if (!slot) return false;
        slot.outerHTML = TEMPLATE;
        translate(document.getElementById("campaign-modal"));
        return true;
    }

    if (!mount()) {
        if (document.readyState === "loading") {
            document.addEventListener("DOMContentLoaded", mount);
        } else if (typeof window.MutationObserver === "function") {
            var attempts = 0;
            var observer = new window.MutationObserver(function () {
                if (mount()) {
                    observer.disconnect();
                    return;
                }
                attempts += 1;
                if (attempts > 100) observer.disconnect();
            });
            observer.observe(document.documentElement || document, { childList: true, subtree: true });
        }
    }
})(window, document);
