function openModal(id) {
    document.getElementById(id).classList.add('active');
}

function closeModal(id) {
    document.getElementById(id).classList.remove('active');
}

function showToast(message, type = 'success') {
    const container = document.getElementById('toast-container');
    const toast = document.createElement('div');
    toast.className = `toast toast-${type}`;
    toast.textContent = message;
    container.appendChild(toast);
    setTimeout(() => toast.remove(), 3000);
}

document.body.addEventListener('htmx:responseError', function(e) {
    showToast('An error occurred: ' + (e.detail.xhr.statusText || 'Unknown error'), 'error');
});

document.body.addEventListener('htmx:afterSwap', function(e) {
});

function editItem(id) {
    const tag = document.querySelector('script[data-table]');
    const table = tag ? tag.dataset.table : '';
    htmx.ajax('GET', `/api/data/${table}/${id}`, {
        target: '#edit-form',
        swap: 'innerHTML'
    }).then(() => openModal('edit-modal'));
}

function deleteItem(id) {
    if (confirm('Are you sure you want to delete this item?')) {
        const tag = document.querySelector('script[data-table]');
        const table = tag ? tag.dataset.table : '';
        htmx.ajax('DELETE', `/api/data/${table}/${id}`, {
            target: '#data-list',
            swap: 'innerHTML'
        }).then(() => showToast('Item deleted'));
    }
}
