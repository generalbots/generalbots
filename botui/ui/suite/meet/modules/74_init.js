(function () {
    "use strict";

    var MM = window.GBMeetMessaging;

    function bindComposer() {
        var form = document.getElementById("mm-composer");
        var input = document.getElementById("mm-input");
        var file = document.getElementById("mm-file");
        var attach = document.getElementById("mm-attach");
        if (!form || !input) return;
        form.addEventListener("submit", function (event) {
            event.preventDefault();
            var text = input.value;
            input.value = "";
            MM.send(text, null, null);
        });
        input.addEventListener("input", function () {
            MM.saveDraft(MM.state.roomId, null, input.value);
            MM.setStatus("");
            MM.suggestMentions(input);
        });
        input.addEventListener("keydown", function (event) {
            if (event.key === "Enter" && !event.shiftKey) {
                event.preventDefault();
                var text = input.value;
                input.value = "";
                MM.send(text, null, null);
            }
        });
        if (attach && file) {
            attach.addEventListener("click", function () {
                file.click();
            });
            file.addEventListener("change", function () {
                MM.uploadFiles(file.files);
                file.value = "";
            });
        }
    }

    function bindThread() {
        var close = document.getElementById("mm-thread-close");
        if (close) close.addEventListener("click", MM.closeThread);
        var form = document.getElementById("mm-thread-composer");
        var input = document.getElementById("mm-thread-input");
        if (form && input) {
            form.addEventListener("submit", function (event) {
                event.preventDefault();
                var text = input.value;
                input.value = "";
                MM.send(text, MM.state.threadRoot, MM.state.threadRoot);
            });
            input.addEventListener("input", function () {
                MM.saveDraft(MM.state.roomId, MM.state.threadRoot, input.value);
            });
            input.addEventListener("keydown", function (event) {
                if (event.key === "Enter" && !event.shiftKey) {
                    event.preventDefault();
                    var text = input.value;
                    input.value = "";
                    MM.send(text, MM.state.threadRoot, MM.state.threadRoot);
                }
            });
        }
    }

    function bindSearch() {
        var input = document.getElementById("mm-search");
        var close = document.getElementById("mm-close-search");
        if (input) {
            input.addEventListener("keydown", function (event) {
                if (event.key === "Enter") {
                    event.preventDefault();
                    MM.runSearch(input.value);
                }
                if (event.key === "Escape") MM.closeSearch();
            });
        }
        if (close) close.addEventListener("click", MM.closeSearch);
    }

    function hideMentionMenu(event) {
        var menu = document.getElementById("mm-mention-menu");
        var input = document.getElementById("mm-input");
        if (!menu || menu.hidden) return;
        if (menu.contains(event.target) || event.target === input) return;
        menu.hidden = true;
    }

    function start() {
        MM.mount();
        if (!document.getElementById("meet-messaging")) return;
        if (typeof MM.initCallBar === "function") MM.initCallBar();
        bindComposer();
        bindThread();
        bindSearch();
        document.addEventListener("click", hideMentionMenu);
        MM.loadIdentity()
            .then(function () {
                return MM.loadRooms();
            })
            .then(function () {
                MM.loadMentionCount();
                if (typeof MM.startAttention === "function") MM.startAttention();
                if (typeof MM.redeemPendingLink === "function") MM.redeemPendingLink();
                // #3351 — a copied `/meet?room=…` or `/meet?invite=…` link must
                // open the meeting instead of landing on the rooms list.
                if (typeof window.redeemMeetInvite === "function") window.redeemMeetInvite();
            });
    }

    start();
})();
