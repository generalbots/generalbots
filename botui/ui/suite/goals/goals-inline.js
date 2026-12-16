let currentGoalsView = 'dashboard';

function switchGoalsView(view) {
    currentGoalsView = view;

    document.querySelectorAll('.goals-app .view-btn').forEach(btn => {
        btn.classList.toggle('active', btn.dataset.view === view);
    });

    document.querySelectorAll('.goals-app .view-container').forEach(container => {
        container.classList.toggle('active', container.id === `${view}-view`);
    });
}

function toggleGoalsPanel() {
    const panel = document.getElementById('details-panel');
    panel.classList.toggle('collapsed');
}

function selectObjective(objectiveId) {
    htmx.ajax('GET', `/api/goals/objectives/${objectiveId}`, {
        target: '#objective-details',
        swap: 'innerHTML'
    });

    const panel = document.getElementById('details-panel');
    panel.classList.remove('collapsed');
}

function updateProgressRing(percentage) {
    const ring = document.querySelector('.progress-bar');
    if (ring) {
        ring.setAttribute('stroke-dasharray', `${percentage}, 100`);
    }
}

function checkIn(krId) {
    htmx.ajax('GET', `/api/goals/key-results/${krId}/check-in`, {
        target: '#goals-modal',
        swap: 'innerHTML'
    });
}

document.addEventListener('DOMContentLoaded', function() {
    document.body.addEventListener('htmx:afterSwap', function(event) {
        if (event.detail.target.id === 'objectives-list' ||
            event.detail.target.classList.contains('objectives-grid')) {
            const hasObjectives = event.detail.target.children.length > 0;
            document.querySelector('.goals-app').classList.toggle('has-objectives', hasObjectives);
        }
    });
});

/* #3215 — the check-in modal GET renders a plain form; its submit posts the
   JSON contract the endpoint expects and closes the modal on success. */
window.submitCheckIn = function (event, keyResultId) {
    if (event && event.preventDefault) event.preventDefault();
    var form = event && event.target ? event.target : document.querySelector('.check-in-form');
    if (!form || !keyResultId) return;
    if (form.__checkInInFlight) return;
    var modalHost = document.getElementById('goals-modal');
    var modalHtml = modalHost && typeof modalHost.innerHTML === 'string' ? modalHost.innerHTML : null;
    if (modalHost) {
        modalHost.__checkInForm = form;
        modalHost.__checkInHtml = modalHtml;
    }
    form.__checkInInFlight = true;
    if (typeof form.setAttribute === 'function') form.setAttribute('aria-busy', 'true');
    var controls = typeof form.querySelectorAll === 'function'
        ? form.querySelectorAll('button[type="submit"], button:not([type])') : [];
    Array.prototype.forEach.call(controls, function (button) { button.disabled = true; });
    var headers = { 'Content-Type': 'application/json' };
    if (window.GBSecurity && typeof window.GBSecurity.buildAuthHeaders === 'function') {
        headers = window.GBSecurity.buildAuthHeaders(headers);
    }
    var payload = {
        new_value: Number(form.elements.new_value && form.elements.new_value.value),
        note: (form.elements.note && form.elements.note.value) || '',
        confidence: (form.elements.confidence && form.elements.confidence.value) || 'medium',
        blockers: (form.elements.blockers && form.elements.blockers.value) || ''
    };
    function newCheckInKey() {
        try {
            if (window.crypto && typeof window.crypto.randomUUID === 'function') return window.crypto.randomUUID();
        } catch (error) { /* fallback below */ }
        return 'checkin-' + Date.now().toString(36) + '-' + Math.random().toString(36).slice(2, 12);
    }
    var payloadKey = JSON.stringify(payload);
    if (!form.__checkInKey || form.__checkInPayload !== payloadKey) {
        form.__checkInKey = newCheckInKey();
        form.__checkInPayload = payloadKey;
    }
    payload.idempotency_key = form.__checkInKey;
    function tr(key, fallback) {
        return typeof window.gbT === 'function' ? window.gbT(key, fallback) : fallback;
    }
    function setStatus(text) {
        if (typeof form.querySelector !== 'function') return;
        var status = form.querySelector('.check-in-status');
        if (!status && typeof document.createElement === 'function') {
            status = document.createElement('p');
            status.className = 'check-in-status';
            form.appendChild(status);
        }
        if (status) status.textContent = text;
    }
    function originatingFormIsCurrent() {
        var host = document.getElementById('goals-modal');
        if (!host) return false;
        if (typeof host.contains === 'function') return host.contains(form);
        return host.__checkInForm === form && host.innerHTML === host.__checkInHtml;
    }
    function restoreControls() {
        form.__checkInInFlight = false;
        if (typeof form.removeAttribute === 'function') form.removeAttribute('aria-busy');
        Array.prototype.forEach.call(controls, function (button) { button.disabled = false; });
    }
    fetch('/api/goals/key-results/' + encodeURIComponent(keyResultId) + '/check-in', {
        method: 'POST',
        credentials: 'include',
        headers: headers,
        body: JSON.stringify(payload)
    }).then(function (response) {
        if (!response.ok) throw new Error('HTTP ' + response.status);
        restoreControls();
        form.__checkInKey = null;
        form.__checkInPayload = null;
        if (originatingFormIsCurrent() && typeof window.closeModal === 'function') {
            window.closeModal();
        }
        document.body.dispatchEvent(new Event('objectiveCreated'));
        if (window.GBToasts && window.GBToasts.show) {
            window.GBToasts.show(tr('goals-title', 'Goals'), tr('goals-check-in-saved', 'Check-in saved.'), 'success');
        }
    }).catch(function (error) {
        restoreControls();
        setStatus(tr('goals-check-in-failed', 'Could not save the check-in') + ': ' + error.message);
    });
};
