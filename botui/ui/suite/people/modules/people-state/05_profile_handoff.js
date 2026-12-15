/* #3514 — the directory result opens a compact profile whose Chat actions are
   distinct: "Message contact" starts a draft to the person, "Ask about profile"
   hands only the authorized profile reference to the assistant. Neither sends. */
(function () {
    "use strict";

    function scope() {
        return window.__peopleScope || {};
    }

    function t(key, fallback, params) {
        const text = window.gbT?.(key, fallback, params) || fallback;
        return Object.keys(params || {}).reduce(
            (out, name) => out.split("{" + name + "}").join(String(params[name])), text);
    }

    function currentName(contact) {
        const name = [contact.firstName, contact.lastName].filter(Boolean).join(" ").trim();
        return name || contact.email || String(contact.id || "");
    }

    function decorateMissingEmail() {
        const state = scope().state;
        const detail = document.getElementById("contact-detail");
        const contact = state && state.currentContact;
        if (!detail || !contact) return;
        const existing = detail.querySelector(".people-missing-email");
        if (contact.email) {
            if (existing) existing.remove();
            return;
        }
        if (existing) return;
        const note = document.createElement("p");
        note.className = "people-missing-email";
        note.setAttribute("role", "status");
        note.textContent = t("people-missing-email",
            "No email address on this profile. Add one to email this contact, or ask the assistant about the authorized profile.");
        const add = document.createElement("button");
        add.type = "button";
        add.className = "btn-text";
        add.textContent = t("people-add-email", "Add email");
        add.addEventListener("click", function () {
            if (typeof scope().editContact === "function") scope().editContact();
            const field = document.querySelector('#contact-form input[name="email"]');
            if (field) field.focus();
        });
        note.append(" ", add);
        const actions = detail.querySelector(".contact-quick-actions");
        if (actions) actions.after(note);
    }

    function askAboutProfile(contact) {
        const detail = document.getElementById("contact-detail");
        if (!detail || !contact) return;
        if (!window.GBEntityChat || typeof window.GBEntityChat.attach !== "function") {
            if (typeof scope().setPeopleStatus === "function") {
                scope().setPeopleStatus(t("entity-chat-chat-unavailable", "Chat is not available here."));
            }
            return;
        }
        let destination = detail.querySelector(".people-chat-destination");
        if (!destination) {
            destination = document.createElement("p");
            destination.className = "people-chat-destination";
            destination.textContent = t("people-ask-destination",
                "Destination: Chat — assistant help about this authorized profile, not a message to the person.");
            const actions = detail.querySelector(".contact-quick-actions");
            if (actions) actions.after(destination);
        }
        let host = detail.querySelector(".people-chat-host");
        if (!host) {
            host = document.createElement("div");
            host.className = "people-chat-host";
            destination.after(host);
        }
        host.hidden = false;
        window.GBEntityChat.attach(host, {
            entity: { type: "person", id: contact.id, name: currentName(contact) },
            context: t("people-chat-profile-context",
                "Authorized profile: {name} ({kind}). Use only fields visible on this profile; do not reveal private HR fields, addresses, phone numbers or notes.", {
                    name: currentName(contact),
                    kind: typeof scope().contactKindLabel === "function"
                        ? scope().contactKindLabel(contact)
                        : t("people-kind-directory", "Directory contact")
                }),
            question: t("people-chat-profile-question",
                "What does this profile tell me about the person's role and organization?"),
            recheck: function () {
                const state = scope().state;
                return { allowed: !!(state && state.currentContact && state.currentContact.id === contact.id) };
            },
            draftKey: `gb-chat-draft:person-profile:${contact.id}`,
            draftStore: (function () { try { return window.sessionStorage || null; } catch (error) { return null; } })(),
            id: contact.id
        });
        const textarea = host.querySelector("textarea");
        if (textarea) textarea.focus();
    }

    if (!window.__peopleHandoffBound) {
        window.__peopleHandoffBound = true;
        document.addEventListener("click", function (event) {
            const ask = event.target.closest?.('[data-action="ask"]');
            if (!ask) return;
            event.preventDefault();
            const state = scope().state;
            askAboutProfile(state && state.currentContact);
        });

        let scheduled = false;
        const refresh = function () {
            if (scheduled) return;
            scheduled = true;
            const run = function () { scheduled = false; decorateMissingEmail(); };
            if (typeof window.requestAnimationFrame === "function") window.requestAnimationFrame(run);
            else setTimeout(run, 0);
        };
        if (typeof MutationObserver === "function") {
            const observer = new MutationObserver(refresh);
            observer.observe(document.body, { childList: true, subtree: true });
        }
        document.addEventListener("htmx:afterSwap", refresh);
        window.GBPeopleHandoff = { refresh: decorateMissingEmail };
        refresh();
    }
    decorateMissingEmail();
})();
