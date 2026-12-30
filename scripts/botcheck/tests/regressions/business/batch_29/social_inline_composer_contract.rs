use super::common::*;

#[test]
fn issue_3516_social_inline_composer_contract() {
    let inline = read("botui/ui/suite/social/social-inline.js");
    let social = read("botui/ui/suite/social/social.js");
    let html = read("botui/ui/suite/social/social.html");
    let css = read("botui/ui/suite/social/social-composer.css");

    check(
        html.contains(r#"id="socialInlineComposer""#),
        "the feed carries the inline composer host",
    );
    check(
        html.contains("/suite/social/social-inline.js"),
        "the inline composer script is loaded",
    );
    check(
        !html.contains(r#"id="socialAssistant""#),
        "no always-open assistant panel is left in the page",
    );
    check(
        social.contains("window.GBSocialInline.mount(host)"),
        "social.js mounts the inline composer",
    );
    check(
        !social.contains("__socialAssistant"),
        "the old always-open assistant mount is gone",
    );

    check(
        inline.contains(r#"DRAFT_PREFIX + (id || "organization")"#),
        "drafts are keyed by destination",
    );
    check(
        inline.contains("JSON.stringify(draft)"),
        "the draft stores more than plain text",
    );
    check(
        regex_match(r"text:\s*content\.value", &inline),
        "the draft stores the current text",
    );
    check(
        inline.contains(r#"audience = audienceSelect.value || "community""#),
        "the draft stores the audience",
    );
    check(
        inline.contains("setAudience(saved.audience)"),
        "the audience is restored with the draft",
    );
    check(
        inline.contains("saveCurrent()"),
        "switching saves the outgoing draft",
    );

    check(
        inline.contains(r#"body.set("visibility""#),
        "publish sends the chosen audience",
    );
    check(
        inline.contains(r#"body.set("community_id""#),
        "publish sends the chosen destination",
    );
    check(
        inline.contains("readDraft(destination).revision !== sent.revision"),
        "a successful publish checks the stored revision",
    );
    check(
        inline.contains(r#"storeSet(draftKey(destination), "")"#),
        "a successful publish clears only its destination",
    );
    check(
        inline.contains("window.scrollTo(0, scrollTop)"),
        "a publish restores the reader scroll position",
    );
    check(
        inline.contains("Could not publish. Your text is still here."),
        "a failed publish keeps the text",
    );
    check(
        inline.contains("if (busy) return"),
        "a second click cannot post twice",
    );
    check(
        inline.contains("publish.disabled = busy || !loaded || !allowed"),
        "posting permission and destination load gate the button",
    );
    check(
        inline.contains("can_post === false"),
        "a removed posting permission disables publishing",
    );

    check(
        inline.contains("social-attach-unavailable"),
        "attachments are reported as unsupported",
    );
    check(
        inline.contains(r#"id="socialInlineAttach" disabled"#),
        "the attach button is disabled rather than faked",
    );
    check(
        !regex_match(r"\balert\(|\bconfirm\(|\bprompt\(", &inline),
        "no blocking browser dialog is used",
    );
    check(
        inline.contains("social-inline-preview-audience"),
        "the preview shows the audience",
    );
    check(
        inline.contains("social-inline-preview-community"),
        "the preview shows the destination",
    );

    check(
        inline.contains("GBEntityChat.attach"),
        "the contextual chat uses the shared handoff panel",
    );
    check(
        inline.contains("selectedText()"),
        "the handoff reads the reviewed selection",
    );
    check(
        inline.contains("value.slice(start, end)"),
        "only the selection becomes the chat context",
    );
    check(
        inline.contains("recheck: recheckPosting"),
        "access is rechecked when resolving the reference",
    );
    check(
        inline.contains("social-refine-private"),
        "the panel explains that the revision is private",
    );
    check(
        inline.contains(r#"aria-controls="socialInlineAssist""#),
        "the refine action is programmatically tied to its panel",
    );
    check(
        inline.contains("event.ctrlKey || event.metaKey"),
        "publish has a keyboard equivalent",
    );
    check(
        inline.contains(r#"event.key === "Escape""#),
        "Escape closes the chat panel and restores focus",
    );
    check(
        inline.contains("content.focus()"),
        "focus returns to the editor after the panel closes",
    );
    check(
        !regex_match(r"requestSubmit|\.submit\(", &inline),
        "the handoff never submits a form",
    );
    check(
        !inline.contains("/api/email/send"),
        "the handoff never sends a message",
    );

    check(
        inline.contains(r#"data-i18n="social-refine""#),
        "the refine action has a localized label",
    );
    check(
        inline.contains(r#"data-i18n="social-publish""#),
        "the publish action keeps its icon and localized label",
    );
    check(
        css.contains(".social-inline-refine"),
        "the refine action is styled with identity tokens",
    );
    check(
        css.contains(".social-inline-assist .gb-entity-chat-panel"),
        "the shared panel is embedded inline",
    );
    check(
        css.contains("@media (max-width:520px)"),
        "the composer has a narrow layout",
    );
    check(
        css.contains("@media (pointer:coarse)"),
        "touch gets a non-drag textarea alternative",
    );
    check(
        css.contains("prefers-reduced-motion"),
        "reduced motion is respected",
    );
    let css_rules = regex_replace_all(r"(?s)/\*.*?\*/", &css, "");
    check(
        !regex_match(r"#[0-9a-fA-F]{3,8}\b", &css_rules),
        "the composer colors come from identity tokens",
    );

    let locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
    let suite_social_keys = [
        "social-refine",
        "social-refine-hint",
        "social-refine-empty",
        "social-refine-context",
        "social-refine-private",
        "social-publish-hint",
    ];
    let suite_extra_keys = [
        "social-inline-title",
        "social-destination",
        "social-audience",
        "social-draft-restored",
        "social-publish-denied",
        "social-publish-failed",
        "social-preview",
    ];
    for locale in locales {
        let catalog = read(&format!("botlib/locales/{locale}/suite-social.ftl"));
        for key in suite_social_keys {
            check(
                catalog.contains(&format!("{key} =")),
                &format!("{locale} carries {key}"),
            );
        }
        let extra = read(&format!("botlib/locales/{locale}/suite-apps-extra.ftl"));
        for key in suite_extra_keys {
            check(
                extra.contains(&format!("{key} =")),
                &format!("{locale} carries {key}"),
            );
        }
    }
}
