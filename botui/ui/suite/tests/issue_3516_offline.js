#!/usr/bin/env node
"use strict";

/*
 * #3516 — offline contract for the social inline composer.
 *
 * The composer must:
 *   1. keep one independent draft + audience per community;
 *   2. show destination, audience and a compact preview before publishing;
 *   3. publish only through an explicit action with one POST per attempt;
 *   4. preserve text and scroll position when publishing fails;
 *   5. report attachments as unsupported instead of faking an upload;
 *   6. hand a reviewed selection to Chat through the shared entity-chat panel;
 *   7. never send, submit or execute the Chat revision by itself.
 *
 * Run: node botui/ui/suite/tests/issue_3516_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../../../..");
const INLINE = "botui/ui/suite/social/social-inline.js";
const SOCIAL = "botui/ui/suite/social/social.js";
const HTML = "botui/ui/suite/social/social.html";
const CSS = "botui/ui/suite/social/social-composer.css";
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

function read(file) {
    return fs.readFileSync(path.join(ROOT, file), "utf8");
}

const inline = read(INLINE);
const social = read(SOCIAL);
const html = read(HTML);
const css = read(CSS);

assert(html.includes('id="socialInlineComposer"'), "the feed carries the inline composer host");
assert(html.includes('/suite/social/social-inline.js'), "the inline composer script is loaded");
assert(!html.includes('id="socialAssistant"'), "no always-open assistant panel is left in the page");
assert(social.includes("window.GBSocialInline.mount(host)"), "social.js mounts the inline composer");
assert(!social.includes("__socialAssistant"), "the old always-open assistant mount is gone");

assert(inline.includes("DRAFT_PREFIX + (id || \"organization\")"), "drafts are keyed by destination");
assert(inline.includes("JSON.stringify(draft)"), "the draft stores more than plain text");
assert(/text:\s*content\.value/.test(inline), "the draft stores the current text");
assert(inline.includes('audience = audienceSelect.value || "community"'), "the draft stores the audience");
assert(inline.includes("setAudience(saved.audience)"), "the audience is restored with the draft");
assert(inline.includes("saveCurrent()"), "switching saves the outgoing draft");

assert(inline.includes('body.set("visibility"'), "publish sends the chosen audience");
assert(inline.includes('body.set("community_id"'), "publish sends the chosen destination");
assert(inline.includes('readDraft(destination).revision !== sent.revision'), "a successful publish checks the stored revision");
assert(inline.includes('storeSet(draftKey(destination), "")'), "a successful publish clears only its destination");
assert(inline.includes("window.scrollTo(0, scrollTop)"), "a publish restores the reader scroll position");
assert(inline.includes("Could not publish. Your text is still here."), "a failed publish keeps the text");
assert(inline.includes("if (busy) return"), "a second click cannot post twice");
assert(inline.includes("publish.disabled = busy || !loaded || !allowed"), "posting permission and destination load gate the button");
assert(inline.includes("can_post === false"), "a removed posting permission disables publishing");

assert(inline.includes("social-attach-unavailable"), "attachments are reported as unsupported");
assert(inline.includes('id="socialInlineAttach" disabled'), "the attach button is disabled rather than faked");
assert(!/\balert\(|\bconfirm\(|\bprompt\(/.test(inline), "no blocking browser dialog is used");
assert(inline.includes("social-inline-preview-audience"), "the preview shows the audience");
assert(inline.includes("social-inline-preview-community"), "the preview shows the destination");

assert(inline.includes("GBEntityChat.attach"), "the contextual chat uses the shared handoff panel");
assert(inline.includes("selectedText()"), "the handoff reads the reviewed selection");
assert(inline.includes("value.slice(start, end)"), "only the selection becomes the chat context");
assert(inline.includes("recheck: recheckPosting"), "access is rechecked when resolving the reference");
assert(inline.includes("social-refine-private"), "the panel explains that the revision is private");
assert(inline.includes('aria-controls="socialInlineAssist"'), "the refine action is programmatically tied to its panel");
assert(inline.includes("event.ctrlKey || event.metaKey"), "publish has a keyboard equivalent");
assert(inline.includes('event.key === "Escape"'), "Escape closes the chat panel and restores focus");
assert(inline.includes("content.focus()"), "focus returns to the editor after the panel closes");
assert(!/requestSubmit|\.submit\(/.test(inline), "the handoff never submits a form");
assert(!inline.includes("/api/email/send"), "the handoff never sends a message");

assert(inline.includes('data-i18n="social-refine"'), "the refine action has a localized label");
assert(inline.includes('data-i18n="social-publish"'), "the publish action keeps its icon and localized label");
assert(css.includes(".social-inline-refine"), "the refine action is styled with identity tokens");
assert(css.includes(".social-inline-assist .gb-entity-chat-panel"), "the shared panel is embedded inline");
assert(css.includes("@media (max-width:520px)"), "the composer has a narrow layout");
assert(css.includes("@media (pointer:coarse)"), "touch gets a non-drag textarea alternative");
assert(css.includes("prefers-reduced-motion"), "reduced motion is respected");
const cssRules = css.replace(/\/\*[\s\S]*?\*\//g, "");
assert(!/#[0-9a-fA-F]{3,8}\b/.test(cssRules), "the composer colors come from identity tokens");

for (const locale of LOCALES) {
    const catalog = read(`botlib/locales/${locale}/suite-social.ftl`);
    for (const key of [
        "social-refine",
        "social-refine-hint",
        "social-refine-empty",
        "social-refine-context",
        "social-refine-private",
        "social-publish-hint",
    ]) {
        assert(catalog.includes(`${key} =`), `${locale} carries ${key}`);
    }
    const extra = read(`botlib/locales/${locale}/suite-apps-extra.ftl`);
    for (const key of [
        "social-inline-title",
        "social-destination",
        "social-audience",
        "social-draft-restored",
        "social-publish-denied",
        "social-publish-failed",
        "social-preview",
    ]) {
        assert(extra.includes(`${key} =`), `${locale} carries ${key}`);
    }
}

console.log("issue_3516_offline: all checks passed");
