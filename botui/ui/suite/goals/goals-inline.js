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
    var token = (typeof window.getGBAccessToken === 'function' && window.getGBAccessToken()) ||
        (window.GBSecurity && window.GBSecurity.getToken && window.GBSecurity.getToken()) ||
        localStorage.getItem('gb-access-token') || '';
    var payload = {
        new_value: Number(form.elements.new_value && form.elements.new_value.value),
        note: (form.elements.note && form.elements.note.value) || '',
        confidence: (form.elements.confidence && form.elements.confidence.value) || 'medium',
        blockers: (form.elements.blockers && form.elements.blockers.value) || ''
    };
    fetch('/api/goals/key-results/' + encodeURIComponent(keyResultId) + '/check-in', {
        method: 'POST',
        credentials: 'include',
        headers: token
            ? { 'Content-Type': 'application/json', 'Authorization': 'Bearer ' + token }
            : { 'Content-Type': 'application/json' },
        body: JSON.stringify(payload)
    }).then(function (response) {
        if (!response.ok) throw new Error('HTTP ' + response.status);
        if (typeof window.closeModal === 'function') window.closeModal();
        document.body.dispatchEvent(new Event('objectiveCreated'));
        if (window.GBToasts && window.GBToasts.show) {
            var tr = function (key, fallback) {
                return typeof window.gbT === 'function' ? window.gbT(key, fallback) : fallback;
            };
            window.GBToasts.show(tr('goals-title', 'Goals'), tr('goals-check-in-saved', 'Check-in saved.'), 'success');
        }
    }).catch(function (error) {
        var status = form.querySelector('.check-in-status');
        if (!status) {
            status = document.createElement('p');
            status.className = 'check-in-status';
            form.appendChild(status);
        }
        var tr = function (key, fallback) {
            return typeof window.gbT === 'function' ? window.gbT(key, fallback) : fallback;
        };
        status.textContent = tr('goals-check-in-failed', 'Could not save the check-in') + ': ' + error.message;
    });
};
