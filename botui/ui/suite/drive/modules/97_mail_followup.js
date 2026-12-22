"use strict";
/* Mail follow-up destination review card for Drive (#4620).
   Split out of 99_init.js to keep the bootstrap under the 450-line budget. */

function confirmDriveMailCopy(payload, card) {
    if (window.GBMailFollowup && window.GBMailFollowup.removeReview) window.GBMailFollowup.removeReview(card);
    var title = String((payload && payload.title) || "Follow-up from email");
    var safeName = title.replace(/[^a-zA-Z0-9._ -]/g, "").trim().slice(0, 80) || "Follow-up from email";
    var fileName = "Follow-up - " + safeName + ".txt";
    var text = window.GBMailFollowup && typeof window.GBMailFollowup.contextDescription === "function"
        ? window.GBMailFollowup.contextDescription(payload)
        : title + "\nThread: " + String((payload && payload.fromMail) || "");
    var bytes = new TextEncoder().encode(text);
    var binary = "";
    for (var i = 0; i < bytes.length; i += 1) binary += String.fromCharCode(bytes[i]);
    var encoded = btoa(binary);
    var path = currentPath ? currentPath.replace(/\/$/, "") + "/" + fileName : fileName;
    var status = card ? card.querySelector("[data-mail-followup-status]") : null;
    if (status) status.textContent = gbT("mail-followup-drive-saving", "Saving copy to Drive...");
    return apiRequest("/write", {
        method: "POST",
        body: JSON.stringify({ bucket: getEffectiveBucket(), path: path, content: encoded, scope: currentScope })
    }).then(function () {
        if (card && card.parentNode) card.parentNode.removeChild(card);
        showNotification(gbT("mail-followup-drive-created", "Copy saved to Drive."), "success");
        return loadFiles(currentPath, currentBucket);
    }).catch(function (error) {
        if (status) status.textContent = gbT("mail-followup-failed", "The follow-up could not be prepared. Try again.") + " " + (error && error.message ? error.message : "");
    });
}

function showMailFollowupReview(payload) {
    if (!payload || !payload.fromMail) return;
    var root = driveRootElement();
    if (!root) { setTimeout(function () { showMailFollowupReview(payload); }, 200); return; }
    var old = root.querySelector(".gb-drive-mail-followup");
    if (old) old.remove();
    var card = document.createElement("div");
    card.className = "gb-drive-mail-followup";
    card.style.cssText = "margin:12px;padding:12px;border:1px solid var(--id-line, var(--id-border, #cbd5e1));border-radius:var(--id-radius-sm, 8px);background:var(--id-surface-solid, transparent);color:var(--id-ink, inherit);";
    if (window.GBMailFollowup && typeof window.GBMailFollowup.reviewBanner === "function") {
        card.appendChild(window.GBMailFollowup.reviewBanner(payload, "drive"));
    }
    var status = document.createElement("p");
    status.className = "mail-followup-status";
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");
    status.setAttribute("data-mail-followup-status", "1");
    var actions = document.createElement("div");
    actions.className = "mail-followup-actions";
    actions.style.cssText = "display:flex;gap:8px;margin-top:8px;";
    var cancel = document.createElement("button");
    cancel.type = "button";
    cancel.className = "btn-secondary";
    cancel.textContent = gbT("action-cancel", "Cancel");
    cancel.addEventListener("click", function () { if (card.parentNode) card.parentNode.removeChild(card); });
    var confirm = document.createElement("button");
    confirm.type = "button";
    confirm.className = "btn-primary";
    confirm.textContent = gbT("mail-followup-confirm-copy", "Confirm copy");
    confirm.addEventListener("click", function () {
        confirm.disabled = true;
        confirmDriveMailCopy(payload, card).then(function () { confirm.disabled = false; });
    });
    actions.appendChild(cancel);
    actions.appendChild(confirm);
    card.appendChild(actions);
    card.appendChild(status);
    root.insertBefore(card, root.firstChild);
}

function consumeDriveMailFollowupOnce() {
    if (!window.GBMailFollowup || !driveRootElement()) return;
    var pending = typeof window.GBMailFollowup.consume === "function" ? window.GBMailFollowup.consume("drive") : null;
    if (pending) showMailFollowupReview(pending);
}
if (!window.__gbDriveMailFollowupBound) {
    window.__gbDriveMailFollowupBound = true;
    document.addEventListener("gb:mail-followup", function (event) {
        var detail = event && event.detail || {};
        if (String(detail.app || "") === "drive" && detail.payload) {
            setTimeout(function () { showMailFollowupReview(detail.payload); }, 0);
        }
    });
}

