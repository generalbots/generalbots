/* #3974 — queue-only navigation for the KYC review workspace. */
(function (window) {
    'use strict';
    var state = { filter: 'all', notice: '' };

    function isPending(row) {
        var status = String(row && row.status || '').toLowerCase();
        if (status === 'approved' || status === 'rejected' || status === 'expired' || status === 'reassigned') {
            return false;
        }
        return true;
    }

    function visibleRows(rows, M) {
        var list = Array.isArray(rows) ? rows : [];
        if (state.filter !== 'pending') return list;
        return list.filter(isPending);
    }

    function pendingOrder(rows, M) {
        var list = (Array.isArray(rows) ? rows : []).filter(isPending);
        var groups = {};
        list.forEach(function (row) {
            var key = M.groupCase(row);
            (groups[key] = groups[key] || []).push(row);
        });
        var ordered = [];
        Object.keys(groups).sort().forEach(function (key) {
            groups[key].sort(function (a, b) {
                return new Date(a.created_at || 0) - new Date(b.created_at || 0);
            }).forEach(function (row) { ordered.push(row); });
        });
        return ordered;
    }

    function nextPendingId(rows, selectedId, M) {
        var ordered = pendingOrder(rows, M);
        if (!ordered.length) return null;
        var index = ordered.map(function (row) { return String(row.id); })
            .indexOf(String(selectedId == null ? '' : selectedId));
        if (index === -1) return ordered[0].id;
        if (index + 1 >= ordered.length) return null;
        return ordered[index + 1].id;
    }

    function toggleFilter() {
        state.filter = state.filter === 'pending' ? 'all' : 'pending';
        state.notice = '';
        return state.filter;
    }

    function getFilter() { return state.filter; }
    function clearNotice() { state.notice = ''; }

    function onRefresh(rows, selectedId, M) {
        if (!selectedId) return { left: false };
        var list = Array.isArray(rows) ? rows : [];
        var row = list.filter(function (item) {
            return String(item.id) === String(selectedId);
        })[0] || null;
        if (row && isPending(row)) { state.notice = ''; return { left: false }; }
        state.notice = 'kyc-review-left-queue';
        return { left: true };
    }

    function noticeText(t) {
        if (!state.notice) return '';
        return t(state.notice, 'The selected case is no longer in the pending queue.');
    }

    function renderBar(host, payload) {
        if (!host) return;
        var t = payload.t;
        var esc = payload.esc;
        var rows = Array.isArray(payload.rows) ? payload.rows : [];
        var pending = pendingOrder(rows, payload.M);
        var selectedId = payload.selectedId == null ? '' : String(payload.selectedId);
        var selectedIndex = pending.map(function (row) { return String(row.id); }).indexOf(selectedId);
        var selectedIsPending = selectedIndex !== -1;
        var reliable = payload.reliableCount !== false;
        var hasPending = pending.length > 0;
        var hasNext = hasPending && (!selectedIsPending || selectedIndex + 1 < pending.length);
        var position = reliable && selectedIsPending
            ? t('kyc-review-position', '{current} of {total} pending', {
                current: selectedIndex + 1, total: pending.length
            }) : '';
        var notice = noticeText(t);
        var pendingPressed = state.filter === 'pending' ? 'true' : 'false';
        host.innerHTML =
            '<button type="button" class="kyc-btn kyc-review-toggle" data-kyc-nav="pending-only" aria-pressed="' +
            pendingPressed + '">' + esc(t('kyc-review-pending-only', 'Pending only')) + '</button>' +
            '<button type="button" class="kyc-btn" data-kyc-nav="return-case"' +
            (payload.selectedId ? '' : ' disabled') + '>' +
            esc(t('kyc-review-return-case', 'Return to case')) + '</button>' +
            '<button type="button" class="kyc-btn" data-kyc-nav="next-pending"' +
            (hasNext ? '' : ' disabled') + '>' +
            esc(t('kyc-review-next-pending', 'Next pending')) + '</button>' +
            '<span class="kyc-review-position" data-kyc-nav-position role="status" aria-live="polite">' +
            esc(position) + '</span>' +
            '<span class="kyc-review-notice" data-kyc-nav-notice role="status" aria-live="polite"' +
            (notice ? '' : ' hidden') + '>' + esc(notice) + '</span>' +
            (hasPending || state.filter === 'pending' ? '' :
                '<span class="kyc-review-position">' + esc(t('kyc-review-none-pending',
                    'No pending cases in this queue.')) + '</span>');
    }


    function handleAction(action, api) {
        if (action === 'pending-only') { toggleFilter(); api.render(api.allRows()); return; }
        if (action === 'return-case') {
            var id = api.selectedId();
            if (id) { api.hideDetail(); focusRow(id, api.document); }
            return;
        }
        if (action === 'next-pending') {
            var next = nextPendingId(api.allRows(), api.selectedId(), api.M);
            if (next) api.select(next);
        }
    }

    function focusSelection(selectedId, document) {
        var detail = document.getElementById('kyc-review-detail');
        if (detail && !detail.hidden && window.getComputedStyle(detail).position === 'static') {
            var heading = detail.querySelector('.kyc-review-head h2');
            if (heading) {
                heading.focus({ preventScroll: true });
                detail.scrollIntoView({ block: 'start', inline: 'nearest' });
                return;
            }
        }
        focusRow(selectedId, document);
    }

    function focusRow(selectedId, document) {
        if (!selectedId || !document) return null;
        var selector = '[data-kyc-select="' + String(selectedId).replace(/"/g, '') + '"]';
        var card = document.querySelector(selector);
        if (!card) return null;
        if (typeof card.scrollIntoView === 'function') card.scrollIntoView({ block: 'nearest' });
        if (typeof card.focus === 'function') card.focus({ preventScroll: true });
        return card;
    }

    window.GBKycReviewNav = {
        isPending: isPending,
        visibleRows: visibleRows,
        pendingOrder: pendingOrder,
        nextPendingId: nextPendingId,
        toggleFilter: toggleFilter,
        getFilter: getFilter,
        clearNotice: clearNotice,
        onRefresh: onRefresh,
        renderBar: renderBar,
        focusSelection: focusSelection,
        focusRow: focusRow,
        handleAction: handleAction
    };
})(window);
