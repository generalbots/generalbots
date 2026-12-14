"use strict";

/*
 * #3351 — the Invite Participant dialog must use the persisted room-scoped
 * invite API, show a real link, close only on success and never present an
 * expired/used/revoked token as a pending invite.
 *
 * The pending-invite rule is exercised directly in the module; the remaining
 * checks pin the wiring that used to be a no-op stub.
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.join(__dirname, "..", "..");
let failed = 0;

function check(condition, label) {
    if (condition) {
        console.log("PASS " + label);
    } else {
        failed++;
        console.error("FAIL " + label);
    }
}

function read(file) {
    return fs.readFileSync(path.join(ROOT, file), "utf8");
}

const sandbox = {
    console: console,
    Date: Date,
    URLSearchParams: URLSearchParams,
    document: { getElementById: function () { return null; } },
    location: { origin: "https://suite.example" },
    navigator: {},
};
sandbox.window = sandbox;
vm.createContext(sandbox);
vm.runInContext(
    read("botui/ui/suite/meet/modules/51_invite.js"),
    sandbox,
    { filename: "51_invite.js" },
);
const pending = sandbox.meetInvitePending;

check(typeof pending === "function", "the dialog exposes its pending-invite rule");
if (typeof pending === "function") {
    const now = Date.parse("2026-12-14T12:00:00Z");
    check(pending({ uses: 0, max_uses: 2, expires_at: "2026-12-15T12:00:00Z" }, now) === true,
        "a fresh unused invite is pending");
    check(pending({ uses: 0, max_uses: 2, expires_at: "2026-12-13T12:00:00Z" }, now) === false,
        "an expired invite is not pending");
    check(pending({ uses: 2, max_uses: 2, expires_at: "2026-12-15T12:00:00Z" }, now) === false,
        "a fully-used invite is not pending");
    check(pending({ uses: 0, max_uses: 2, revoked_at: "2026-12-14T00:00:00Z" }, now) === false,
        "a revoked invite is not pending");
    check(pending({ uses: 0, max_uses: null, expires_at: null }, now) === true,
        "an unlimited invite is pending");
}

const invite = read("botui/ui/suite/meet/modules/51_invite.js");
check(invite.includes("/api/meet/conversations") && invite.includes("/invites"),
    "the dialog posts to the room-scoped invite API");
check(invite.includes("showCreatedInvite(link)") && invite.includes("hideModal('invite-modal')"),
    "success stores the returned link and closes the dialog");
check(invite.includes("setInviteStatus(error.message, true)"),
    "a failed create keeps the dialog open with the server reason");
check(invite.includes("loadInvites(roomId)") && invite.includes("data-revoke"),
    "pending invites are loaded and can be revoked");
check(invite.includes("meetInvitePending") && invite.includes("revoked_at"),
    "the pending list filters on live/expired/used tokens");

const server = read("botserver/crates/botmeet/src/handle_mute_all.rs");
check(server.includes("ensure_invitable_room") && server.includes("create_invite"),
    "send_meeting_invites persists a real invite");
check(server.includes("created_payload") && !server.includes('"status": "invites_sent"'),
    "the legacy endpoint returns the created invite, never the old stub payload");

const roomShapes = read("botserver/crates/botmeet/src/room_handlers.rs") +
    read("botserver/crates/botmeet/src/configure.rs");
check(roomShapes.includes("ensure_invitable_room") && roomShapes.includes("accept_invite"),
    "shell-created meeting rooms get a conversation on first invite");
check(roomShapes.includes("revoke_invite") && roomShapes.includes("invites/:invite_id"),
    "the invite can be revoked through the room API");

if (failed) {
    console.error(`issue_3351_meet_invite: ${failed} failed`);
    process.exit(1);
}
console.log("issue_3351_meet_invite: all checks passed");
