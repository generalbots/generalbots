use serde_json::Value;

use super::common::{check, regex_match, suite_file};
use super::social_feed_model::SocialApp;

const GAP_SCHEDULED_QUEUE: &str = "scheduled queue: social.html only carries \
input[name=scheduled_at] inside #newPostModal, social.js schedulePost() only focuses it, \
and CreatePostForm drops the field. No scheduled-post list or /api/social/*scheduled* \
request exists in the shipped Social UI.";

fn draft_json(app: &SocialApp, key: &str) -> Value {
    app.store
        .get(key)
        .and_then(|raw| serde_json::from_str::<Value>(raw).ok())
        .unwrap_or(Value::Null)
}

#[test]
fn issue_3464_social_source_contracts() {
    let html = suite_file("social/social.html");
    let inline = suite_file("social/social-inline.js");
    let social = suite_file("social/social.js");
    let entity_chat = suite_file("js/entity-chat.js");

    check(
        html.contains(r#"id="socialInlineComposer""#),
        "social.html mounts the inline composer host",
    );
    check(
        inline.contains("Write in this community")
            && inline.contains("What is on your mind?")
            && inline.contains("Attachments are not supported by this server.")
            && inline.contains("Publish (Ctrl+Enter)"),
        "the shipped inline composer carries the title, placeholder, attachment note and publish hint",
    );
    check(
        inline.contains("/api/social/my-communities")
            && inline.contains("/api/social/posts")
            && inline.contains("gb-social-draft:")
            && inline.contains("Could not publish. Your text is still here."),
        "the composer ships community loading, per-community drafts and explicit publishing",
    );
    check(
        inline.contains("Chat keeps this revision private. Nothing is posted until you publish.")
            && inline.contains("Help refine this post")
            && inline.contains("Post draft for {community} ({audience}): {excerpt}"),
        "the composer keeps the private Chat handoff contract",
    );
    check(
        entity_chat.contains("entity-chat-context-chip")
            && entity_chat.contains("Context: {context}")
            && entity_chat.contains("Added to Chat as a draft. Nothing is sent from here."),
        "entity-chat renders the context chip, context line and unsent-draft status",
    );
    check(
        html.contains(r#"id="newPostModal""#)
            && html.contains(r#"name="scheduled_at""#)
            && html.contains(r#"type="datetime-local""#)
            && html.contains(r#"title="Schedule for later""#)
            && html.contains(r#"class="schedule-input""#),
        "social.html carries the scheduled_at datetime field in #newPostModal",
    );
    check(
        social.contains("function schedulePost()")
            && social.contains("sched.focus()")
            && social.contains("Pick a date and time to schedule your post")
            && social.contains("function showNewPostModal()")
            && social.contains("function closeNewPostModal()"),
        "social.js focuses the schedule field and opens/closes the modal",
    );
    check(
        social.contains(".post-textarea") && html.contains(r#"id="newPostForm""#),
        "the modal focuses the post textarea and resets the form",
    );
    check(
        !regex_match(r#"/api/social/[^"']*scheduled"#, &format!("{html}{inline}{social}")),
        GAP_SCHEDULED_QUEUE,
    );
}

#[test]
fn issue_3464_social_composer_drafts_handoff_and_publish() {
    let mut app = SocialApp::boot();

    // ── composer boot ───────────────────────────────────────────────────────
    check(
        app.composer_mounted,
        "social: social.js mounts the shipped inline composer into #socialInlineComposer",
    );
    check(
        app.composer_title == "Write in this community",
        "social: the composer names its destination context",
    );
    check(
        app.community_select.options.len() == 2 && app.community_select.value == "c-1",
        "social: the destination select is filled from /api/social/my-communities",
    );
    check(
        app.community_select.texts() == "General|Design",
        "social: the destination select renders both shipped communities",
    );
    check(
        app.audience_select.options.len() == 3
            && app.audience_select.texts() == "Community only|Organization|Public",
        "social: the audience select carries the three shipped scopes",
    );
    check(
        app.maxlength == "4000" && app.placeholder == "What is on your mind?",
        "social: the editor carries the 4000-char limit and the localized placeholder",
    );
    check(
        app.attach_disabled
            && app
                .attach_note
                .contains("Attachments are not supported by this server."),
        "social: attachments are reported as unsupported instead of faked",
    );
    check(
        app.count_text == "0 / 4000",
        "social: the character counter starts at zero",
    );
    check(
        app.preview_hidden && app.refine_disabled,
        "social: an empty draft keeps the preview and refine action idle",
    );
    check(
        !app.publish_disabled && app.publish_title == "Publish (Ctrl+Enter)",
        "social: the loaded destination enables explicit publishing",
    );
    check(
        app.draft_state == "No draft yet",
        "social: a fresh community reports that it has no draft",
    );

    // ── per-community drafts ────────────────────────────────────────────────
    app.content_value = "Draft one".into();
    let draft_one_len = app.content_value.chars().count();
    app.selection_start = draft_one_len;
    app.selection_end = draft_one_len;
    app.dispatch_input();
    check(
        draft_json(&app, "gb-social-draft:c-1")["text"] == "Draft one",
        "social: typing saves the draft for the selected community",
    );
    check(
        app.draft_state == "Saved locally",
        "social: the composer reports the local save",
    );
    check(
        !app.preview_hidden
            && app.preview_body.contains("Draft one")
            && app.preview_body.contains("General"),
        "social: the preview shows the destination and the draft",
    );

    app.community_select.value = "c-2".into();
    app.dispatch_community_change();
    check(
        app.content_value.is_empty() && app.draft_state == "No draft yet",
        "social: switching community loads that community's independent draft",
    );
    app.content_value = "Draft two".into();
    app.dispatch_input();
    app.community_select.value = "c-1".into();
    app.dispatch_community_change();
    check(
        app.content_value == "Draft one" && app.draft_state == "Draft restored",
        "social: switching back restores the first community's draft",
    );

    app.audience_select.set_index(2);
    app.dispatch_audience_change();
    check(
        app.audience_select.value == "public"
            && draft_json(&app, "gb-social-draft:c-1")["audience"] == "public",
        "social: an audience change is saved with the draft",
    );
    check(
        app.preview_body.contains("Public"),
        "social: the preview follows the selected audience",
    );
    app.audience_select.set_index(0);
    app.dispatch_audience_change();

    // ── the shipped scheduling affordance ───────────────────────────────────
    check(
        app.schedule_name == "scheduled_at"
            && app.schedule_type == "datetime-local"
            && app.schedule_title == "Schedule for later",
        "social: #newPostModal carries the scheduled_at datetime field and label",
    );
    app.show_new_post_modal();
    check(
        app.modal_active && app.active_element == "post-textarea",
        "social: New Post opens the modal and focuses the post textarea",
    );
    app.modal_textarea = "Modal draft".into();
    app.schedule_post();
    check(
        app.active_element == "schedule-input",
        "social: schedulePost() focuses the scheduled_at field",
    );
    check(
        app.alerts.iter().any(|(name, message)| {
            name == "Social" && message == "Pick a date and time to schedule your post"
        }),
        "social: schedulePost() explains the scheduling step",
    );
    app.schedule_value = "2026-12-15T10:00".into();
    app.schedule_post();
    check(
        app.schedule_value == "2026-12-15T10:00",
        "social: a chosen schedule stays in the field",
    );
    app.close_new_post_modal();
    check(
        !app.modal_active && app.modal_textarea.is_empty(),
        "social: closing New Post dismisses the modal and resets the form",
    );
    check(!GAP_SCHEDULED_QUEUE.is_empty(), "scheduled queue gap documented");

    // ── Chat handoff: selected draft, never sent ────────────────────────────
    app.content_value = "First sentence. Second sentence.".into();
    let selected = "Second sentence.";
    let start = app.content_value.find(selected).unwrap_or(0);
    app.selection_start = start;
    app.selection_end = start + selected.len();
    app.dispatch_input();
    let posts_before_handoff = app.post_attempts;
    let communities_before_handoff = app.community_calls;
    let drafts_before_handoff = app.chat_input.clone();

    app.refine_click();
    check(
        app.assist_visible && app.refine_expanded == "true",
        "social: Help refine opens the shared Chat panel",
    );
    check(
        app.status
            .contains("Chat keeps this revision private. Nothing is posted until you publish."),
        "social: the panel says the revision is private and nothing is posted",
    );
    check(
        app.assist_question == "Help refine this post",
        "social: the handoff panel seeds the reviewed question",
    );
    check(
        app.assist_chip.contains("Second sentence."),
        "social: the context chip names the selected post draft",
    );
    check(
        app.post_attempts == posts_before_handoff,
        "social: opening the Chat handoff posts nothing",
    );
    check(
        !app.assist_ask_disabled,
        "social: the handoff offers an enabled Ask in Chat action",
    );

    app.ask_click();
    check(
        app.community_calls == communities_before_handoff + 1,
        "social: asking rechecks posting permission exactly once",
    );
    check(
        app.chat_input
            .starts_with(&format!("{drafts_before_handoff}\n")),
        "social: the existing Chat draft is kept above the new context",
    );
    check(
        app.chat_input.contains(
            "Context: Post draft for General (Community only): Second sentence.",
        ),
        "social: Chat receives the selected post context",
    );
    check(
        !app.chat_input.contains("First sentence."),
        "social: only the selected draft text is handed over",
    );
    check(
        app.chat_mentions.len() == 1
            && app.chat_mentions[0].0.as_str() == "app"
            && app.chat_mentions[0].1.as_str() == "social",
        "social: the handoff registers one app/social mention",
    );
    check(
        app.content_value == "First sentence. Second sentence.",
        "social: the handoff leaves the post draft untouched",
    );
    check(
        app.send_calls == 0 && app.post_attempts == posts_before_handoff,
        "social: the handoff never sends or publishes on its own",
    );
    check(
        app.assist_status == "Added to Chat as a draft. Nothing is sent from here.",
        "social: the panel confirms the draft handoff without sending",
    );

    // ── failed publish, then one successful retry ───────────────────────────
    let post_text = "Release note: shipped.";
    app.content_value = post_text.into();
    app.selection_start = post_text.len();
    app.selection_end = post_text.len();
    app.dispatch_input();
    app.fail_posts = 1;
    let feed_before = app.feed_calls;
    let attempts_before = app.post_attempts;

    app.begin_publish();
    app.begin_publish();
    app.settle_publish();
    check(
        app.post_attempts == attempts_before + 1,
        "social: a double click during a failed publish sends exactly one POST",
    );
    check(
        app.status == "Could not publish. Your text is still here.",
        "social: a failed publish shows the explicit error",
    );
    check(
        app.status != "Published.",
        "social: a failed publish never reports false success",
    );
    check(
        app.content_value == post_text,
        "social: a failed publish keeps the text in the editor",
    );
    check(
        draft_json(&app, "gb-social-draft:c-1")["text"] == post_text,
        "social: a failed publish keeps the local draft",
    );
    check(
        app.posts.is_empty() && app.feed_calls == feed_before,
        "social: a failed publish creates no post and refreshes no feed",
    );
    check(
        !app.publish_disabled,
        "social: a failed publish re-enables the retry action",
    );

    app.fail_posts = 0;
    let retry_attempts = app.post_attempts;
    app.begin_publish();
    app.begin_publish();
    app.settle_publish();
    check(
        app.post_attempts == retry_attempts + 1,
        "social: retrying sends exactly one more POST",
    );
    check(
        app.posts.len() == 1 && app.posts[0].content == post_text,
        "social: the retry creates exactly one post, without a duplicate",
    );
    check(
        app.posts[0].visibility == "community" && app.posts[0].community_id == "c-1",
        "social: the post carries the selected audience and destination",
    );
    check(
        app.status == "Published.",
        "social: a successful retry reports Published.",
    );
    check(
        app.content_value.is_empty() && !app.store.contains_key("gb-social-draft:c-1"),
        "social: a successful publish clears the editor and only that draft",
    );
    check(
        app.feed_calls == feed_before + 1,
        "social: a successful publish refreshes the feed exactly once",
    );
    check(
        app.feed_posts_rendered == 1 && app.feed_content_text.contains(post_text),
        "social: the refreshed feed shows the new post once",
    );
}
