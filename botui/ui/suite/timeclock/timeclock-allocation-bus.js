"use strict";
/* #4532 — refresh the Timeclock workday view when another pane records a task change. */
(function () {
    window.addEventListener("storage", function (event) {
        if (!event || event.key !== "gb-timeclock-allocation-ping") return;
        var refresh = document.getElementById("tc-refresh");
        if (refresh) refresh.click();
        if (document.body && typeof CustomEvent !== "undefined") {
            document.body.dispatchEvent(new CustomEvent("tc-workday-changed"));
        }
    });
})();
