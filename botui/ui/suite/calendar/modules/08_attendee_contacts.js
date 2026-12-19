"use strict";

// #3156 — the attendee field was a bare comma-separated text input, so the
// org address book never reached the invitation form (the Contacts parity
// requirement). `GET /api/xrm/contacts/suggestions?q=` already returns the
// branch-scoped contacts the caller may see (#3083, botxrm
// `ui/fragments/recipient_suggestions.rs`), so the field suggests those
// addresses without a second address-book endpoint.
(function () {
    var LIST_ID = "calendar-attendee-contacts";
    var timer = null;
    var requestGeneration = 0;
    var activeInput = null;

    function isAttendee(input) {
        return input && input.matches && input.matches('#event-modal input[name="attendees"]');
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

    function clear(list) {
        if (list) list.textContent = "";
    }

    function render(list, contacts, term, value) {
        // The native datalist replaces the entire text field on selection.
        var prefix = value.slice(0, value.lastIndexOf(term));
        list.textContent = "";
        contacts.forEach(function (contact) {
            if (!contact || !contact.email) return;
            if (contact.email.toLowerCase() === term.toLowerCase()) return;
            var option = document.createElement("option");
            option.value = prefix + contact.email;
            option.label = contact.name || contact.email;
            list.appendChild(option);
        });
    }

    function suggest(term, input, list, generation) {
        if (term.length < 2 || generation !== requestGeneration || !isAttendee(input)) return;
        var headers = window.CalendarAuthHeaders ? window.CalendarAuthHeaders() : {};
        fetch("/api/xrm/contacts/suggestions?q=" + encodeURIComponent(term), { headers: headers })
            .then(function (r) {
                if (!r.ok) throw new Error("Contact suggestions request failed");
                return r.json();
            })
            .then(function (contacts) {
                if (generation !== requestGeneration || activeInput !== input || currentTerm(input.value) !== term ||
                    !isAttendee(input) || input.isConnected === false || input.closest('.hidden, [hidden]')) return;
                render(list, Array.isArray(contacts) ? contacts : [], term, input.value);
            })
            .catch(function (err) {
                if (generation === requestGeneration && activeInput === input) clear(list);
                console.debug("[calendar] attendee suggestions unavailable", err);
            });
    }

    document.addEventListener("focusin", function (event) {
        if (!isAttendee(event.target)) return;
        if (activeInput !== event.target) {
            requestGeneration++;
            clear(document.getElementById(LIST_ID));
        }
        activeInput = event.target;
        ensureList(event.target);
    });

    document.addEventListener("focusout", function (event) {
        if (event.target !== activeInput) return;
        activeInput = null;
        requestGeneration++;
        if (timer) window.clearTimeout(timer);
        clear(document.getElementById(LIST_ID));
    });

    document.addEventListener("input", function (event) {
        if (!isAttendee(event.target)) return;
        var list = ensureList(event.target);
        var term = currentTerm(event.target.value);
        activeInput = event.target;
        var generation = ++requestGeneration;
        if (timer) window.clearTimeout(timer);
        clear(list);
        if (term.length < 2) return;
        timer = window.setTimeout(function () { suggest(term, event.target, list, generation); }, 250);
    });

    // The form is re-created from the template on every open; the attribute is
    // re-applied when the field first receives focus (see focusin above).
    window.CalendarContacts = {
        ensureList: ensureList,
        currentTerm: currentTerm,
        listId: LIST_ID
    };
})();
