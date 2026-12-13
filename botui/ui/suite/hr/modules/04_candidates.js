(function (app) {
    "use strict";
    const {get, fetchApi, t, esc, empty, live} = app;
    const host = get("hrCandidateList");
    const search = get("hrCandidateSearch");
    const queue = get("hrCandidateQueue");
    const prev = get("hrCandidatePrev");
    const next = get("hrCandidateNext");
    let ticket = 0;
    app.loadCandidates = function (version) {
        let offset = 0;
        let timer;
        async function render() {
            const request = ++ticket;
            prev.disabled = next.disabled = true;
            host.textContent = t("xrm-loading", "Loading…");
            get("hrCandidateCount").textContent = "";
            try {
                const query = new URLSearchParams({ review: String(queue.value === "review"), q: search.value.trim(), offset });
                const data = await fetchApi("candidates?" + query);
                if (!live(version) || request !== ticket) return;
                host.innerHTML = data.items.map(person =>
                    '<article class="hr-item"><div><strong>' + esc(person.name) + '</strong><small>' +
                    esc(person.title) + '</small></div><button class="btn-secondary" type="button" data-profile="' +
                    esc(person.id) + '">' + esc(t("entity-chat-open", "Open in Chat")) + '</button></article>'
                ).join("") || empty();
                host.onclick = event => {
                    const id = event.target.closest("[data-profile]")?.dataset.profile;
                    const person = data.items.find(row => row.id === id);
                    if (person) window.GBEntityChat.open({type:"person", id, name:person.name});
                };
                get("hrCandidateCount").textContent = data.total ? (offset + 1) + "–" + (offset + data.items.length) + " / " + data.total : "0";
                prev.disabled = offset === 0;
                next.disabled = offset + data.items.length >= data.total;
            } catch (e) {
                if (!live(version) || request !== ticket) return;
                host.textContent = e.status === 403 ? t("hr-queue-restricted", "HR administrator access required") :
                    t("app-service-unavailable", "Service unavailable");
            }
        }
        prev.onclick = () => { offset = Math.max(0, offset - 25); render(); };
        next.onclick = () => { offset += 25; render(); };
        search.oninput = queue.onchange = () => {
            clearTimeout(timer);
            offset = 0;
            timer = setTimeout(() => { if (live(version)) render(); }, 250);
        };
        render();
    };
})(window.__gbHr);
