
function setActiveNav(el) {
    document.querySelectorAll('.admin-nav .nav-item').forEach(item => {
        item.classList.remove('active');
    });
    el.classList.add('active');
}

function toggleAdminSidebar() {
    const sidebar = document.querySelector('.admin-sidebar');
    if (sidebar) {
        sidebar.classList.toggle('open');
    }
}

document.addEventListener('htmx:responseError', function(e) {
    if (e.detail.target.id === 'admin-content') {
        const template = document.getElementById('dashboard-template');
        if (template) {
            e.detail.target.innerHTML = template.innerHTML;
        }
    }
});

document.addEventListener('click', function(e) {
    const sidebar = document.querySelector('.admin-sidebar');
    const menuToggle = document.querySelector('.admin-menu-toggle');
    
    if (sidebar && sidebar.classList.contains('open')) {
        if (!sidebar.contains(e.target) && !menuToggle?.contains(e.target)) {
            sidebar.classList.remove('open');
        }
    }
});

document.addEventListener('keydown', function(e) {
    if (e.key === 'Escape') {
        const sidebar = document.querySelector('.admin-sidebar');
        if (sidebar && sidebar.classList.contains('open')) {
            sidebar.classList.remove('open');
        }
        
        document.querySelectorAll('.modal[open]').forEach(modal => {
            modal.close();
        });
    }
});

function confirmAction(message, onConfirm, onCancel) {
    var msg = message || 'Are you sure you want to perform this action?';
    if (window.GBModal && typeof window.GBModal.confirm === 'function') {
        window.GBModal.confirm(msg, 'Confirm', onConfirm || function () {}, onCancel || function () {});
        return;
    }
    if (window.GBToasts && typeof window.GBToasts.show === 'function') {
        window.GBToasts.show('Confirm', msg, 'warning');
    }
    if (typeof onCancel === 'function') onCancel();
}

function formatBytes(bytes) {
    if (bytes === 0) return '0 Bytes';
    const k = 1024;
    const sizes = ['Bytes', 'KB', 'MB', 'GB', 'TB'];
    const i = Math.floor(Math.log(bytes) / Math.log(k));
    return parseFloat((bytes / Math.pow(k, i)).toFixed(2)) + ' ' + sizes[i];
}

function formatRelativeTime(date) {
    const now = new Date();
    const past = new Date(date);
    const diffMs = now - past;
    const diffSec = Math.floor(diffMs / 1000);
    const diffMin = Math.floor(diffSec / 60);
    const diffHour = Math.floor(diffMin / 60);
    const diffDay = Math.floor(diffHour / 24);
    
    if (diffSec < 60) return 'just now';
    if (diffMin < 60) return `${diffMin}m ago`;
    if (diffHour < 24) return `${diffHour}h ago`;
    if (diffDay < 7) return `${diffDay}d ago`;
    
    return gbFormatDate(past);
}
