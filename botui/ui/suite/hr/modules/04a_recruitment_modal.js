/* #4449 — internal vacancy dialogs: keep the sheet in the visual viewport
   while the software keyboard is open, preserve the originating list
   position, and return focus to the control that opened the dialog. */
(function (app) {
'use strict';

function scrollHostFor(node) {
  let current = node && node.parentElement;
  while (current && current !== document.body && current !== document.documentElement) {
    if (typeof window.getComputedStyle === 'function') {
      const overflowY = String(window.getComputedStyle(current).overflowY || '');
      if (/(auto|scroll)/.test(overflowY) && current.scrollHeight > current.clientHeight) {
        return current;
      }
    }
    current = current.parentElement;
  }
  return document.scrollingElement || document.documentElement || null;
}

function createModal(id, html, options) {
  const existing = document.getElementById(id);
  if (existing && existing.parentNode) existing.parentNode.removeChild(existing);
  const origin = options && options.returnFocus
    ? options.returnFocus
    : (document.activeElement && document.activeElement !== document.body ? document.activeElement : null);
  const scroller = scrollHostFor(origin);
  const savedScroll = scroller && typeof scroller.scrollTop === 'number' ? scroller.scrollTop : 0;
  const overlay = document.createElement('div');
  overlay.className = 'modal-overlay open';
  overlay.id = id;
  overlay.setAttribute('data-hr-dialog', '');
  overlay.setAttribute('role', 'dialog');
  overlay.setAttribute('aria-modal', 'true');
  overlay.innerHTML = html;
  document.body.appendChild(overlay);
  let closed = false;
  let viewport = null;
  let syncViewport = null;
  const focusables = function () {
    return Array.prototype.slice.call(overlay.querySelectorAll(
      'button:not([disabled]), input:not([disabled]), select:not([disabled]), ' +
      'textarea:not([disabled]), a[href], [tabindex]:not([tabindex="-1"])'
    ));
  };
  const cleanup = function () {
    document.removeEventListener('keydown', onKey);
    if (viewport && syncViewport) {
      viewport.removeEventListener('resize', syncViewport);
      viewport.removeEventListener('scroll', syncViewport);
    }
  };
  const close = function () {
    if (closed) return;
    closed = true;
    cleanup();
    if (overlay.parentNode) overlay.parentNode.removeChild(overlay);
    if (scroller && typeof scroller.scrollTop === 'number') scroller.scrollTop = savedScroll;
    let target = origin;
    if (!target || !target.isConnected) target = document.getElementById('postJobBtn');
    if (target && typeof target.focus === 'function') {
      try {
        target.focus({ preventScroll: true });
      } catch (error) {
        target.focus();
      }
    }
  };
  const onKey = function (event) {
    if (event.key === 'Escape') {
      event.preventDefault();
      close();
      return;
    }
    if (event.key !== 'Tab') return;
    const items = focusables();
    if (!items.length) return;
    const first = items[0];
    const last = items[items.length - 1];
    if (event.shiftKey && document.activeElement === first) {
      event.preventDefault();
      last.focus();
    } else if (!event.shiftKey && document.activeElement === last) {
      event.preventDefault();
      first.focus();
    }
  };
  document.addEventListener('keydown', onKey);
  overlay.addEventListener('click', function (event) {
    if (event.target === overlay) close();
  });
  Array.prototype.forEach.call(overlay.querySelectorAll('[data-hr-modal-close]'), function (button) {
    button.addEventListener('click', close);
  });
  overlay.addEventListener('focusin', function (event) {
    if (event.target && typeof event.target.scrollIntoView === 'function') {
      event.target.scrollIntoView({ block: 'nearest', inline: 'nearest' });
    }
  });
  viewport = window.visualViewport || null;
  if (viewport) {
    syncViewport = function () {
      overlay.style.top = viewport.offsetTop + 'px';
      overlay.style.height = viewport.height + 'px';
      overlay.style.bottom = 'auto';
    };
    viewport.addEventListener('resize', syncViewport);
    viewport.addEventListener('scroll', syncViewport);
    syncViewport();
  }
  return { overlay: overlay, close: close };
}

Object.assign(app, { createModal: createModal });
})(window.__gbHr = window.__gbHr || {});
