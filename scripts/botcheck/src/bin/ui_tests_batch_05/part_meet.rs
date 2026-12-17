use super::*;

// ─────────────────────────────────────────────────────────────────────────────
// 6. issue_3351_meet_invite.test.js
// ─────────────────────────────────────────────────────────────────────────────

pub(crate) fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era_base = if y >= 0 { y } else { y - 399 };
    let era = era_base / 400;
    let yoe = y - era * 400;
    let mp = month + (if month > 2 { -3 } else { 9 });
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

pub(crate) fn parse_iso8601_millis(value: &str) -> Option<i64> {
    let trimmed = value.trim();
    let (date_part, rest) = trimmed.split_once('T').or_else(|| trimmed.split_once(' '))?;
    let mut date_iter = date_part.split('-');
    let year: i64 = date_iter.next()?.parse().ok()?;
    let month: i64 = date_iter.next()?.parse().ok()?;
    let day: i64 = date_iter.next()?.parse().ok()?;
    let (time_part, tz_part) = if let Some(stripped) = rest.strip_suffix('Z') {
        (stripped, "Z")
    } else {
        let mut split_at = None;
        for (idx, ch) in rest.char_indices() {
            if (ch == '+' || ch == '-') && idx > 2 {
                split_at = Some(idx);
                break;
            }
        }
        match split_at {
            Some(idx) => (&rest[..idx], &rest[idx..]),
            None => (rest, "Z"),
        }
    };
    let mut time_iter = time_part.split(':');
    let hour: i64 = time_iter.next()?.parse().ok()?;
    let minute: i64 = time_iter.next()?.parse().ok()?;
    let seconds_part = time_iter.next().unwrap_or("0");
    let (sec_str, frac_str) = seconds_part.split_once('.').unwrap_or((seconds_part, "0"));
    let second: i64 = sec_str.parse().ok()?;
    let mut millis: i64 = 0;
    if !frac_str.is_empty() {
        let mut padded = frac_str.chars().take(3).collect::<String>();
        while padded.len() < 3 {
            padded.push('0');
        }
        millis = padded.parse().unwrap_or(0);
    }
    let mut tz_offset_secs: i64 = 0;
    if tz_part != "Z" && !tz_part.is_empty() {
        let sign = if tz_part.starts_with('-') { -1 } else { 1 };
        let body = &tz_part[1..];
        let (h, m) = body.split_once(':').unwrap_or((body, "0"));
        let hours: i64 = h.parse().unwrap_or(0);
        let mins: i64 = m.parse().unwrap_or(0);
        tz_offset_secs = sign * (hours * 3600 + mins * 60);
    }
    let days = days_from_civil(year, month, day);
    let secs = days * 86400 + hour * 3600 + minute * 60 + second - tz_offset_secs;
    Some(secs * 1000 + millis)
}

#[derive(Default, Clone, Debug)]
pub(crate) struct MeetInvite {
    pub(crate) uses: Option<i64>,
    pub(crate) max_uses: Option<i64>,
    pub(crate) expires_at: Option<String>,
    pub(crate) revoked_at: Option<String>,
}

pub(crate) fn meet_invite_pending(invite: Option<&MeetInvite>, now_ms: i64) -> bool {
    let invite = match invite {
        Some(value) => value,
        None => return false,
    };
    if invite
        .revoked_at
        .as_deref()
        .map(|value| !value.is_empty())
        .unwrap_or(false)
    {
        return false;
    }
    if let Some(expires) = invite.expires_at.as_deref() {
        if !expires.is_empty() {
            if let Some(at) = parse_iso8601_millis(expires) {
                if at <= now_ms {
                    return false;
                }
            }
        }
    }
    if let Some(max_uses) = invite.max_uses {
        if invite.uses.unwrap_or(0) >= max_uses {
            return false;
        }
    }
    true
}

#[test]
pub(crate) fn issue_3351_meet_invite_fixtures_and_source_contracts() {
    let mut c = Checker::new();
    let Some(now) = parse_iso8601_millis("2026-12-14T12:00:00Z") else {
        assert!(false, "fixture timestamp parses");
        return;
    };

    let fresh = MeetInvite {
        uses: Some(0),
        max_uses: Some(2),
        expires_at: Some("2026-12-15T12:00:00Z".to_string()),
        revoked_at: None,
    };
    c.check(
        meet_invite_pending(Some(&fresh), now),
        "a fresh unused invite is pending",
    );
    let expired = MeetInvite {
        expires_at: Some("2026-12-13T12:00:00Z".to_string()),
        ..fresh.clone()
    };
    c.check(
        !meet_invite_pending(Some(&expired), now),
        "an expired invite is not pending",
    );
    let used = MeetInvite {
        uses: Some(2),
        ..fresh.clone()
    };
    c.check(
        !meet_invite_pending(Some(&used), now),
        "a fully-used invite is not pending",
    );
    let revoked = MeetInvite {
        uses: Some(0),
        max_uses: Some(2),
        expires_at: None,
        revoked_at: Some("2026-12-14T00:00:00Z".to_string()),
    };
    c.check(
        !meet_invite_pending(Some(&revoked), now),
        "a revoked invite is not pending",
    );
    let unlimited = MeetInvite {
        uses: Some(0),
        max_uses: None,
        expires_at: None,
        revoked_at: None,
    };
    c.check(
        meet_invite_pending(Some(&unlimited), now),
        "an unlimited invite is pending",
    );
    c.check(
        !meet_invite_pending(None, now),
        "a missing invite is not pending",
    );

    let invite = read_repo("botui/ui/suite/meet/modules/51_invite.js");
    c.check(
        invite.contains("/api/meet/conversations") && invite.contains("/invites"),
        "the dialog posts to the room-scoped invite API",
    );
    c.check(
        invite.contains("showCreatedInvite(link)") && invite.contains("hideModal('invite-modal')"),
        "success stores the returned link and closes the dialog",
    );
    c.contains(
        &invite,
        "setInviteStatus(error.message, true)",
        "a failed create keeps the dialog open with the server reason",
    );
    c.check(
        invite.contains("loadInvites(roomId)") && invite.contains("data-revoke"),
        "pending invites are loaded and can be revoked",
    );
    c.check(
        invite.contains("meetInvitePending") && invite.contains("revoked_at"),
        "the pending list filters on live/expired/used tokens",
    );

    let server = read_repo("botserver/crates/botmeet/src/handle_mute_all.rs");
    c.check(
        server.contains("ensure_invitable_room") && server.contains("create_invite"),
        "send_meeting_invites persists a real invite",
    );
    c.check(
        server.contains("created_payload") && !server.contains("\"status\": \"invites_sent\""),
        "the legacy endpoint returns the created invite, never the old stub payload",
    );

    let room_shapes = format!(
        "{}{}",
        read_repo("botserver/crates/botmeet/src/room_handlers.rs"),
        read_repo("botserver/crates/botmeet/src/configure.rs")
    );
    c.check(
        room_shapes.contains("ensure_invitable_room") && room_shapes.contains("accept_invite"),
        "shell-created meeting rooms get a conversation on first invite",
    );
    c.check(
        room_shapes.contains("revoke_invite") && room_shapes.contains("invites/:invite_id"),
        "the invite can be revoked through the room API",
    );

    c.finish();
}

