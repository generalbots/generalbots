(function () {
    "use strict";

    var SR = window.SurfaceRenderer;
    var element = SR._element;

    SR.renderConnectSteps = function (body, profile, control, connectText) {
        body.textContent = "";
        if (profile.leastPrivilege) body.appendChild(element("p", "surface-help", profile.leastPrivilege));
        var steps = profile.setupSteps || [], index = 0;
        if (steps.length) {
            var note = element("p", "surface-help");
            var next = element("button", "surface-submit", connectText("chat-connect-next-step", "Next"));
            note.setAttribute("role", "status");
            note.setAttribute("aria-live", "polite");
            next.type = "button";
            body.appendChild(note);
            body.appendChild(next);
            var show = function () {
                note.textContent = connectText("chat-connect-step-progress", "Step { $current } of { $total }",
                    { current: index + 1, total: steps.length }) + ": " + steps[index];
                control.hidden = index + 1 < steps.length;
                next.hidden = !control.hidden;
            };
            next.addEventListener("click", function () {
                if (index + 1 === steps.length) return;
                index += 1;
                show();
                if (!control.hidden) (control.querySelector("input, button") || control).focus();
            });
            show();
        }
        body.appendChild(control);
    };
})();
