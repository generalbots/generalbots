"use strict";

// #3156 — the attendee field was a bare comma-separated text input, so the
// org address book never reached the invitation form (the Contacts parity
// requirement). `GET /api/crm/contacts/suggestions?q=` already returns the
// branch-scoped contacts the caller may see (#3083, botcontacts
// `ui/fragments/recipient_suggestions.rs`), so the field suggests those
// addresses without a second address-book endpoint.
(function () {
    var LIST_ID = "calendar-attendee-contacts";
    var lastQuery = "";
    var timer = null;

    function token() {
        try {
            if (typeof window.getGBAccessToken === "function") return window.getGBAccessToken();
            return window.localStorage ? localStorage.getItem("gb-access-token") || "" : "";
        } catch (err) {
            return "";
        }
    }

    function field() {
        var modal = document.getElementById("event-modal");
        return modal ? modal.querySelector('input[name="attendees"]') : null;
    }

    function ensureList(input) {
        var list = document.getElementById(LIST_ID);
        if (!list) {
            list = document.createElement("datalist");
            list.id = LIST_ID;
            document.body.appendChild(list);
        }
        if (input && input.getAttribute("list") !== LIST_ID) {
            input.setAttribute("list", LIST_ID);
        }
        return list;
    }

    function currentTerm(value) {
        var parts = String(value || "").split(/[,;\n]/);
        return (parts[parts.length - 1] || "").trim();
    }

    function render(list, contacts) {
        list.textContent = "";
        contacts.forEach(function (contact) {
            if (!contact || !contact.email) return;
            if (contact.email.toLowerCase() === lastQuery.toLowerCase()) return;
            var option = document.createElement("option");
            option.value = contact.email;
            option.label = contact.name || contact.email;
            list.appendChild(option);
        });
    }

    function suggest(term, list) {
        if (term.length < 2 || term === lastQuery) return;
        lastQuery = term;
        var headers = {};
        var value = token();
        if (value) headers.Authorization = "Bearer " + value;
        fetch("/api/crm/contacts/suggestions?q=" + encodeURIComponent(term), { headers: headers })
            .then(function (r) { return r.ok ? r.json() : []; })
            .then(function (contacts) { render(list, Array.isArray(contacts) ? contacts : []); })
            .catch(function (err) {
                console.debug("[calendar] attendee suggestions unavailable", err);
            });
    }

    document.addEventListener("focusin", function (event) {
        if (!event.target.matches || !event.target.matches('input[name="attendees"]')) return;
        ensureList(event.target);
    });

    document.addEventListener("input", function (event) {
        if (!event.target.matches || !event.target.matches('input[name="attendees"]')) return;
        var list = ensureList(event.target);
        var term = currentTerm(event.target.value);
        if (timer) window.clearTimeout(timer);
        timer = window.setTimeout(function () { suggest(term, list); }, 250);
    });

    // The form is re-created from the template on every open; the attribute is
    // re-applied when the field first receives focus (see focusin above).
    window.CalendarContacts = {
        ensureList: ensureList,
        currentTerm: currentTerm,
        listId: LIST_ID
    };
})();
