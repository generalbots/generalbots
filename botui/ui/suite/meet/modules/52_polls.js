(function () {
    "use strict";
    const room = document.getElementById("meeting-room");
    const anchor = room?.querySelector("#minutes-btn");
    const sidebar = room?.querySelector(".room-sidebar");
    if (!anchor || !sidebar || room.querySelector("#polls-panel")) return;

    function t(key, fallback) {
        return window.gbT ? window.gbT("meet-poll-" + key, fallback) : fallback;
    }
    function element(tag, text, className) {
        const el = document.createElement(tag);
        if (text) el.textContent = text;
        if (className) el.className = className;
        return el;
    }
    function button(label, click, style = "btn-secondary") {
        const el = element("button", label, style);
        el.type = "button";
        el.addEventListener("click", click);
        return el;
    }

    const title = t("title", "Polls");
    const toggle = () => window.togglePanel("polls");
    const tab = button(title, toggle, "control-btn");
    tab.id = "polls-btn";
    tab.setAttribute("aria-controls", "polls-panel");
    anchor.before(tab);
    const panel = element("div", "", "sidebar-panel hidden");
    panel.id = "polls-panel";
    sidebar.append(panel);
    const header = element("div", "", "panel-header");
    const close = button("×", toggle, "btn-icon-sm");
    close.setAttribute("aria-label", title + " ×");
    header.append(element("h3", title), close);
    const body = element("div", "", "meet-poll-body");
    const status = element("p");
    status.setAttribute("role", "status");
    const list = element("div");
    const form = element("form");
    const fields = ["Question", "Option A", "Option B"].map((label, index) => {
        const input = element("input");
        input.required = true;
        input.maxLength = index ? 80 : 200;
        input.placeholder = t(["question", "first", "second"][index], label);
        input.setAttribute("aria-label", input.placeholder);
        form.append(input);
        return input;
    });
    form.append(element("button", t("create", "Create poll"), "btn-primary"));
    body.append(button(t("refresh", "Refresh"), () => load()), status, list, form);
    panel.append(header, body);

    let generation = 0;
    let currentRoom;
    function render(polls) {
        list.replaceChildren();
        if (!polls.length) status.textContent = t("empty", "No polls yet.");
        for (const poll of polls) {
            const section = element("section");
            section.append(element("strong", poll.question));
            poll.options.forEach((label, option) => {
                const count = poll.counts[option] || 0;
                section.append(button(label + " (" + count + ")", () =>
                    load("/" + encodeURIComponent(poll.id) + "/vote", {option})));
            });
            list.append(section);
        }
    }
    async function load(suffix = "", payload) {
        const id = window._meetState?.roomId;
        const request = ++generation;
        const active = () => request === generation && id === window._meetState?.roomId && room.isConnected;
        if (currentRoom !== id) {
            list.replaceChildren();
            form.reset();
            currentRoom = id;
        }
        if (!id) return;
        const controls = body.querySelectorAll("button");
        controls.forEach(el => { el.disabled = true; });
        status.textContent = "…";
        const url = "/api/meet/rooms/" + encodeURIComponent(id) + "/polls";
        const send = (path, opts) => window.GBSession?.fetch
            ? window.GBSession.fetch(path, opts) : fetch(path, opts);
        try {
            if (payload) {
                const saved = await send(url + suffix, {
                    method: "POST", headers: {"Content-Type": "application/json"},
                    body: JSON.stringify(payload)
                });
                if (!active()) return;
                if (!saved.ok) throw new Error(String(saved.status));
                if (!suffix) form.reset();
            }
            const response = await send(url, {cache: "no-store"});
            if (!response.ok) throw new Error(String(response.status));
            const data = await response.json();
            if (!active()) return;
            status.textContent = "";
            render(data.polls);
        } catch (error) {
            if (active()) status.textContent = error.message === "403"
                ? t("denied", "You do not have permission for this action.")
                : t("error", "Could not update polls. Refresh and try again.");
        } finally {
            if (active()) controls.forEach(el => { el.disabled = false; });
        }
    }
    form.addEventListener("submit", event => {
        event.preventDefault();
        const [question, first, second] = fields.map(field => field.value.trim());
        if (question && first && second) load("", {question, options: [first, second]});
    });
    window.refreshMeetPolls = () => load();
})();
