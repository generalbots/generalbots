"use strict";

/* Console workflow: deterministic fixture, canned responses, tags and wrap-up. */

let fixtureInFlight = false;

function wantsAttendantFixture() {
    try {
        if (/[?&]fixture=1(?:[&#]|$)/.test(String(window.location?.search || ""))) return true;
        const params = window.__gbAppParams__;
        return !!(params && String(params.fixture) === "1");
    } catch (error) {
        return false;
    }
}

async function loadAttendantFixture() {
    if (fixtureInFlight) return;
    fixtureInFlight = true;
    const button = document.getElementById("attendantFixtureBtn");
    if (button) button.disabled = true;
    try {
        await attendantApi("/api/attendant/fixture", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: "{}",
        });
        showToast(at("attendant-fixture-ready", "Sample attendant data is ready."), "success");
        await loadAgents();
        await loadReferenceData();
        await loadQueue();
    } catch (error) {
        if (error && error.status === 403) {
            showToast(
                at("attendant-fixture-forbidden", "Administrator access is required to load the sample fixture."),
                "error",
            );
        } else {
            showToast(
                at("attendant-fixture-failed", "Could not load the sample fixture: {error}", {
                    error: attendantApiError(error),
                }),
                "error",
            );
        }
    } finally {
        fixtureInFlight = false;
        const current = document.getElementById("attendantFixtureBtn");
        if (current) current.disabled = false;
    }
}

async function loadCannedResponses() {
    try {
        const rows = await attendantApi("/api/attendant/canned");
        attendantCanned = Array.isArray(rows) ? rows : [];
        renderCannedResponses();
    } catch (error) {
        attendantCanned = [];
        showToast(
            at("attendant-canned-load-failed", "Could not load canned responses."),
            "error",
        );
    }
}

async function loadTagsCatalog() {
    try {
        const rows = await attendantApi("/api/attendant/tags");
        attendantTags = Array.isArray(rows) ? rows : [];
    } catch (error) {
        attendantTags = [];
        showToast(at("attendant-tags-load-failed", "Could not load tags."), "error");
    }
}

async function loadWrapUpCodes() {
    try {
        const rows = await attendantApi("/api/attendant/wrap-up-codes");
        attendantWrapUpCodes = Array.isArray(rows) ? rows : [];
    } catch (error) {
        attendantWrapUpCodes = [];
        showToast(
            at("attendant-wrap-up-codes-load-failed", "Could not load wrap-up codes."),
            "error",
        );
    }
}

async function loadReferenceData() {
    await Promise.all([loadCannedResponses(), loadTagsCatalog(), loadWrapUpCodes()]);
}

function renderCannedResponses() {
    const host = document.getElementById("quickResponses");
    if (!host || !attendantCanned.length) return;
    host.innerHTML = "";
    attendantCanned.forEach((item) => {
        const button = document.createElement("button");
        button.type = "button";
        button.className = "quick-response-btn";
        button.setAttribute("data-canned-id", item.id);
        if (item.shortcut) button.title = item.shortcut;
        button.textContent = item.title || item.content || "";
        button.addEventListener("click", () => useCannedResponse(item));
        host.appendChild(button);
    });
}

function useCannedResponse(item) {
    const input = document.getElementById("chatInput");
    if (!input || !item) return;
    const content = item.content || "";
    input.value = content;
    pendingCannedResponse = { id: item.id, content: content };
    input.dispatchEvent(new Event("input"));
    input.focus();
    document.querySelectorAll("#quickResponses .quick-response-btn").forEach((button) => {
        button.classList.toggle("active", button.getAttribute("data-canned-id") === item.id);
    });
}

function renderSessionTags(conv) {
    const host = document.getElementById("detailTags");
    if (!host) return;
    host.innerHTML = "";
    const tags = conv && Array.isArray(conv.tags) ? conv.tags : [];
    if (!tags.length) {
        const empty = document.createElement("span");
        empty.className = "tag-empty";
        empty.textContent = at("attendant-tags-empty", "No tags applied");
        host.appendChild(empty);
        return;
    }
    tags.forEach((tag) => {
        const chip = document.createElement("span");
        chip.className = "tag";
        chip.textContent = tag;
        host.appendChild(chip);
    });
}

function openTagModal() {
    if (!currentSessionId) {
        showToast(at("attendant-select-first", "Select a conversation first."), "warning");
        return;
    }
    const conv = conversations.find((item) => item.session_id === currentSessionId);
    const current = conv && Array.isArray(conv.tags) ? conv.tags : [];
    const names = [];
    attendantTags.forEach((tag) => {
        if (tag && tag.name && !names.includes(tag.name)) names.push(tag.name);
    });
    current.forEach((tag) => {
        if (tag && !names.includes(tag)) names.push(tag);
    });
    const host = document.getElementById("tagOptions");
    if (!host) return;
    host.innerHTML = "";
    if (!names.length) {
        const empty = document.createElement("p");
        empty.className = "empty-message";
        empty.textContent = at("attendant-tags-none-available", "No tags available");
        host.appendChild(empty);
    } else {
        names.forEach((name) => {
            const label = document.createElement("label");
            label.className = "attendant-option tag-option";
            const checkbox = document.createElement("input");
            checkbox.type = "checkbox";
            checkbox.value = name;
            checkbox.checked = current.includes(name);
            const text = document.createElement("span");
            text.textContent = name;
            label.appendChild(checkbox);
            label.appendChild(text);
            host.appendChild(label);
        });
    }
    const modal = document.getElementById("tagModal");
    if (modal) modal.classList.add("show");
    const first = host.querySelector("input[type=checkbox]");
    if (first) first.focus();
}

function closeTagModal() {
    const modal = document.getElementById("tagModal");
    if (modal) modal.classList.remove("show");
}

async function saveSessionTags() {
    const sessionId = currentSessionId;
    if (!sessionId) {
        showToast(at("attendant-select-first", "Select a conversation first."), "warning");
        return;
    }
    const tags = Array.from(document.querySelectorAll("#tagOptions input[type=checkbox]:checked"))
        .map((input) => input.value)
        .filter(Boolean);
    try {
        const updated = await attendantApi(
            "/api/attendant/sessions/" + encodeURIComponent(sessionId) + "/tags",
            {
                method: "PUT",
                headers: { "Content-Type": "application/json" },
                body: JSON.stringify({ tags: tags }),
            },
        );
        const conv = conversations.find((item) => item.session_id === sessionId);
        const normalized = attendantNormalizeSession(updated);
        if (conv && normalized) {
            conv.tags = normalized.tags;
            renderSessionTags(conv);
        } else if (conv) {
            conv.tags = tags;
            renderSessionTags(conv);
        }
        showToast(at("attendant-tags-saved", "Tags saved"), "success");
        closeTagModal();
        await loadQueue();
    } catch (error) {
        showToast(attendantApiError(error), "error");
    }
}

function showWrapUpModal() {
    if (!currentSessionId) {
        showToast(at("attendant-select-first", "Select a conversation first."), "warning");
        return;
    }
    const select = document.getElementById("wrapUpCode");
    if (select) {
        select.innerHTML = "";
        const none = document.createElement("option");
        none.value = "";
        none.textContent = attendantWrapUpCodes.length
            ? at("attendant-wrap-up-code-none", "No wrap-up code")
            : at("attendant-wrap-up-no-codes", "No wrap-up codes available");
        select.appendChild(none);
        attendantWrapUpCodes.forEach((code) => {
            const option = document.createElement("option");
            option.value = code.code || "";
            option.textContent = code.name || code.code || "";
            select.appendChild(option);
        });
    }
    const notes = document.getElementById("wrapUpNotes");
    if (notes) notes.value = "";
    const followUp = document.getElementById("wrapUpFollowUp");
    if (followUp) followUp.checked = false;
    const date = document.getElementById("wrapUpFollowUpDate");
    if (date) date.value = "";
    const modal = document.getElementById("wrapUpModal");
    if (modal) modal.classList.add("show");
    if (select) select.focus();
}

function closeWrapUpModal() {
    const modal = document.getElementById("wrapUpModal");
    if (modal) modal.classList.remove("show");
}

async function confirmWrapUp() {
    const sessionId = currentSessionId;
    if (!sessionId) {
        showToast(at("attendant-select-first", "Select a conversation first."), "warning");
        return;
    }
    const select = document.getElementById("wrapUpCode");
    const notesInput = document.getElementById("wrapUpNotes");
    const followUpInput = document.getElementById("wrapUpFollowUp");
    const dateInput = document.getElementById("wrapUpFollowUpDate");
    const code = select ? select.value : "";
    const notes = notesInput ? notesInput.value.trim() : "";
    const followUpRequired = followUpInput ? followUpInput.checked === true : false;
    const followUpDate = dateInput && dateInput.value ? dateInput.value : null;
    const wrapOptions = {
        method: "PUT",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
            wrap_up_code: code || null,
            notes: notes || null,
            follow_up_required: followUpRequired,
            follow_up_date: followUpDate,
        }),
    };
    try {
        await attendantApiFallback(
            "/api/attendant/sessions/" + encodeURIComponent(sessionId) + "/end",
            wrapOptions,
            "/api/attendance/resolve",
            {
                method: "POST",
                headers: { "Content-Type": "application/json" },
                body: JSON.stringify({ session_id: sessionId }),
            },
        );
        showToast(at("attendant-toast-wrap-up-done", "Conversation wrapped up"), "success");
        closeWrapUpModal();
        closeConversation();
        await loadQueue();
    } catch (error) {
        showToast(
            at("attendant-wrap-up-failed", "Could not wrap up the conversation: {error}", {
                error: attendantApiError(error),
            }),
            "error",
        );
    }
}

function bindAttendantWorkflowEvents() {
    const bind = (id, event, handler) => {
        const node = document.getElementById(id);
        if (node) node.addEventListener(event, handler);
    };
    bind("attendantFixtureBtn", "click", () => {
        void loadAttendantFixture();
    });
    bind("tagClose", "click", () => closeTagModal());
    bind("tagCancel", "click", () => closeTagModal());
    bind("tagSave", "click", () => {
        void saveSessionTags();
    });
    bind("wrapUpClose", "click", () => closeWrapUpModal());
    bind("wrapUpCancel", "click", () => closeWrapUpModal());
    bind("wrapUpConfirm", "click", () => {
        void confirmWrapUp();
    });
    ["tagModal", "wrapUpModal"].forEach((modalId) => {
        const modal = document.getElementById(modalId);
        if (!modal) return;
        modal.addEventListener("click", (event) => {
            if (event.target === modal) {
                if (modalId === "tagModal") closeTagModal();
                else closeWrapUpModal();
            }
        });
        modal.addEventListener("keydown", (event) => {
            if (event.key === "Escape") {
                if (modalId === "tagModal") closeTagModal();
                else closeWrapUpModal();
            }
        });
    });
}

(function () {
    const start = () => {
        bindAttendantWorkflowEvents();
        if (typeof attendantIdentity !== "undefined" && attendantIdentity && attendantIdentity.authenticated) {
            void loadReferenceData();
        }
        if (wantsAttendantFixture()) void loadAttendantFixture();
    };
    if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", start);
    else start();
})();
