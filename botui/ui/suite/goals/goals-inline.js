let currentGoalsView = 'dashboard';

function invalidateGoalsModalCheckIns(host) {
    if (!host) return;
    host.__checkInGeneration = (typeof host.__checkInGeneration === 'number' ? host.__checkInGeneration : 0) + 1;
    host.__checkInForm = null;
    host.__checkInHtml = null;
}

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
    invalidateGoalsModalCheckIns(document.getElementById('goals-modal'));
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
        if (event.detail.target.id === 'goals-modal') {
            invalidateGoalsModalCheckIns(event.detail.target);
        }
    });
});

/* #3215 — the check-in modal GET renders a plain form; its submit posts the
   JSON contract the endpoint expects and closes the modal on success.
   #4322 — one logical submission is guarded per form instance: duplicate
   clicks/Enter share one request, feedback/focus/close stay tied to the
   originating form, and retries reuse its idempotency key. */
window.submitCheckIn = function (event, keyResultId) {
    if (event && event.preventDefault) event.preventDefault();
    var form = event && event.target ? event.target : document.querySelector('.check-in-form');
    if (form && !form.elements && form.form) form = form.form;
    if (form && typeof form.closest === 'function') {
        var enclosingForm = form.closest('form');
        if (enclosingForm) form = enclosingForm;
    }
    if (!form || !form.elements || !keyResultId) return;
    if (form.__checkInInFlight) return;
    var modalHost = document.getElementById('goals-modal');
    var modalHtml = modalHost && typeof modalHost.innerHTML === 'string' ? modalHost.innerHTML : null;
    var modalGeneration = modalHost && typeof modalHost.__checkInGeneration === 'number'
        ? modalHost.__checkInGeneration : 0;
    if (modalHost) {
        modalHost.__checkInForm = form;
        modalHost.__checkInHtml = modalHtml;
    }
    form.__checkInInFlight = true;
    if (typeof form.setAttribute === 'function') form.setAttribute('aria-busy', 'true');
    var controls = [];
    if (typeof form.querySelectorAll === 'function') {
        Array.prototype.forEach.call(
            form.querySelectorAll('button, input, select, textarea'),
            function (control) { controls.push(control); }
        );
    }
    var controlStates = controls.map(function (control) {
        return { control: control, disabled: !!control.disabled };
    });
    Array.prototype.forEach.call(controls, function (control) { control.disabled = true; });
    var activeBeforeSubmit = null;
    try {
        if (typeof document !== 'undefined' && document.activeElement &&
            (controls.indexOf(document.activeElement) !== -1 ||
                (typeof form.contains === 'function' && form.contains(document.activeElement)))) {
            activeBeforeSubmit = document.activeElement;
        }
    } catch (error) {
        activeBeforeSubmit = null;
    }
    var headers = { 'Content-Type': 'application/json' };
    if (window.GBSecurity && typeof window.GBSecurity.buildAuthHeaders === 'function') {
        headers = window.GBSecurity.buildAuthHeaders(headers);
    }
    var rawValue = form.elements.new_value && form.elements.new_value.value;
    var parsedValue = window.__gbGoals && typeof window.__gbGoals.parseDecimalInput === "function"
        ? window.__gbGoals.parseDecimalInput(rawValue)
        : (rawValue != null && String(rawValue).trim() !== "" ? Number(rawValue) : null);
    if (parsedValue === null || !Number.isFinite(parsedValue)) {
        restoreControls();
        var invalidStatus = setStatus(tr('goals-check-in-invalid-number', 'Enter a valid number.'), true);
        focusCurrentForm(invalidStatus);
        return;
    }
    var payload = {
        new_value: parsedValue,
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
    function statusRegion() {
        if (typeof form.querySelector !== 'function') return null;
        var status = form.querySelector('.check-in-status');
        if (!status && typeof document.createElement === 'function') {
            status = document.createElement('p');
            status.className = 'check-in-status';
            if (typeof form.appendChild === 'function') form.appendChild(status);
        }
        if (status && typeof status.setAttribute === 'function') {
            status.setAttribute('role', 'status');
            status.setAttribute('aria-live', 'polite');
            if (!status.getAttribute || !status.getAttribute('tabindex')) status.setAttribute('tabindex', '-1');
        }
        return status;
    }
    function setStatus(text, isError) {
        var status = statusRegion();
        if (!status) return null;
        if (status.classList && typeof status.classList.toggle === 'function') {
            status.classList.toggle('is-error', !!isError);
        }
        status.textContent = text;
        return status;
    }
    function originatingFormIsCurrent() {
        var host = document.getElementById('goals-modal');
        if (!host || host !== modalHost) return false;
        if (typeof host.contains === 'function') return host.contains(form);
        return host.__checkInForm === form &&
            host.__checkInHtml === modalHtml &&
            (typeof host.__checkInGeneration === 'number' ? host.__checkInGeneration : 0) === modalGeneration;
    }
    function restoreControls() {
        form.__checkInInFlight = false;
        if (typeof form.removeAttribute === 'function') form.removeAttribute('aria-busy');
        controlStates.forEach(function (state) {
            if (state.control) state.control.disabled = state.disabled;
        });
    }
    function focusCurrentForm(status) {
        if (!originatingFormIsCurrent()) return;
        var target = null;
        if (activeBeforeSubmit && typeof activeBeforeSubmit.focus === 'function' &&
            (typeof form.contains !== 'function' || form.contains(activeBeforeSubmit))) {
            target = activeBeforeSubmit;
        } else if (status && typeof status.focus === 'function') {
            target = status;
        }
        if (target) {
            try { target.focus(); } catch (error) { /* focus is best effort */ }
        }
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
        var status = setStatus(tr('goals-check-in-failed', 'Could not save the check-in') + ': ' + error.message, true);
        focusCurrentForm(status);
    });
};
