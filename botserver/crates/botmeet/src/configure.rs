use super::*;

pub fn configure() -> Router<Arc<AppState>> {
    Router::new()
        .route(ApiUrls::VOICE_START, post(voice_start))
        .route(ApiUrls::VOICE_STOP, post(voice_stop))
        .route(ApiUrls::MEET_CREATE, post(create_meeting))
        .route(ApiUrls::MEET_ROOMS, get(list_rooms))
        .route(ApiUrls::MEET_ROOM_BY_ID, get(get_room))
        .route(ApiUrls::MEET_JOIN, post(join_room))
        .route(ApiUrls::MEET_TRANSCRIPTION, post(start_transcription))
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
        .route(ApiUrls::MEET_LEAVE, post(leave_room))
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
                get(conversations::get_conversation_members),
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
                &format!("{base}/:id/calls/start"),
                post(conversations::start_call),
            )
            .route(
                &format!("{base}/:id/calls/join"),
                post(conversations::join_call),
            )
            .route(
                &format!("{base}/:id/calls/leave"),
                post(conversations::leave_call),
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
                post(conversations::start_recording),
            )
            .route(
                &format!("{base}/:id/recording/stop"),
                post(conversations::stop_recording),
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
