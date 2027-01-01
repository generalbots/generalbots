use super::*;

pub fn configure() -> Router<Arc<AppState>> {
    Router::new()
        .route(ApiUrls::VOICE_START, post(voice_start))
        .route(ApiUrls::VOICE_STOP, post(voice_stop))
        .route(ApiUrls::MEET_CREATE, post(create_meeting))
        .route(ApiUrls::MEET_ROOMS, get(list_rooms))
        // `ApiUrls` spells parameters with `{id}` (axum 0.8 syntax); on axum 0.7
        // these routes must use `:id` or they register as literal paths and 404.
        .route("/api/meet/rooms/:id", get(get_room))
        .route("/api/meet/rooms/:id/join", post(join_room))
        .route("/api/meet/rooms/:id/transcription", post(start_transcription))
        .route(
            "/api/meet/rooms/:id/polls",
            get(polls::list_polls).post(polls::create_poll),
        )
        .route(
            "/api/meet/rooms/:id/polls/:poll_id/vote",
            post(polls::vote_poll),
        )
        .route(
            "/api/meet/rooms/:id/messages",
            get(room_chat::list_messages),
        )
        // #3049 — these paths must use axum's `:param` syntax. `ApiUrls` spells
        // them with `{param}` (axum 0.8 syntax), so on axum 0.7 every recording
        // endpoint was registered as a literal path and answered 404.
        // The collection routes are room-scoped: `/api/meet/recordings/:id` is
        // already taken by the minutes surface, and a room scope also lets the
        // handler prove the recording belongs to that room.
        .route(
            "/api/meet/rooms/:id/recording/start",
            post(recording_routes::start_recording),
        )
        .route(
            "/api/meet/rooms/:id/recording/stop",
            post(recording_routes::stop_recording),
        )
        .route(
            "/api/meet/rooms/:id/recording/:recording_id/pause",
            post(recording_routes::pause_recording),
        )
        .route(
            "/api/meet/rooms/:id/recording/:recording_id/resume",
            post(recording_routes::resume_recording),
        )
        .route(
            "/api/meet/rooms/:id/recordings",
            get(recording_file_routes::list_recordings),
        )
        .route(
            "/api/meet/rooms/:id/recordings/:recording_id",
            get(recording_file_routes::get_recording)
                .delete(recording_file_routes::delete_recording),
        )
        .route(
            "/api/meet/rooms/:id/recordings/:recording_id/file",
            get(recording_file_routes::get_recording_file),
        )
        .route(
            "/api/meet/rooms/:id/recordings/:recording_id/upload",
            post(recording_file_routes::upload_recording).layer(
                axum::extract::DefaultBodyLimit::max(recording_file_routes::MAX_RECORDING_BYTES),
            ),
        )
        .route(
            "/api/meet/rooms/:id/recordings/:recording_id/transcribe",
            post(recording_transcript_routes::transcribe_recording),
        )
        .route(
            "/api/meet/rooms/:id/recordings/:recording_id/transcription",
            get(recording_transcript_routes::get_transcription),
        )
        .route(ApiUrls::MEET_TOKEN, post(get_meeting_token))
        .route(ApiUrls::MEET_INVITE, post(send_meeting_invites))
        .route(ApiUrls::WS_MEET, get(meeting_websocket))
        .route(
            ApiUrls::WS_MEET_SIGNALING,
            get(signaling::authenticated_signaling_websocket),
        )
        .route(ApiUrls::MEET_TURN_CREDENTIALS, get(turn_credentials))
        .route(ApiUrls::MEET_SCHEDULE, post(schedule_meeting_handler))
        .route(ApiUrls::MEET_DASHBOARD_STATS, get(dashboard_stats))
        .route(
            "/api/meet/dashboard/analytics",
            get(governance_handlers::analytics),
        )
        .route("/api/meet/rooms/:id/leave", post(leave_room))
        .route(ApiUrls::MEET_ROOMS_HTMX, get(list_rooms))
        .route(ApiUrls::MEET_PARTICIPANTS_HTMX, get(all_participants))
        .route(ApiUrls::MEET_RECENT_HTMX, get(recent_meetings))
        .route(ApiUrls::MEET_SCHEDULED_HTMX, get(scheduled_meetings))
        .route(ApiUrls::MEET_DASHBOARD_LIST_HTMX, get(list_meetings_htmx))
        .merge(minutes::handlers::minutes_routes())
        .route("/api/meet/join", post(handle_meet_join_htmx))
        .route("/api/meet/mute-all", post(handle_mute_all))
        .route(
            "/api/meet/mentions",
            get(conversation_message_handlers::list_mentions),
        )
        .route(
            "/api/meet/mentions/:id/read",
            post(conversation_message_handlers::read_mention),
        )
        // #2996 — aggregate notification aliases. The suite notifications
        // panel and API probes use `/api/meet/notifications`; both paths share
        // the caller-scoped handlers above, so the recipient filter is
        // identical and no room list can leak into another user's feed.
        .route(
            "/api/meet/notifications",
            get(conversation_message_handlers::list_mentions),
        )
        .route(
            "/api/meet/notifications/:id/read",
            post(conversation_message_handlers::read_mention),
        )
        .route("/api/voice/toggle", post(handle_voice_toggle))
        .merge(trunks::trunks_routes())
        .merge(conversation_routes())
}

/// Room-scoped messaging routes (#3149).
///
/// Registered twice: `/conversations/*` keeps the legacy API working, and
/// `/api/meet/conversations/*` is the prefix the suite UI reaches through the
/// botui `/api` proxy. It deliberately avoids `/api/conversations`, which
/// another crate owns.
fn conversation_routes() -> Router<Arc<AppState>> {
    use conversation_attention_handlers as attention;
    use conversation_message_handlers as messages;

    let mut router: Router<Arc<AppState>> = Router::new();
    for base in ["/conversations", "/api/meet/conversations"] {
        router = router
            .route(base, get(messages::list_conversations))
            .route(
                &format!("{base}/create"),
                post(conversations::create_conversation),
            )
            // #3147 — discovery, room detail, roles, invites, settings, audit.
            // The legacy `messages::discover_rooms` handler was registered on
            // the same path in the merge that introduced the room handlers;
            // axum panics at boot on a duplicate method route, so only the
            // room handler is registered.
            .route(
                &format!("{base}/discover"),
                get(room_handlers::discover_rooms),
            )
            .route(
                &format!("{base}/invites/accept"),
                post(room_handlers::redeem_invite),
            )
            .route(
                &format!("{base}/invites/:token/accept"),
                post(room_handlers::accept_invite),
            )
            .route(
                &format!("{base}/:id"),
                get(room_handlers::get_room).delete(room_handlers::delete_room),
            )
            .route(
                &format!("{base}/:id/settings"),
                get(room_handlers::get_room)
                    .patch(room_handlers::update_settings)
                    .post(room_handlers::update_settings),
            )
            .route(
                &format!("{base}/:id/join-request"),
                post(room_handlers::request_join),
            )
            .route(
                &format!("{base}/:id/join-requests"),
                get(room_handlers::list_join_requests).post(room_handlers::request_join),
            )
            .route(
                &format!("{base}/:id/join-requests/:request_id/:decision"),
                post(room_handlers::decide_join_request),
            )
            .route(
                &format!("{base}/:id/members/:user_id/role"),
                post(room_handlers::set_member_role),
            )
            .route(
                &format!("{base}/:id/members/:user_id"),
                axum::routing::delete(room_handlers::remove_member),
            )
            .route(
                &format!("{base}/:id/ownership"),
                post(room_handlers::transfer_ownership),
            )
            .route(
                &format!("{base}/:id/archive"),
                post(room_handlers::archive_room),
            )
            .route(
                &format!("{base}/:id/invites"),
                get(room_handlers::list_invites).post(room_handlers::create_invite),
            )
            .route(
                &format!("{base}/:id/invites/:invite_id"),
                axum::routing::delete(room_handlers::revoke_invite),
            )
            .route(&format!("{base}/:id/audit"), get(room_handlers::list_audit))
            // #3148 — channels inside a room.
            .route(
                &format!("{base}/:id/channels"),
                get(channel_handlers::list_channels).post(channel_handlers::create_channel),
            )
            .route(
                &format!("{base}/:id/channels/reorder"),
                post(channel_handlers::reorder_channels),
            )
            .route(
                &format!("{base}/:id/channels/:channel_id"),
                post(channel_handlers::update_channel),
            )
            .route(
                &format!("{base}/:id/channels/:channel_id/archive"),
                post(channel_handlers::archive_channel),
            )
            .route(
                &format!("{base}/:id/channels/:channel_id/members"),
                get(channel_handlers::list_channel_members)
                    .post(channel_handlers::add_channel_member),
            )
            .route(
                &format!("{base}/:id/channels/:channel_id/members/:user_id"),
                axum::routing::delete(channel_handlers::remove_channel_member),
            )
            .route(
                &format!("{base}/:id/channels/:channel_id/read"),
                get(channel_handlers::read_state).post(channel_handlers::mark_read),
            )
            .route(
                &format!("{base}/:id/channels/:channel_id/pins"),
                get(channel_handlers::list_channel_pins),
            )
            .route(
                &format!("{base}/:id/pins"),
                get(channel_handlers::list_pins),
            )
            // #3152 — moderation, guest/retention policy, purge, export and bots.
            .route(
                &format!("{base}/:id/moderate/:user_id"),
                post(governance_handlers::moderate_member),
            )
            .route(
                &format!("{base}/:id/reports"),
                get(governance_handlers::list_reports).post(governance_handlers::create_report),
            )
            .route(
                &format!("{base}/:id/policy"),
                get(governance_handlers::get_policy).post(governance_handlers::update_policy),
            )
            .route(
                &format!("{base}/:id/purge"),
                post(governance_handlers::purge),
            )
            .route(
                &format!("{base}/:id/export"),
                get(governance_handlers::export_room),
            )
            .route(
                &format!("{base}/:id/bots"),
                post(governance_handlers::create_bot),
            )
            .route(
                &format!("{base}/:id/bot/channels"),
                get(governance_handlers::bot_channels),
            )
            .route(
                &format!("{base}/:id/bot/channels/:channel_id/messages"),
                get(governance_handlers::bot_messages).post(governance_handlers::bot_post),
            )
            .route(
                &format!("{base}/:id/join"),
                post(conversations::join_conversation),
            )
            .route(
                &format!("{base}/:id/leave"),
                post(conversations::leave_conversation),
            )
            .route(
                &format!("{base}/:id/members"),
                get(conversations::get_conversation_members).post(room_handlers::add_member),
            )
            .route(
                &format!("{base}/:id/posting-policy"),
                get(messages::get_posting_policy).put(messages::set_posting_policy),
            )
            .route(
                &format!("{base}/:id/messages"),
                get(messages::get_messages).post(messages::send_message),
            )
            .route(
                &format!("{base}/:id/messages/send"),
                post(messages::send_message),
            )
            .route(
                &format!("{base}/:id/messages/:message_id/edit"),
                post(messages::edit_message),
            )
            .route(
                &format!("{base}/:id/messages/:message_id/delete"),
                post(messages::delete_message),
            )
            .route(
                &format!("{base}/:id/messages/:message_id/moderate-delete"),
                post(messages::moderate_delete_message),
            )
            .route(
                &format!("{base}/:id/messages/:message_id/react"),
                post(messages::react_to_message),
            )
            .route(
                &format!("{base}/:id/messages/:message_id/pin"),
                post(messages::pin_message),
            )
            .route(
                &format!("{base}/:id/messages/:message_id/attachments"),
                post(messages::attach_files),
            )
            .route(
                &format!("{base}/:id/search"),
                get(messages::search_messages),
            )
            .route(
                &format!("{base}/:id/messages/search"),
                get(messages::search_messages),
            )
            .route(&format!("{base}/:id/threads"), get(messages::list_threads))
            .route(
                &format!("{base}/:id/threads/:root_id/follow"),
                post(messages::follow_thread),
            )
            .route(
                &format!("{base}/:id/read"),
                get(attention::get_read_state).post(messages::mark_read),
            )
            .route(
                &format!("{base}/:id/presence"),
                get(attention::list_presence)
                    .post(attention::heartbeat)
                    .delete(attention::go_offline),
            )
            .route(
                &format!("{base}/:id/notifications"),
                get(attention::list_room_notifications),
            )
            .route(
                &format!("{base}/:id/notifications/:notification_id/read"),
                post(attention::read_room_notification),
            )
            .route(
                &format!("{base}/:id/notification-preference"),
                get(attention::get_preference)
                    .put(attention::set_preference)
                    .post(attention::set_preference),
            )
            .route(
                &format!("{base}/:id/calls"),
                get(call_room::routes::history),
            )
            .route(
                &format!("{base}/:id/calls/active"),
                get(call_room::routes::active),
            )
            .route(
                &format!("{base}/:id/calls/start"),
                post(call_room::routes::start),
            )
            .route(
                &format!("{base}/:id/calls/join"),
                post(call_room::routes::join_active),
            )
            .route(
                &format!("{base}/:id/calls/leave"),
                post(call_room::routes::leave_active),
            )
            .route(
                &format!("{base}/:id/calls/end"),
                post(call_room::routes::end_active),
            )
            .route(
                &format!("{base}/:id/calls/:call_id/join"),
                post(call_room::routes::join),
            )
            .route(
                &format!("{base}/:id/calls/:call_id/leave"),
                post(call_room::routes::leave),
            )
            .route(
                &format!("{base}/:id/calls/:call_id/end"),
                post(call_room::routes::end),
            )
            .route(
                &format!("{base}/:id/calls/:call_id/link"),
                post(call_room::routes::issue_link),
            )
            .route(
                &format!("{base}/:id/calls/:call_id/waiting"),
                get(call_room::routes::list_waiting),
            )
            .route(
                &format!("{base}/:id/calls/:call_id/waiting/:request_id/:decision"),
                post(call_room::routes::decide),
            )
            .route(
                &format!("{base}/:id/calls/:call_id/recording"),
                get(call_room::routes_recording::state_of),
            )
            .route(
                &format!("{base}/:id/calls/:call_id/recording/start"),
                post(call_room::routes_recording::start),
            )
            .route(
                &format!("{base}/:id/calls/:call_id/recording/stop"),
                post(call_room::routes_recording::stop),
            )
            .route(
                &format!("{base}/:id/calls/:call_id/recording/transcript"),
                post(call_room::routes_recording::transcript),
            )
            .route(
                &format!("{base}/:id/calls/mute"),
                post(conversations::mute_call),
            )
            .route(
                &format!("{base}/:id/calls/unmute"),
                post(conversations::unmute_call),
            )
            .route(
                &format!("{base}/:id/screen/share"),
                post(conversations::start_screen_share),
            )
            .route(
                &format!("{base}/:id/screen/stop"),
                post(conversations::stop_screen_share),
            )
            .route(
                &format!("{base}/:id/recording/start"),
                post(call_room::routes_recording::start_active),
            )
            .route(
                &format!("{base}/:id/recording/stop"),
                post(call_room::routes_recording::stop_active),
            )
            .route(
                &format!("{base}/:id/whiteboard/create"),
                post(conversations::create_whiteboard),
            )
            .route(
                &format!("{base}/:id/whiteboard/collaborate"),
                post(conversations::collaborate_whiteboard),
            );
    }
    router
}
