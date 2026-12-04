            (function () {
                function hideBootSplash() {
                    var splash = document.getElementById("gbBootSplash");
                    if (!splash || splash.dataset.gbHidden === "1") return;
                    splash.dataset.gbHidden = "1";
                    splash.classList.add("gb-boot-hidden");
                    setTimeout(function () {
                        if (splash.parentNode) splash.parentNode.removeChild(splash);
                    }, 400);
                }
                function suppressNativeContextMenu() {
                    document.addEventListener(
                        "contextmenu",
                        function (e) {
                            if (window.gbDebugContextMenu === true) return;
                            var t = e.target;
                            while (t && t !== document.body) {
                                var tag = (t.tagName || "").toUpperCase();
                                if (tag === "INPUT" || tag === "TEXTAREA" || t.isContentEditable) return;
                                t = t.parentElement;
                            }
                            e.preventDefault();
                        },
                        false
                    );
                }
                suppressNativeContextMenu();
                window.gbHideBootSplash = hideBootSplash;
                window.addEventListener("load", hideBootSplash);
                setTimeout(hideBootSplash, 30000);
            })();
        
