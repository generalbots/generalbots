(function() {
    'use strict';

    const MAX_ERRORS = 50;
    const REPORT_ENDPOINT = '/api/client-errors';
    const BUNDLED_ORIGIN = window.location.protocol === 'tauri:' ||
        window.location.hostname === 'tauri.localhost';
    let errorQueue = [];
    let isReporting = false;

    // Match botsecurity_core::client_diagnostic. Only send bounded category
    // names and numbers, even when a caller passes a full exception object.
    const ERROR_TYPES = new Set([
        'Error', 'TypeError', 'SyntaxError', 'ReferenceError', 'RangeError',
        'URIError', 'NetworkError', 'SecurityError', 'AbortError', 'TimeoutError'
    ]);

    function formatError(error, context) {
        const name = error?.name;
        const report = { type: ERROR_TYPES.has(name) ? name : 'Error' };
        for (const field of ['lineno', 'colno']) {
            const value = context?.[field];
            if (Number.isInteger(value) && value >= 0 && value <= 0xffffffff) {
                report[field] = value;
            }
        }
        return report;
    }

    async function reportErrors() {
        if (BUNDLED_ORIGIN) { errorQueue = []; return; }
        if (isReporting || errorQueue.length === 0) return;

        isReporting = true;
        const errorsToReport = errorQueue.splice(0, MAX_ERRORS);
        errorQueue = [];

        try {
            const headers = { 'Content-Type': 'application/json' };
            const response = await fetch(REPORT_ENDPOINT, {
                method: 'POST',
                credentials: 'same-origin',
                referrerPolicy: 'no-referrer',
                redirect: 'error',
                headers: headers,
                body: JSON.stringify({ errors: errorsToReport })
            });

            if (!response.ok) {
                console.warn('[ErrorReporter] Failed to send errors:', response.status);
            } else {
                gbLog.debug('[ErrorReporter] Sent', errorsToReport.length, 'errors to server');
            }
        } catch {
            console.warn('[ErrorReporter] Failed to send errors');
            errorQueue.unshift(...errorsToReport);
            errorQueue.length = Math.min(errorQueue.length, MAX_ERRORS);
        } finally {
            isReporting = false;

            if (errorQueue.length > 0) {
                setTimeout(reportErrors, 1000);
            }
        }
    }

    function queueError(errorData) {
        if (BUNDLED_ORIGIN || errorQueue.length >= MAX_ERRORS) return;
        errorQueue.push(errorData);
        if (errorQueue.length >= 10) {
            reportErrors();
        }
    }

    window.addEventListener('error', (event) => {
        queueError(formatError(event.error, event));
    });

    window.addEventListener('unhandledrejection', () => {
        queueError({ type: 'UnhandledRejection' });
    });

    window.ErrorReporter = {
        report: function(error, context) {
            queueError(formatError(error, context));
        },
        reportNetworkError: function(_url, status) {
            const report = { type: 'NetworkError' };
            if (Number.isInteger(status) && status >= 100 && status <= 599) {
                report.http_status = status;
            }
            queueError(report);
        },
        flush: function() {
            reportErrors();
        }
    };

    if (document.readyState === 'complete') {
        setTimeout(reportErrors, 1000);
    } else {
        window.addEventListener('load', () => {
            setTimeout(reportErrors, 1000);
        });
    }

    gbLog.debug('[ErrorReporter] Client-side error reporting initialized');

    window.NavigationLogger = {
        log: function() {
            queueError({ type: 'Navigation' });
        }
    };

    function initNavigationTracking() {
        if (!document.body) {
            setTimeout(initNavigationTracking, 50);
            return;
        }

        if (document.body) {
            document.body.addEventListener('click', function(e) {
                const target = e.target.closest('[data-section]');
                if (target) {
                    const section = target.getAttribute('data-section');
                    const currentHash = window.location.hash.slice(1) || '';
                    if (section !== currentHash) {
                        setTimeout(() => {
                            window.NavigationLogger.log(currentHash || 'home', section, 'click');
                        }, 100);
                    }
                }
            }, true);
        }

        window.addEventListener('hashchange', function(e) {
            const oldURL = new URL(e.oldURL);
            const newURL = new URL(e.newURL);
            const fromHash = oldURL.hash.slice(1) || '';
            const toHash = newURL.hash.slice(1) || '';
            window.NavigationLogger.log(fromHash || 'home', toHash, 'hashchange');
        });

        gbLog.debug('[NavigationLogger] Navigation tracking initialized');
    }

    if (document.readyState === 'loading') {
        (function(){ var __cb = initNavigationTracking; if (document.readyState === "loading") { document.addEventListener("DOMContentLoaded", __cb); } else { __cb(); } })();
    } else {
        initNavigationTracking();
    }

    const originalCreateElement = document.createElement;
    document.createElement = function(tagName) {
        const element = originalCreateElement.call(document, tagName);
        if (tagName.toLowerCase() === 'link') {
            element.addEventListener('error', function() {
                if (this.href && window.ErrorReporter && window.ErrorReporter.reportNetworkError) {
                    window.ErrorReporter.reportNetworkError(this.href, 'LOAD_FAILED', 'Resource failed to load');
                }
            });
        }
        return element;
    };

    window.addEventListener('load', () => {
        setTimeout(() => {
            const failedResources = performance.getEntriesByType('resource').filter(entry =>
                entry.transferSize === 0 && entry.decodedBodySize > 0 && !entry.name.includes('anon') && entry.duration > 100
            );

            if (failedResources.length > 0) {
                console.warn('[ErrorReporter] Potentially failed resource count:', failedResources.length);
                failedResources.forEach(resource => {
                    window.ErrorReporter.reportNetworkError(resource.name, 'FAILED', 'Resource load timeout/failure');
                });
            }
        }, 5000);
    });
})();
