let currentSessionId = null;
function gbt(key, fallback, params) {
  return window.gbT ? window.gbT(key, fallback, params) : fallback;
}

let isRecording = false;
let recordedActions = [];

async function browserRequest(path, options = {}) {
    const response = window.GBSession?.fetch
        ? await window.GBSession.fetch(path, options)
        : await fetch(path, { ...options, credentials: 'same-origin', mode: 'same-origin' });
    if (!response.ok) throw new Error('Browser request failed (' + response.status + ')');
    return response;
}

async function initBrowser() {
    try {
        const resp = await browserRequest('/api/browser/session', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ headless: false })
        });
        const data = await resp.json();
        if (typeof data.id !== 'string' || !data.id) throw new Error('Missing browser session');
        currentSessionId = data.id;
        const message = document.createElement('div');
        Object.assign(message.style, {
            width: '100%', height: '100%', display: 'flex', alignItems: 'center',
            justifyContent: 'center', color: 'var(--text-muted)'
        });
        const id = currentSessionId.slice(0, 8);
        message.textContent = gbt("browser-session-active", "Browser session " + id + " active.", { id });
        document.getElementById('browserCanvas').replaceChildren(message);
    } catch(e) {
        GBModal.alert(gbt("browser-init-failed", "Failed to initialize browser"));
    }
}

async function executeAction(actionType, payload) {
    if (!currentSessionId) return;
    try {
        await browserRequest(`/api/browser/session/${encodeURIComponent(currentSessionId)}/execute`, {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ action_type: actionType, payload })
        });
        updateTimeline();
        captureScreenshot();
    } catch(e) {
        console.error(e);
    }
}

async function toggleRecording() {
    if (!currentSessionId) {
        GBModal.alert(gbt("browser-init-first", "Please initialize browser first"));
        return;
    }

    const btn = document.getElementById('recordBtn');

    if (isRecording) {
        try {
            await browserRequest(`/api/browser/session/${encodeURIComponent(currentSessionId)}/record/stop`, { method: 'POST' });
            isRecording = false;
            btn.textContent = '⏺ Record';
            btn.classList.remove('recording-active');
        } catch(e) {
            console.error(e);
        }
    } else {
        try {
            await browserRequest(`/api/browser/session/${encodeURIComponent(currentSessionId)}/record/start`, { method: 'POST' });
            isRecording = true;
            btn.textContent = '⏹ Stop Recording';
            btn.classList.add('recording-active');
        } catch(e) {
            console.error(e);
        }
    }
}

async function browserNavigate(url) {
    if (!url) return;
    if (isRecording) {
        recordedActions.push({
            type: 'navigate',
            value: url,
            timestamp: Date.now()
        });
    }
    await executeAction('navigate', { url });
}

async function browserClick(selector) {
    if (isRecording) {
        recordedActions.push({
            type: 'click',
            selector: selector,
            timestamp: Date.now()
        });
    }
    await executeAction('click', { selector });
}

async function captureScreenshot() {
    if (!currentSessionId) return;
    try {
        await browserRequest(`/api/browser/session/${encodeURIComponent(currentSessionId)}/screenshot`);
        const gallery = document.getElementById('browserGallery');
        if (gallery) {
            const thumb = document.createElement('div');
            thumb.className = 'screenshot-thumb';
            thumb.textContent = gbt("browser-capture", "Capture");
            gallery.prepend(thumb);
        }
    } catch (e) { window.gbLogError ? gbLogError(e, "captureScreenshot") : console.error("captureScreenshot", e); }
}

async function exportTest() {
    if (!currentSessionId) {
        GBModal.alert(gbt("browser-no-session", "No active session"));
        return;
    }
    try {
        const resp = await browserRequest(`/api/browser/session/${encodeURIComponent(currentSessionId)}/record/export`);
        const data = await resp.json();

        const blob = new Blob([data.script], { type: 'text/javascript' });
        const a = document.createElement('a');
        a.href = URL.createObjectURL(blob);
        a.download = `test-${Date.now()}.spec.js`;
        a.click();
    } catch(e) {
        GBModal.alert(gbt("browser-export-failed", "Export failed"));
    }
}

function updateTimeline() {
    const timeline = document.getElementById('browserTimeline');
    if (!timeline) return;
    
    if (recordedActions.length === 0) {
        const empty = document.createElement('div');
        empty.className = 'botcoder-empty';
        empty.textContent = gbt("browser-no-actions", "No actions recorded");
        timeline.replaceChildren(empty);
        return;
    }

    const rows = document.createDocumentFragment();
    recordedActions.forEach(action => {
        const row = document.createElement('div');
        row.className = 'timeline-action';
        const type = document.createElement('span');
        type.className = 'action-type';
        type.textContent = '[' + action.type + ']';
        const details = document.createElement('span');
        details.className = 'action-details';
        details.textContent = action.selector || action.value || '';
        row.append(type, ' ', details);
        rows.append(row);
    });
    timeline.replaceChildren(rows);
}
