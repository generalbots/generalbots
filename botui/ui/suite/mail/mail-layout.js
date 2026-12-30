"use strict";

/*
 * Mail layout (#3466).
 *
 * The rail keeps the mailbox switcher, New message, system folders, local
 * folders and categories together and can collapse to give the list its
 * width back. The list column owns the search chips and the batch commands;
 * the reading column is the conversation pane. Every label is a `data-i18n`
 * key with its English fallback, so the shell renders before the catalogues
 * finish loading and is translated when they do.
 */
(function () {
  function inject(slotId, html) {
    var slot = document.getElementById(slotId);
    if (slot) {
      slot.innerHTML = html;
      return true;
    }
    if (window.console) console.warn("mail-layout: missing slot " + slotId);
    return false;
  }

  var rail = [
    '<div class="mail-layout" data-mail-layout>',
    '  <aside class="mail-sidebar" id="mail-sidebar" aria-label="Mailboxes" data-tour="mail.mailbox" data-i18n-aria-label="mail-folders-aria">',
    '    <div class="mail-sidebar-header">',
    '      <div class="mail-rail-top">',
    '        <button type="button" id="mail-rail-toggle" class="icon-btn mail-rail-toggle" aria-expanded="true" aria-controls="mail-rail-body" data-i18n-title="mail-rail-toggle" data-i18n-aria-label="mail-rail-toggle" title="Show or hide the mailboxes">',
    '          <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><line x1="3" y1="6" x2="21" y2="6"/><line x1="3" y1="12" x2="21" y2="12"/><line x1="3" y1="18" x2="21" y2="18"/></svg>',
    '        </button>',
    '        <label class="mail-account-switch">',
    '          <span class="visually-hidden" data-i18n="mail-account-label">Mailbox</span>',
    '          <select id="mail-account-select" data-i18n-aria-label="mail-account-label" aria-label="Mailbox"></select>',
    '        </label>',
    '      </div>',
    '      <button class="btn-primary compose-btn" id="compose-btn" data-tour="mail.compose" type="button" onclick="openCompose()">',
    '        <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="M12 5v14M5 12h14"/></svg>',
    '        <span data-i18n="mail-new-message">New message</span>',
    '      </button>',
    '      <button class="btn-secondary mail-add-account" type="button" onclick="openAddAccount()" data-i18n="mail-add-account">Add account</button>',
    '    </div>',
    '    <div class="mail-rail-body" id="mail-rail-body">',
    '      <div class="mail-section-head">',
    '        <span data-i18n="mail-folders-title">Your folders</span>',
    '        <button type="button" class="icon-btn" data-mail-folder-create="1" data-i18n-title="mail-folder-new" data-i18n-aria-label="mail-folder-new" title="New folder">',
    '          <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z"/><line x1="12" y1="11" x2="12" y2="17"/><line x1="9" y1="14" x2="15" y2="14"/></svg>',
    '        </button>',
    '      </div>',
    '      <nav class="mail-folders" id="mail-folders" hx-get="/api/ui/email/folders?folder=inbox" hx-trigger="load" hx-swap="innerHTML" aria-label="Mailboxes" data-i18n-aria-label="mail-folders-aria">',
    '        <div class="nav-item nav-hint" role="status" aria-live="polite"><span data-i18n="gb-state-loading">Loading…</span></div>',
    '      </nav>',
    '      <div class="mail-section" data-mail-section="categories">',
    '        <div class="mail-section-head">',
    '          <span data-i18n="mail-categories">Categories</span>',
    '          <button type="button" class="icon-btn" onclick="mailCreateCategory()" data-i18n-title="mail-category-create" data-i18n-aria-label="mail-category-create" title="New category">',
    '            <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="M20.59 13.41l-7.17 7.17a2 2 0 0 1-2.83 0L2 12V2h10l8.59 8.59a2 2 0 0 1 0 2.82z"/><line x1="7" y1="7" x2="7.01" y2="7"/></svg>',
    '          </button>',
    '        </div>',
    '        <div id="labels-list" class="mail-label-list" hx-get="/api/ui/email/labels" hx-trigger="load" hx-swap="innerHTML" role="group" aria-label="Categories" data-i18n-aria-label="mail-categories"></div>',
    '      </div>',
    '      <div class="mail-section" data-mail-section="accounts">',
    '        <p class="mail-section-head" data-i18n="mail-accounts">Accounts</p>',
    '        <div id="accounts-list" class="mail-account-items" hx-get="/api/ui/email/accounts" hx-trigger="load" hx-swap="innerHTML"></div>',
    '      </div>',
    '    </div>',
    '    <div class="mail-sidebar-footer">',
    '      <button class="nav-item" type="button" onclick="openTemplates()"><span data-i18n="mail-dialog-templates-title">Email Templates</span></button>',
    '      <button class="nav-item" type="button" onclick="openSignatures()"><span data-i18n="minutes-tab-signatures">Signatures</span></button>',
    '      <button class="nav-item" type="button" onclick="openRules()"><span data-i18n="mail-dialog-rules-title">Email Rules</span></button>',
    '      <button class="nav-item" type="button" onclick="openAutoResponder()"><span data-i18n="mail-dialog-automatic-replies-title">Automatic Replies</span></button>',
    '    </div>',
    '    <div id="mail-rail-resizer" class="mail-rail-resizer" role="separator" aria-orientation="vertical" aria-controls="mail-sidebar" aria-valuemin="180" aria-valuemax="420" aria-valuenow="224" tabindex="0" data-i18n-aria-label="mail-rail-resize-label" data-i18n-title="mail-rail-resize-hint" title="Drag or use arrow keys to resize the mailbox rail" aria-label="Resize mailbox rail"></div>',
    '  </aside>',
    /* #3814 — at phone widths the <aside> is translated off-canvas, so the
     * mailbox toggle lives in the visible toolbar instead of inside it. */
    '  <section class="mail-main">',
    '    <div class="mail-toolbar" role="toolbar" aria-label="Mail" data-i18n-aria-label="mail-folders-aria">',
    '      <div class="mail-current">',
    '        <h2 id="folder-title" data-i18n="mail-inbox" aria-live="polite" aria-atomic="true">Inbox</h2>',
    '        <span class="mail-folder-count" id="folder-count" role="status" aria-live="polite"></span>',
    '      </div>',
    '      <div class="search-box">',
    '        <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><circle cx="11" cy="11" r="8"/><line x1="21" y1="21" x2="16.65" y2="16.65"/></svg>',
    '        <input type="search" id="email-search" class="mail-search" data-i18n-placeholder="mail-placeholder-search-emails" placeholder="Search emails..." autocomplete="off" aria-label="Search emails" data-i18n-aria-label="mail-placeholder-search-emails" />',
    '        <button type="button" class="btn-icon search-filter-toggle" onclick="toggleSearchFilters()" data-i18n-title="search-filters" data-i18n-aria-label="search-filters" title="Filters" aria-label="Filters" aria-expanded="false" aria-controls="search-filters">&#9776;</button>',
    '      </div>',
    '      <div class="mail-toolbar-actions">',
    '        <button type="button" id="mail-density-toggle" class="icon-btn" data-i18n-title="mail-density-compact" data-i18n-aria-label="mail-density-toggle" title="Compact" aria-label="Compact view" aria-pressed="false">&#9776;</button>',
    '        <button type="button" id="mail-reader-toggle" class="icon-btn" data-i18n-title="mail-reading-pane-hide" data-i18n-aria-label="mail-reading-pane-hide" title="Hide reading pane" aria-label="Hide reading pane" aria-expanded="true" aria-controls="mail-content">&#9681;</button>',
    '        <button type="button" class="icon-btn" onclick="refreshMailList()" data-i18n-title="mail-refresh" data-i18n-aria-label="mail-refresh" title="Refresh" aria-label="Refresh">&#8635;</button>',
    '        <button type="button" id="mail-shortcuts-button" class="icon-btn" onclick="GBMailKeys.openGuide()" data-i18n-title="mail-shortcuts-title" data-i18n-aria-label="mail-shortcuts-title" title="Keyboard shortcuts" aria-label="Keyboard shortcuts">?</button>',
    '      </div>',
    '      <div class="mail-mobile-actions">',
    '        <button type="button" id="mail-drawer-toggle" class="icon-btn mail-drawer-toggle" aria-controls="mail-sidebar" aria-expanded="false" data-i18n-title="mail-rail-toggle" data-i18n-aria-label="mail-rail-toggle" title="Show or hide the mailboxes">',
    '          <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><line x1="3" y1="6" x2="21" y2="6"/><line x1="3" y1="12" x2="21" y2="12"/><line x1="3" y1="18" x2="21" y2="18"/></svg>',
    '        </button>',
    '      </div>',
    '    </div>',
    '    <div id="search-filters" class="search-filters" hidden>',
    '      <label class="filter-row"><input type="checkbox" id="filter-unread" /> <span data-i18n="mail-filter-unread">Unread</span></label>',
    '      <label class="filter-row"><input type="checkbox" id="filter-has-attachment" /> <span data-i18n="mail-filter-attachment">Has attachment</span></label>',
    '      <label class="filter-row" for="filter-from"><span data-i18n="mail-filter-from">From</span> <input type="text" id="filter-from" placeholder="sender@example.com" /></label>',
    '      <label class="filter-row" for="filter-date"><span data-i18n="mail-filter-date">Since</span> <input type="date" id="filter-date" /></label>',
    '      <div class="filter-row filter-actions">',
    '        <button type="button" class="btn-primary" onclick="applySearchFilters()" data-i18n="mail-apply">Apply</button>',
    '        <button type="button" class="btn-secondary" onclick="mailClearSearch()" data-i18n="mail-category-clear">Clear filter</button>',
    '      </div>',
    '    </div>',
    '    <div id="mail-search-chips" class="mail-search-chips" role="status" aria-live="polite" aria-atomic="true" hidden></div>',
    /* #3746 — the category filter owns its own row; sharing #mail-search-chips
     * let one renderer erase the sender/folder/attachment chips. */
    '    <div id="mail-category-chips" class="mail-search-chips mail-category-chips" role="status" aria-live="polite" aria-atomic="true" hidden></div>',
    '    <div id="bulk-actions" class="bulk-actions" role="status" aria-live="polite" aria-atomic="true" hidden>',
    '      <span class="selected-count">0 selected</span>',
    '      <button type="button" class="btn-secondary" onclick="archiveSelected()" data-i18n="mail-archive-selection" disabled>Archive</button>',
    '      <button type="button" class="btn-secondary" onclick="mailMoveSelection()" data-i18n="mail-move-to" disabled>Move to…</button>',
    '      <button type="button" class="btn-secondary" onclick="mailCategorizeSelection()" data-i18n="mail-categorize" disabled>Categorize…</button>',
    '      <button type="button" class="btn-secondary" onclick="markAsRead()" data-i18n="notification-action-mark-read" disabled>Mark as read</button>',
    '      <button type="button" class="btn-danger" onclick="deleteSelected()" data-i18n="action-delete" disabled>Delete</button>',
    '      <button type="button" class="btn-link" id="mail-bulk-clear" onclick="mailClearSelection()" data-i18n="mail-clear-selection" disabled>Clear</button>',
    '    </div>',
    '    <div class="mail-panes gb-panes" data-gb-panes data-gb-panes-min-viewport="721" data-gb-panes-primary="#mail-list" data-gb-panes-detail="#mail-content" data-gb-panes-rows=".mail-item">',
    '      <div id="mail-list" class="mail-list gb-pane gb-pane-primary" data-tour="mail.list" aria-live="polite" aria-atomic="false" tabindex="0">',
    '        <div class="loading-state" role="status" aria-live="polite"><div class="spinner" aria-hidden="true"></div><span data-i18n="mail-state-loading">Loading emails…</span></div>',
    '      </div>',
    '      <div id="mail-content" class="mail-content gb-pane gb-pane-detail" data-tour="mail.reader" aria-live="polite" aria-atomic="true"></div>',
    '    </div>',
    '    <div id="mail-status" class="mail-status" role="status" aria-live="polite" aria-atomic="true"></div>',
    '    <button type="button" class="mail-compose-fab" onclick="openCompose()" data-i18n-aria-label="mail-new-message" aria-label="New message"><svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="M12 5v14M5 12h14"/></svg></button>',
    '  </section>',
    '</div>',
  ].join("\n");

  inject("mailTplSlot1", rail);

  var guide = [
    '<dialog id="mail-shortcuts-modal" class="modal" aria-labelledby="mail-shortcuts-title">',
    '  <div class="modal-content mail-shortcut-panel">',
    '  <div class="modal-header"><h2 id="mail-shortcuts-title" data-i18n="mail-shortcuts-title">Keyboard shortcuts</h2>',
    '    <button class="icon-btn" type="button" data-mail-shortcuts-close onclick="document.getElementById(\'mail-shortcuts-modal\').close()" data-i18n-aria-label="action-close" aria-label="Close">&times;</button></div>',
    '  <dl class="mail-shortcut-list">',
    '    <dt>j / &darr;</dt><dd data-i18n="mail-shortcut-next">Next conversation</dd>',
    '    <dt>k / &uarr;</dt><dd data-i18n="mail-shortcut-previous">Previous conversation</dd>',
    '    <dt>Enter</dt><dd data-i18n="mail-shortcut-open-conv">Open conversation</dd>',
    '    <dt>e</dt><dd data-i18n="mail-shortcut-archive">Archive conversation</dd>',
    '    <dt>u</dt><dd data-i18n="mail-shortcut-undo">Undo archive</dd>',
    '    <dt>r</dt><dd data-i18n="mail-shortcut-reply">Reply</dd>',
    '    <dt>a</dt><dd data-i18n="mail-shortcut-reply-all">Reply all</dd>',
    '    <dt>f</dt><dd data-i18n="mail-shortcut-forward">Forward</dd>',
    '    <dt>c</dt><dd data-i18n="mail-shortcut-compose">New message</dd>',
    '    <dt>/</dt><dd data-i18n="mail-shortcut-search">Search</dd>',
    '    <dt>?</dt><dd data-i18n="mail-shortcut-help">Show this guide</dd>',
    '  </dl>',
    '  <p class="mail-shortcut-hint" data-i18n="mail-shortcut-disabled-hint">Shortcuts pause while you type in a field.</p>',
    '  </div>',
    '</dialog>',
  ].join("\n");

  inject("mailTplSlot4", guide);

  /* #3606 — the layout is built on open; start the tour once the rail and the
   * list exist. The definition is preloaded by the desktop shell. */
  if (window.GBTour && typeof window.GBTour.autoStartIfOpen === "function") {
    window.GBTour.autoStartIfOpen("mail");
  }
})();
