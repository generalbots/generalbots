(function () {
    'use strict';

    function bind(root, app) {
        if (root.__retailBound) return;
        root.__retailBound = true;
        const actions = {
            'load-all': app.loadAll,
            'show-create-branch': app.showCreateBranch,
            'show-create-promo': app.showCreatePromo,
            'show-create-supplier': app.showCreateSupplier,
            'show-create-rule': app.showCreateRule,
            'show-create-movement': app.showCreateMovement,
            'show-create-reorder': app.showCreateReorder,
            'ask-chat': app.askChat,
            'back-to-alerts': app.backToAlerts
        };

        root.addEventListener('click', function (event) {
            const target = event.target;
            const modal = target.closest('.retail-modal');
            if (modal) {
                if (target === modal || target.closest('[data-retail-close]')) app.closeModal(modal.id);
                return;
            }
            const tab = target.closest('.retail-tabs [data-tab]');
            if (tab) return app.switchTab(tab.dataset.tab, tab);
            const button = target.closest('[data-retail-action]');
            if (button) {
                const action = button.dataset.retailAction;
                if (Object.hasOwn(actions, action)) actions[action]();
                return;
            }
            const stock = target.closest('[data-retail-stock-link]');
            if (stock) return app.drillIntoStock(stock.dataset.retailStockLink, stock.dataset.retailStockBranch);
            const goal = target.closest('[data-retail-goal]');
            if (goal) app.openGoalPicker(goal.dataset.retailGoal);
        });

        root.addEventListener('change', function (event) {
            const field = event.target;
            if (field.dataset.retailFilter === 'branch') app.filterBranch(field.value);
            if (field.dataset.retailFilter === 'period') app.filterPeriod(field.value);
        });
        root.addEventListener('input', function (event) {
            if (event.target.dataset.retailInput === 'stock-search') app.searchStock(event.target.value);
        });
        root.addEventListener('keydown', function (event) {
            const modal = event.target.closest('.retail-modal');
            if (modal && event.key === 'Escape') {
                event.preventDefault();
                event.stopPropagation();
                app.closeModal(modal.id);
                return;
            }
            if (modal && event.key === 'Tab') {
                const fields = modal.querySelectorAll('button:enabled, input:enabled, select:enabled');
                const first = fields[0];
                const last = fields[fields.length - 1];
                if (event.shiftKey && (event.target === first || event.target.matches('h2'))) {
                    event.preventDefault();
                    last.focus();
                } else if (!event.shiftKey && event.target === last) {
                    event.preventDefault();
                    first.focus();
                }
                return;
            }
            const tab = event.target.closest('.retail-tabs [data-tab]');
            if (!tab) return;
            const tabs = Array.from(tab.closest('.retail-tabs').querySelectorAll('[data-tab]'));
            const index = tabs.indexOf(tab);
            let next;
            if (event.key === 'ArrowRight') next = tabs[(index + 1) % tabs.length];
            if (event.key === 'ArrowLeft') next = tabs[(index - 1 + tabs.length) % tabs.length];
            if (event.key === 'Home') next = tabs[0];
            if (event.key === 'End') next = tabs[tabs.length - 1];
            if (!next) return;
            event.preventDefault();
            app.switchTab(next.dataset.tab, next);
            next.focus();
        });
    }

    window.GBRetailEvents = { bind };
})();
