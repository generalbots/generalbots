(function () {
    "use strict";

    var MM = window.GBMeetMessaging;

    function bindComposer(isThread) {
        var prefix = isThread ? "mm-thread-" : "mm-";
        var form = document.getElementById(prefix + "composer");
        var input = document.getElementById(prefix + "input");
        if (!form || !input) return;
        function thread() { return isThread ? MM.state.threadRoot : null; }
        function submit(event) {
            event.preventDefault();
            if (!isThread || thread()) return MM.submitComposer(input, thread());
        }
        form.addEventListener("submit", submit);
        input.addEventListener("input", function () {
            if (isThread && !thread()) return;
            MM.updateComposerDraft(input, thread());
            if (!isThread) MM.suggestMentions(input);
        });
        input.addEventListener("keydown", function (event) {
            if (event.key !== "Enter" || event.shiftKey || event.isComposing) return;
            if (event.repeat) event.preventDefault();
            else submit(event);
        });
        var retry = document.getElementById(prefix + "retry-send");
        var discard = document.getElementById(prefix + "discard-send");
        if (retry) retry.addEventListener("click", function () {
            MM.retryComposer(thread());
            input.focus();
        });
        if (discard) discard.addEventListener("click", function () {
            MM.dismissComposerRetry(thread());
            input.focus();
        });
    }

    function bindAttachments() {
        var file = document.getElementById("mm-file");
        var attach = document.getElementById("mm-attach");
        if (!attach || !file) return;
        attach.addEventListener("click", function () { file.click(); });
        file.addEventListener("change", function () {
            MM.uploadFiles(file.files);
            file.value = "";
        });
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
        bindComposer(false);
        bindComposer(true);
        bindAttachments();
        var close = document.getElementById("mm-thread-close");
        if (close) close.addEventListener("click", MM.closeThread);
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
            });
    }

    start();
})();
