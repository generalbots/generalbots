            if ("serviceWorker" in navigator) {
                if (window.__TAURI_INTERNALS__ || window.GBTAURI) {
                    navigator.serviceWorker.getRegistrations().then(function (registrations) {
                        registrations.forEach(function (registration) { registration.unregister(); });
                    }).catch(function (err) {
                        console.debug("[gb-desktop] Could not list service workers:", err);
                    });
                } else {
                    window.addEventListener("load", function () {
                        navigator.serviceWorker.register("/sw.js").then(function (registration) {
                            if (registration && typeof registration.update === "function") {
                                registration.update().catch(function () {});
                            }
                        }).catch(function (err) {
                            console.debug("[gb-desktop] Service worker registration failed:", err);
                        });
                    });
                }
            }
