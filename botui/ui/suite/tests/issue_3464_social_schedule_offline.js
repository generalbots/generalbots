#!/usr/bin/env node
"use strict";

/*
 * #3464 — offline runtime checks for Social: composer, scheduling affordance,
 * failed publish/retry and the Chat handoff. The shipped social.html is parsed
 * into botui/tests/lib/mini_dom.js and the real social-inline.js, social.js and
 * js/entity-chat.js run in a vm sandbox against a fake social service.
 *
 * Gap: Social ships no scheduled-post queue. social.html only carries
 * input[name=scheduled_at] in #newPostModal, social.js schedulePost() just
 * focuses it, and CreatePostForm (botsocial/src/comment.rs:67) drops the field.
 *
 * Run: node botui/ui/suite/tests/issue_3464_social_schedule_offline.js
 */
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument, MiniNode } = require("../../../tests/lib/mini_dom.js");

const SUITE = path.resolve(__dirname, "..");
let passed = 0;
let failed = 0;
const gaps = [];
function check(condition, label) {
  if (condition) { passed += 1; return; }
  failed += 1;
  console.log("FAIL: " + label);
}
function read(rel) {
  return fs.readFileSync(path.join(SUITE, rel), "utf8");
}
function pageHtml(rel) {
  return read(rel).replace(/<script[\s\S]*?<\/script>/g, "");
}
function run(context, source, filename) {
  vm.runInContext(source, context, { filename });
}
async function settle(rounds = 12) {
  for (let i = 0; i < rounds; i += 1) {
    await new Promise((resolve) => setImmediate(resolve));
  }
}
function translate(key, fallback, params) {
  let text = fallback == null ? key : String(fallback);
  Object.keys(params || {}).forEach((name) => {
    text = text.split("{" + name + "}").join(String(params[name]));
  });
  return text;
}
function response(status, body) {
  return { ok: status >= 200 && status < 300, status: status,
    json: async () => body,
    text: async () => (typeof body === "string" ? body : JSON.stringify(body)) };
}
/* mini_dom is intentionally narrow: the shipped social/entity-chat modules use
   these DOM surfaces as well. */
if (!MiniNode.prototype.append) {
  MiniNode.prototype.append = function append(...nodes) {
    nodes.forEach((node) => {
      this.appendChild(typeof node === "string" ? this.ownerDocument.createTextNode(node) : node);
    });
  };
}
if (!MiniNode.prototype.setSelectionRange) {
  MiniNode.prototype.setSelectionRange = function setSelectionRange(start, end) {
    this.selectionStart = start;
    this.selectionEnd = end;
  };
}
if (!MiniNode.prototype.reset) {
  MiniNode.prototype.reset = function reset() {
    this.querySelectorAll("input, textarea, select").forEach((field) => { field.value = ""; });
  };
}
if (!Object.getOwnPropertyDescriptor(MiniNode.prototype, "options")) {
  Object.defineProperty(MiniNode.prototype, "options", {
    configurable: true,
    get() { return this.children.filter((child) => child.tagName === "OPTION"); },
  });
}
/* mini_dom exposes `rows` as a read-only table accessor; textarea.rows is a
   writable attribute in the browser and entity-chat.js sets it. */
const tableRows = Object.getOwnPropertyDescriptor(MiniNode.prototype, "rows");
if (tableRows && !tableRows.set) {
  Object.defineProperty(MiniNode.prototype, "rows", {
    configurable: true,
    get() { return tableRows.get.call(this); },
    set(value) { this.setAttribute("rows", value); },
  });
}
/* mini_dom keeps select.value as a plain field; mirror a real select so the
   shipped setAudience()/audienceLabel() pair can be exercised. */
function enhanceSelect(select) {
  Object.defineProperty(select, "selectedIndex", {
    configurable: true,
    get() {
      const options = select.options;
      const index = options.findIndex((option) => option.hasAttribute("selected"));
      return index === -1 ? (options.length ? 0 : -1) : index;
    },
    set(value) {
      const wanted = Number(value);
      select.options.forEach((option, index) => {
        if (index === wanted) option.setAttribute("selected", "selected");
        else option.removeAttribute("selected");
      });
      if (select.options[wanted]) select.value = select.options[wanted].getAttribute("value") || "";
    },
  });
}
function socialFetch(state, calls, url, options) {
  const target = String(url);
  const method = (options && options.method) || "GET";
  calls.push({ url: target, method: method, body: options && options.body });
  if (target === "/api/social/my-communities") {
    state.communityCalls += 1;
    return response(200, state.communities);
  }
  if (target === "/api/social/posts" && method === "POST") {
    state.postAttempts += 1;
    if (state.failPosts > 0) {
      state.failPosts -= 1;
      return response(503, { error: "social service down" });
    }
    const params = new URLSearchParams(String((options && options.body) || ""));
    const post = {
      id: "post-" + (state.posts.length + 1),
      content: params.get("content") || "",
      visibility: params.get("visibility"),
      community_id: params.get("community_id"),
      author: { name: "Ana" },
    };
    state.posts.push(post);
    return response(201, post);
  }
  if (target === "/api/social/feed") {
    state.feedCalls += 1;
    return response(200, { posts: state.posts.slice() });
  }
  return response(404, { error: "unexpected " + target });
}
function boot(state) {
  const document = createDocument();
  document.body.innerHTML = pageHtml("social/social.html");
  /* The Chat window the handoff target lives in. */
  const chatBody = document.createElement("div");
  chatBody.setAttribute("id", "window-body-chat");
  const chatInput = document.createElement("textarea");
  chatInput.setAttribute("id", "messageInput");
  chatInput.value = "existing chat draft";
  chatBody.appendChild(chatInput);
  document.body.appendChild(chatBody);
  const store = Object.create(null);
  const alerts = [];
  const scrolls = [];
  let sendCalls = 0;
  const sandbox = {
    window: null,
    document: document,
    console: { log: console.log, warn() {}, error() {}, debug() {} },
    gbT: translate,
    URLSearchParams: URLSearchParams,
    Event: function Event(type, init) { this.type = type; this.detail = init && init.detail; },
    localStorage: {
      getItem(key) { return Object.prototype.hasOwnProperty.call(store, key) ? store[key] : null; },
      setItem(key, value) { store[key] = String(value); },
      removeItem(key) { delete store[key]; },
    },
    fetch: (url, options) => Promise.resolve(socialFetch(state, calls, url, options)),
    setTimeout() { return 1; },
    clearTimeout() {},
    setInterval() { return 1; },
    clearInterval() {},
    scrollY: 0,
    scrollTo(x, y) { scrolls.push([x, y]); },
    GBAlerts: { info(app, message) { alerts.push([app, message]); }, error() {} },
    GBAppLifecycle: { begin() {} },
    WindowManager: {
      openWindows: [{ id: "chat" }],
      focus() {},
      toggleMinimize() {},
      openDeepLink() {},
    },
    ChatState: { selectedMentions: [] },
    sendMessage() { sendCalls += 1; },
  };
  sandbox.window = sandbox;
  const calls = [];
  sandbox.calls = calls;
  vm.createContext(sandbox);
  run(sandbox, read("social/social-inline.js"), "social-inline.js");
  run(sandbox, read("js/entity-chat.js"), "entity-chat.js");
  run(sandbox, read("social/social.js"), "social.js");
  enhanceSelect(document.getElementById("socialInlineCommunity"));
  enhanceSelect(document.getElementById("socialInlineAudience"));

  return {
    document: document,
    sandbox: sandbox,
    store: store,
    calls: calls,
    alerts: alerts,
    scrolls: scrolls,
    chatInput: chatInput,
    sendCalls: () => sendCalls,
  };
}

async function main() {
  const state = {
    communities: [
      { id: "c-1", name: "General", can_post: true },
      { id: "c-2", name: "Design", can_post: true },
    ],
    failPosts: 0,
    posts: [],
    postAttempts: 0,
    communityCalls: 0,
    feedCalls: 0,
  };
  const app = boot(state);
  const { document, sandbox, store, calls, alerts, chatInput } = app;
  await settle();

  /* ── composer boot ─────────────────────────────────────────────────────── */
  const host = document.getElementById("socialInlineComposer");
  const content = document.getElementById("socialInlineContent");
  const audience = document.getElementById("socialInlineAudience");
  const community = document.getElementById("socialInlineCommunity");
  const publish = document.getElementById("socialInlinePublish");
  const refine = document.getElementById("socialInlineRefine");
  const preview = document.getElementById("socialInlinePreview");
  const draftState = document.getElementById("socialInlineDraft");
  const status = document.getElementById("socialInlineStatus");

  check(!!host && !!host.querySelector(".social-inline"),
    "social: social.js mounts the shipped inline composer into #socialInlineComposer");
  check(document.getElementById("socialInlineTitle").textContent === "Write in this community",
    "social: the composer names its destination context");
  check(document.getElementById("socialInlineCommunity").tagName === "SELECT" &&
    community.options.length === 2 && community.value === "c-1",
    "social: the destination select is filled from /api/social/my-communities");
  check(community.options.map((option) => option.textContent).join("|") === "General|Design",
    "social: the destination select renders both shipped communities");
  check(audience.options.length === 3 &&
    audience.options.map((option) => option.textContent).join("|") ===
      "Community only|Organization|Public",
    "social: the audience select carries the three shipped scopes");
  check(content.getAttribute("maxlength") === "4000" &&
    content.getAttribute("placeholder") === "What is on your mind?",
    "social: the editor carries the 4000-char limit and the localized placeholder");
  check(document.getElementById("socialInlineAttach").disabled === true &&
    document.getElementById("socialInlineAttachNote").textContent.includes(
      "Attachments are not supported by this server."),
    "social: attachments are reported as unsupported instead of faked");
  check(document.getElementById("socialInlineCount").textContent === "0 / 4000",
    "social: the character counter starts at zero");
  check(preview.hidden === true && refine.disabled === true,
    "social: an empty draft keeps the preview and refine action idle");
  check(publish.disabled === false && publish.getAttribute("title") === "Publish (Ctrl+Enter)",
    "social: the loaded destination enables explicit publishing");
  check(draftState.textContent === "No draft yet",
    "social: a fresh community reports that it has no draft");

  /* ── per-community drafts ──────────────────────────────────────────────── */
  content.value = "Draft one";
  content.setSelectionRange(content.value.length, content.value.length);
  content.dispatchEvent({ type: "input", target: content });
  check(JSON.parse(store["gb-social-draft:c-1"] || "{}").text === "Draft one",
    "social: typing saves the draft for the selected community");
  check(draftState.textContent === "Saved locally",
    "social: the composer reports the local save");
  check(preview.hidden === false &&
    preview.querySelector(".social-inline-preview-body").textContent.includes("Draft one") &&
    preview.querySelector(".social-inline-preview-body").textContent.includes("General"),
    "social: the preview shows the destination and the draft");

  community.value = "c-2";
  community.dispatchEvent({ type: "change" });
  check(content.value === "" && draftState.textContent === "No draft yet",
    "social: switching community loads that community's independent draft");
  content.value = "Draft two";
  content.dispatchEvent({ type: "input", target: content });
  community.value = "c-1";
  community.dispatchEvent({ type: "change" });
  check(content.value === "Draft one" && draftState.textContent === "Draft restored",
    "social: switching back restores the first community's draft");

  audience.selectedIndex = 2;
  audience.dispatchEvent({ type: "change" });
  check(audience.value === "public" &&
    JSON.parse(store["gb-social-draft:c-1"] || "{}").audience === "public",
    "social: an audience change is saved with the draft");
  check(preview.querySelector(".social-inline-preview-body").textContent.includes("Public"),
    "social: the preview follows the selected audience");
  audience.selectedIndex = 0;
  audience.dispatchEvent({ type: "change" });

  /* ── the shipped scheduling affordance ─────────────────────────────────── */
  const modal = document.getElementById("newPostModal");
  const scheduleInput = document.querySelector(".schedule-input");
  check(!!modal && !!scheduleInput &&
    scheduleInput.getAttribute("name") === "scheduled_at" &&
    scheduleInput.getAttribute("type") === "datetime-local",
    "social: #newPostModal carries the scheduled_at datetime field");
  check(scheduleInput.getAttribute("title") === "Schedule for later",
    "social: the scheduling field is labelled for later posting");

  sandbox.showNewPostModal();
  check(modal.classList.contains("active") &&
    document.activeElement.classList.contains("post-textarea"),
    "social: New Post opens the modal and focuses the post textarea");
  const textarea = document.querySelector(".post-textarea");
  textarea.value = "Modal draft";
  sandbox.schedulePost();
  check(document.activeElement === scheduleInput,
    "social: schedulePost() focuses the scheduled_at field");
  check(alerts.some(([name, message]) =>
    name === "Social" && message === "Pick a date and time to schedule your post"),
    "social: schedulePost() explains the scheduling step");
  scheduleInput.value = "2026-12-15T10:00";
  sandbox.schedulePost();
  check(scheduleInput.value === "2026-12-15T10:00",
    "social: a chosen schedule stays in the field");
  sandbox.closeNewPostModal();
  check(!modal.classList.contains("active") && textarea.value === "",
    "social: closing New Post dismisses the modal and resets the form");

  gaps.push(
    "scheduled queue: no queue exists. social.html has only input[name=scheduled_at] " +
    "inside #newPostModal and social.js schedulePost() only scrolls/focuses it. No " +
    "scheduled-post list is rendered, no /api/social/*scheduled* request is issued, and " +
    "CreatePostForm (botsocial/src/comment.rs:67) accepts only content, visibility and " +
    "community_id, so a chosen schedule is dropped by POST /api/social/posts. A " +
    "scheduled queue cannot be rendered or verified from the shipped Social UI.");

  /* ── Chat handoff: selected draft, never sent ──────────────────────────── */
  content.value = "First sentence. Second sentence.";
  const selected = "Second sentence.";
  content.selectionStart = content.value.indexOf(selected);
  content.selectionEnd = content.selectionStart + selected.length;
  content.dispatchEvent({ type: "input", target: content });
  const postsBeforeHandoff = state.postAttempts;
  const communitiesBeforeHandoff = state.communityCalls;
  const draftsBeforeHandoff = chatInput.value;

  refine.click();
  await settle();
  const assist = document.getElementById("socialInlineAssist");
  check(assist.hidden === false && refine.getAttribute("aria-expanded") === "true",
    "social: Help refine opens the shared Chat panel");
  check(status.textContent.includes(
    "Chat keeps this revision private. Nothing is posted until you publish."),
    "social: the panel says the revision is private and nothing is posted");
  check(assist.querySelector(".gb-entity-question").value === "Help refine this post",
    "social: the handoff panel seeds the reviewed question");
  check(assist.querySelector(".gb-entity-chip-text").textContent.includes("Second sentence."),
    "social: the context chip names the selected post draft");
  check(state.postAttempts === postsBeforeHandoff,
    "social: opening the Chat handoff posts nothing");

  const ask = assist.querySelector(".gb-entity-ask");
  check(!!ask && ask.disabled === false,
    "social: the handoff offers an enabled Ask in Chat action");
  ask.click();
  await settle();
  check(state.communityCalls === communitiesBeforeHandoff + 1,
    "social: asking rechecks posting permission exactly once");
  check(chatInput.value.startsWith(draftsBeforeHandoff + "\n"),
    "social: the existing Chat draft is kept above the new context");
  check(chatInput.value.includes(
    "Context: Post draft for General (Community only): Second sentence."),
    "social: Chat receives the selected post context");
  check(chatInput.value.indexOf("First sentence.") === -1,
    "social: only the selected draft text is handed over");
  check(sandbox.ChatState.selectedMentions.length === 1 &&
    sandbox.ChatState.selectedMentions[0].kind === "app" &&
    sandbox.ChatState.selectedMentions[0].id === "social",
    "social: the handoff registers one app/social mention");
  check(content.value === "First sentence. Second sentence.",
    "social: the handoff leaves the post draft untouched");
  check(app.sendCalls() === 0 && state.postAttempts === postsBeforeHandoff,
    "social: the handoff never sends or publishes on its own");
  check(assist.querySelector(".gb-entity-chat-status").textContent ===
    "Added to Chat as a draft. Nothing is sent from here.",
    "social: the panel confirms the draft handoff without sending");

  /* ── failed publish, then one successful retry ─────────────────────────── */
  const postText = "Release note: shipped.";
  content.value = postText;
  content.setSelectionRange(postText.length, postText.length);
  content.dispatchEvent({ type: "input", target: content });
  state.failPosts = 1;
  const feedBefore = state.feedCalls;
  const attemptsBefore = state.postAttempts;

  publish.click();
  publish.click();
  await settle();
  check(state.postAttempts === attemptsBefore + 1,
    "social: a double click during a failed publish sends exactly one POST");
  check(status.textContent === "Could not publish. Your text is still here.",
    "social: a failed publish shows the explicit error");
  check(status.textContent !== "Published.",
    "social: a failed publish never reports false success");
  check(content.value === postText,
    "social: a failed publish keeps the text in the editor");
  check(JSON.parse(store["gb-social-draft:c-1"] || "{}").text === postText,
    "social: a failed publish keeps the local draft");
  check(state.posts.length === 0 && state.feedCalls === feedBefore,
    "social: a failed publish creates no post and refreshes no feed");
  check(publish.disabled === false,
    "social: a failed publish re-enables the retry action");

  state.failPosts = 0;
  const retryAttempts = state.postAttempts;
  publish.click();
  publish.click();
  await settle();
  check(state.postAttempts === retryAttempts + 1,
    "social: retrying sends exactly one more POST");
  check(state.posts.length === 1 && state.posts[0].content === postText,
    "social: the retry creates exactly one post, without a duplicate");
  check(state.posts[0].visibility === "community" &&
    state.posts[0].community_id === "c-1",
    "social: the post carries the selected audience and destination");
  check(status.textContent === "Published.",
    "social: a successful retry reports Published.");
  check(content.value === "" && !("gb-social-draft:c-1" in store),
    "social: a successful publish clears the editor and only that draft");
  check(state.feedCalls === feedBefore + 1,
    "social: a successful publish refreshes the feed exactly once");
  check(document.querySelectorAll(".social-post").length === 1 &&
    document.getElementById("social-content").textContent.includes(postText),
    "social: the refreshed feed shows the new post once");

  gaps.forEach((gap) => console.log("GAP: " + gap));
  console.log(passed + " passed, " + failed + " failed");
  if (failed) process.exitCode = 1;
}

main().catch((error) => {
  failed += 1;
  console.log("FAIL: " + (error && error.stack ? error.stack : error));
  gaps.forEach((gap) => console.log("GAP: " + gap));
  console.log(passed + " passed, " + failed + " failed");
  process.exitCode = 1;
});
