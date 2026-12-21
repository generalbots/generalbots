
if (typeof htmx === 'undefined') {
    var s = document.createElement('script');
    s.src = '/suite/js/vendor/htmx.min.js';
    document.body.appendChild(s);
}
// #4628 — late fragment swaps must never insert into a detached target.
if (typeof document !== 'undefined' && !window.__gbSlidesHtmxTargetGuard) {
    window.__gbSlidesHtmxTargetGuard = true;
    document.addEventListener('htmx:beforeSwap', function (event) {
        var detail = event.detail || {};
        var target = detail.target;
        var live = !!target && (typeof target.isConnected === 'boolean'
            ? target.isConnected
            : !!(document.body && document.body.contains(target)));
        if (!live) detail.shouldSwap = false;
    });
}
