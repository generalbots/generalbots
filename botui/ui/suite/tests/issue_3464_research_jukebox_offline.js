#!/usr/bin/env node
"use strict";

/*
 * #3464 — offline runtime checks for Research and JukeBox.
 * Research submits a query, renders citations/sources, reveals a source, pins
 * evidence, then exercises a failed search: Retry keeps prior results and resubmits.
 * JukeBox renders the queue, fills it, plays/pauses a track and recovers from a
 * failed audio load with the visible Retry control. Runs in mini_dom only.
 * Run: node botui/ui/suite/tests/issue_3464_research_jukebox_offline.js
 */

const fs = require("fs"), path = require("path"), vm = require("vm");
const { createDocument, MiniNode } = require("../../../tests/lib/mini_dom.js");
const SUITE = path.resolve(__dirname, "..");
let passed = 0, failed = 0;

function check(condition, label) {
  if (condition) passed += 1;
  else { failed += 1; console.log("FAIL: " + label); }
}

function runFile(context, rel) {
  vm.runInContext(fs.readFileSync(path.join(SUITE, rel), "utf8"), context, { filename: rel });
}

function translate(key, fallback, params) {
  let text = fallback == null ? key : String(fallback);
  Object.keys(params || {}).forEach((name) => {
    text = text.split("{" + name + "}").join(String(params[name]));
  });
  return text;
}

async function settle(rounds = 8) {
  for (let i = 0; i < rounds; i += 1) await new Promise((resolve) => setImmediate(resolve));
}

// mini_dom is intentionally narrow; these are the DOM methods the shipped
// modules use and the real browser provides.
if (!MiniNode.prototype.append) {
  MiniNode.prototype.append = function append(...nodes) {
    nodes.forEach((node) => this.appendChild(typeof node === "string"
      ? this.ownerDocument.createTextNode(node) : node));
  };
}
if (!MiniNode.prototype.replaceChildren) {
  MiniNode.prototype.replaceChildren = function replaceChildren(...nodes) {
    this.children.forEach((child) => { child.parentNode = null; });
    this.children = []; this._text = null; this._innerHTML = null;
    this.append(...nodes);
  };
}
if (!Object.getOwnPropertyDescriptor(MiniNode.prototype, "outerHTML")) {
  Object.defineProperty(MiniNode.prototype, "outerHTML", {
    get() { return this.innerHTML; },
    set(html) {
      const parent = this.parentNode;
      if (!parent) return;
      const holder = this.ownerDocument.createElement("template");
      holder.innerHTML = String(html);
      const index = parent.children.indexOf(this);
      if (index === -1) return;
      holder.children.forEach((node) => { node.parentNode = parent; });
      parent.children.splice(index, 1, ...holder.children);
      this.parentNode = null; parent._text = null;
    },
  });
}

// ── Research ────────────────────────────────────────────────────────────────

const RESEARCH_HTML = `<div id="researchSidebarSlot"></div><main class="research-main">
  <form id="research-form"><textarea id="search-input" name="query"></textarea>
    <input id="focus-mode" value="all"><input id="pro-mode" value="false">
    <input type="checkbox" id="pro-search-toggle"><button type="button" id="view-all-sources">View all</button></form>
  <div id="suggestions-panel"><button class="suggestion-card" data-query="Quantum computing">Quantum</button>
    <button class="prompt-chip" data-prompt="explain">Explain</button></div>
  <div id="main-results"></div>
  <aside id="sources-panel" class="hidden"><button type="button" id="close-sources"></button>
    <button type="button" id="export-citations"></button><div id="sources-list"></div></aside>
  <div id="research-pinned" hidden><ul id="research-pinned-list"></ul></div>
  <button type="button" id="research-return" hidden></button>
  <button type="button" id="research-clear-pinned"></button></main>
<template id="result-template"><div class="result-card"><div class="answer-content"></div>
  <div class="answer-actions"><button class="action-btn" title="Copy">Copy</button></div></div></template>`;

const SEARCH_RESPONSE = `<div class="search-results">
  <div class="ai-answer" id="answer-content">Answer with evidence
    <button type="button" class="citation" data-source="1">[1]</button></div>
  <div class="results-list"><div class="result-card"><div class="answer-content">Structured answer</div></div>
    <div class="result-item" data-id="doc-1"><button class="btn-cite">Cite</button></div></div></div>`;

const SOURCES_RESPONSE = `<div class="source-detail-card" data-source="1" data-id="doc-1" data-has-passage="true">
  <div class="source-detail-header"><span class="source-detail-number">1</span>
    <div><div class="source-detail-title">report.md</div><span class="source-detail-url">Docs</span></div></div>
  <p class="source-detail-snippet">The matching passage.</p><pre class="source-document">{}</pre></div>`;

function afterSwap(app, target) {
  const event = { type: "htmx:afterSwap", detail: { target } };
  app.htmx.afterSwap.forEach((handler) => handler(event));
  app.document.dispatchEvent(event);
}

function bootResearch() {
  const document = createDocument();
  document.body.innerHTML = RESEARCH_HTML;
  const template = document.getElementById("result-template");
  template.content = { querySelector: (selector) => template.querySelector(selector) };
  const form = document.getElementById("research-form");
  let submitted = 0;
  form.requestSubmit = () => { submitted += 1; };
  const htmx = {
    ajaxCalls: [], afterSwap: [],
    ajax(...args) { this.ajaxCalls.push(args); return Promise.resolve(); },
    on(_selector, _event, handler) { this.afterSwap.push(handler); },
  };
  const win = {
    document, htmx, gbT: translate, GBAppLifecycle: { begin() {} },
    fetchCalls: [], notifications: [], timers: [], scrollCalls: [],
    innerWidth: 1280, innerHeight: 800, scrollY: 0,
    scrollTo(options) { win.scrollCalls.push(options); },
    setTimeout(fn) { win.timers.push(fn); return win.timers.length; }, clearTimeout() {},
    showNotification(message) { win.notifications.push(message); },
    navigator: { clipboard: { writeText: () => Promise.resolve() } },
    location: { search: "", href: "http://localhost:3000/research" },
    URLSearchParams, AbortController, Map, Set, Promise, JSON, Object, Array,
    String, Number, Math, Date, RegExp, Error,
  };
  win.window = win;
  win.fetch = async (url) => {
    win.fetchCalls.push(String(url));
    return String(url).includes("source-counts")
      ? { ok: true, status: 200, json: async () => ({ all: 12, web: 5, docs: 4, kb: 3 }) }
      : { ok: true, status: 200, json: async () => ({}) };
  };
  vm.createContext(win);
  runFile(win, "research/research-templates.js");
  runFile(win, "research/research-inline.js");
  runFile(win, "research/research-pins.js");
  return { document, win, htmx, form, submitted: () => submitted };
}

async function runResearch() {
  const app = bootResearch();
  const { document, form } = app;
  const input = document.getElementById("search-input");
  const results = document.getElementById("main-results");
  const sourcesPanel = document.getElementById("sources-panel");
  const sourcesList = document.getElementById("sources-list");
  const suggestions = document.getElementById("suggestions-panel");

  input.value = "quantum computing";
  const enter = { type: "keydown", key: "Enter", shiftKey: false,
    preventDefault() { this.defaultPrevented = true; } };
  input.dispatchEvent(enter);
  check(enter.defaultPrevented && app.submitted() === 1, "Enter submits the research search");

  document.querySelector(".suggestion-card").click();
  check(input.value === "Quantum computing" && app.submitted() === 2,
    "a suggestion card searches its own query");

  const chip = document.querySelector('.prompt-chip[data-prompt="explain"]');
  input.value = "gravity";
  chip.click();
  check(input.value === "Explain gravity", "a prompt chip prefixes the current query");

  document.querySelector('.focus-btn[data-focus="academic"]').click();
  const pro = document.getElementById("pro-search-toggle");
  pro.checked = true;
  pro.dispatchEvent({ type: "change" });
  check(document.getElementById("focus-mode").value === "academic" &&
    String(document.getElementById("pro-mode").value) === "true",
    "focus and Pro Search controls drive their hidden fields");

  results.innerHTML = SEARCH_RESPONSE;
  sourcesList.innerHTML = SOURCES_RESPONSE;
  afterSwap(app, results);
  await settle();
  check(results.querySelectorAll(".citation").length === 1 &&
    results.querySelectorAll(".result-card .answer-actions").length === 1,
    "the answer renders one citation and the result template is applied");
  check(suggestions.classList.contains("hidden") && !sourcesPanel.classList.contains("hidden"),
    "searching hides suggestions and opens the sources pane");
  check(sourcesList.querySelectorAll(".source-detail-card").length === 1 &&
    document.querySelector("#sources-list .research-pin-btn") !== null,
    "the out-of-band source list and its pin control are rendered");
  check(["all", "web", "docs", "kb"].every((name, index) =>
    document.getElementById("count-" + name).textContent === ["12", "5", "4", "3"][index]),
    "source counts are refreshed after a search");

  results.querySelector(".citation").click();
  const card = sourcesList.querySelector('.source-detail-card[data-source="1"]');
  check(card.classList.contains("is-open") && card.classList.contains("highlight") &&
    card.querySelector(".source-detail-snippet").classList.contains("is-highlighted") &&
    document.getElementById("research-return").hidden === false,
    "a citation reveals, highlights and can return from the matching source");

  const pin = document.querySelector("#sources-list .research-pin-btn");
  pin.click();
  check(document.querySelectorAll("#research-pinned-list li").length === 1 &&
    pin.textContent === "Unpin source" && pin.getAttribute("aria-pressed") === "true" &&
    document.getElementById("research-pinned").hidden === false,
    "a source can be pinned outside the query");
  document.querySelector(".research-pinned-remove").click();
  check(document.querySelectorAll("#research-pinned-list li").length === 0 &&
    document.getElementById("research-pinned").hidden === true,
    "unpinning removes the pinned row");

  // #3464: a failed search keeps the last results and offers Retry.
  const citationsBefore = results.querySelectorAll(".citation").length;
  const sourcesBefore = sourcesList.querySelectorAll(".source-detail-card").length;
  for (let i = 0; i < 2; i += 1) document.dispatchEvent({ type: "htmx:responseError", detail: { target: results, status: 500 } });
  const retryControl = document.querySelector("[data-retry-search], .search-retry, #research-retry");
  const failure = document.getElementById("research-search-failure");
  check(retryControl !== null && failure !== null && failure.hidden === false &&
    failure.getAttribute("role") === "alert" &&
    document.querySelectorAll("#research-retry").length === 1,
    "repeated failures show one Retry and a live failed-search status");
  check(results.querySelectorAll(".citation").length === citationsBefore &&
    sourcesList.querySelectorAll(".source-detail-card").length === sourcesBefore,
    "a failed search leaves citations and sources intact");
  const failedQuery = input.value; input.value = "a different query";
  const retrySubmit = app.submitted(); retryControl.click();
  check(app.submitted() === retrySubmit + 1 && input.value === failedQuery,
    "retrying resubmits the query that failed");
  results.innerHTML = SEARCH_RESPONSE; sourcesList.innerHTML = SOURCES_RESPONSE;
  afterSwap(app, results);
  check(results.querySelectorAll(".citation").length === 1 &&
    sourcesList.querySelectorAll(".source-detail-card").length === 1 && failure.hidden === true,
    "retrying replaces citations once and clears the failed state");
  afterSwap(app, results); check(results.querySelectorAll(".citation").length === 1 &&
    results.querySelectorAll(".result-card .answer-actions").length === 1,
    "a second afterSwap does not duplicate citations or answer actions");
}

// ── JukeBox ─────────────────────────────────────────────────────────────────

const JUKEBOX_HTML = `<div class="jukebox-app gb-app" id="jukeboxApp">
  <div class="jukebox-engine" id="jukeboxEngine" data-state="checking"><span id="jukeboxEngineLabel"></span></div>
  <span id="jukeboxStationLabel"></span><span id="jukeboxNowPlaying"></span><span id="jukeboxClock">00:00</span>
  <strong id="jukeboxTrackTitle"></strong><span id="jukeboxTrackStatus"></span>
  <span id="jukeboxBuffer" hidden></span><div id="jukeboxProgress"></div>
  <div id="jukeboxGenre"><button type="button" id="jukeboxGenreTrigger"></button><span id="jukeboxGenreValue"></span>
    <div id="jukeboxGenreMenu" hidden><button data-genre="ambient"></button><button data-genre="lofi"></button>
      <button data-genre="jazz"></button><button data-genre="classical"></button>
      <button data-genre="electronic"></button><button data-genre="synthwave"></button>
      <button data-genre="bossa"></button><button data-genre="cinematic"></button>
      <button data-genre="acoustic"></button><button data-genre="chillhouse"></button></div></div>
  <div id="jukeboxPreview" hidden><span id="jukeboxPreviewText"></span><button type="button" id="jukeboxTune"></button></div>
  <button type="button" id="jukeboxPlay"><path id="jukeboxPlayIcon"></path><span id="jukeboxPlayLabel"></span></button>
  <button type="button" id="jukeboxStop" disabled></button><button type="button" id="jukeboxRetry" hidden></button>
  <input id="jukeboxVolume" value="70"><button type="button" id="jukeboxVolumeDown"></button><button type="button" id="jukeboxVolumeUp"></button>
  <section class="jukebox-tape"><span id="jukeboxQueueCount"></span><ol id="jukeboxQueue"></ol>
    <div class="gb-state"><span class="gb-state-msg"></span></div></section>
  <div id="jukeboxMessage" hidden></div><audio id="jukeboxAudio"></audio></div>`;

const TRACK_A = { audio_path: "/audio/a.wav", title: "Track Alpha", duration: 60, bpm: 90 };
const TRACK_B = { audio_path: "/audio/b.wav", title: "Track Beta", duration: 60, bpm: 90 };
function makeResponse(status, body) {
  return { ok: status >= 200 && status < 300, status,
    json: async () => body, blob: async () => ({ size: 8, type: "audio/wav" }) };
}

function bootJukebox() {
  const document = createDocument();
  document.body.innerHTML = JUKEBOX_HTML;
  const store = Object.create(null);
  const net = { generateCalls: 0, audioCalls: 0, generateFails: false, audioFails: false, job: null };
  const win = {
    document, gbT: translate, innerWidth: 1280, innerHeight: 800,
    GBAppLifecycle: { begin() {}, interval() {} },
    localStorage: {
      getItem: (key) => (key in store ? store[key] : null),
      setItem: (key, value) => { store[key] = String(value); } },
    sessionStorage: { getItem: () => null, setItem() {} },
    URL: { createObjectURL: () => "blob:track", revokeObjectURL() {} },
    navigator: { clipboard: { writeText: () => Promise.resolve() } },
    setTimeout(fn) { fn(); return 0; }, clearTimeout() {},
    setInterval() { return 0; }, clearInterval() {},
  };
  win.window = win;
  win.fetch = async (url) => {
    const target = String(url);
    if (target.includes("/api/jukebox/health")) return makeResponse(200, { healthy: true });
    if (target.includes("/api/jukebox/generate")) {
      net.generateCalls += 1;
      return net.generateFails
        ? makeResponse(503, { detail: "ACE-Step offline" })
        : makeResponse(200, { job_id: "job-" + net.generateCalls, status: "queued" });
    }
    if (target.includes("/api/jukebox/jobs/")) return makeResponse(200, net.job || { status: "running" });
    if (target.includes("/api/jukebox/audio")) {
      net.audioCalls += 1;
      return net.audioFails
        ? makeResponse(503, { detail: "Generated audio is unavailable" })
        : makeResponse(200, {});
    }
    return makeResponse(200, {});
  };
  vm.createContext(win);
  ["01_helpers", "02_station", "03_assistant", "04_playback"].forEach((name) => {
    runFile(win, "jukebox/modules/" + name + ".js");
  });
  let playback = null;
  let deps = null;
  const realCreate = win.GBJukeboxPlayback.create;
  win.GBJukeboxPlayback.create = (input) => {
    deps = input;
    playback = realCreate(input);
    return playback;
  };
  runFile(win, "jukebox/jukebox.js");

  const audio = document.getElementById("jukeboxAudio");
  audio.paused = true;
  audio.ended = false;
  audio.volume = 0.7;
  audio.currentTime = 0;
  audio.duration = 60;
  audio.src = "";
  audio.play = function play() {
    audio.paused = false;
    audio.dispatchEvent({ type: "play" });
    return Promise.resolve();
  };
  audio.pause = function pause() {
    if (!audio.paused) { audio.paused = true; audio.dispatchEvent({ type: "pause" }); }
  };
  audio.load = function load() {};
  audio.removeAttribute = function removeAttribute(name) { if (name === "src") audio.src = ""; };
  return { document, win, net, playback, deps, audio };
}

async function runJukeboxQueue() {
  const app = bootJukebox();
  await settle();
  const { document, net } = app;
  const queue = document.getElementById("jukeboxQueue");
  const play = document.getElementById("jukeboxPlay");
  const empty = document.querySelector(".jukebox-tape .gb-state");

  check(document.getElementById("jukeboxEngine").dataset.state === "online" &&
    queue.querySelectorAll("li").length === 0 && empty.hidden === false,
    "the engine is online and the empty queue is shown before playback");

  play.click();
  await settle();
  check(net.generateCalls === 1 && queue.querySelectorAll("li").length === 1 &&
    queue.querySelector("li").classList.contains("pending") &&
    queue.textContent.includes("Ambient Radio 01"),
    "pressing play asks for and lists the pending first track");
  check(document.getElementById("jukeboxQueueCount").textContent === "0 READY",
    "the queue count reports only ready tracks");

  net.job = { status: "succeeded", tracks: [TRACK_A] };
  await app.playback.pollPending();
  await settle();
  check(queue.querySelectorAll("li").length === 2 &&
    !queue.querySelectorAll("li")[0].classList.contains("pending") &&
    queue.querySelectorAll("li")[1].classList.contains("pending") &&
    document.getElementById("jukeboxQueueCount").textContent === "1 READY",
    "a finished job fills the playlist and keeps the next render pending");

  net.job = { status: "succeeded", tracks: [TRACK_B] };
  await app.playback.pollPending();
  await settle();
  const titles = queue.querySelectorAll("li strong").map((node) => node.textContent);
  check(app.deps.state.current && app.deps.state.current.title === "Track Alpha" &&
    app.audio.paused === false && app.audio.src === "blob:track",
    "the first buffered track becomes current and plays");
  check(document.getElementById("jukeboxNowPlaying").textContent === "NOW PLAYING: Track Alpha" &&
    document.getElementById("jukeboxPlayLabel").textContent === "PAUSE" &&
    document.getElementById("jukeboxApp").classList.contains("is-playing"),
    "Now playing and the transport show the playing state");
  check(titles.length === 3 && titles[0] === "Track Alpha" && new Set(titles).size === titles.length,
    "the playlist lists current, ready and pending tracks once each");

  play.click();
  await settle();
  check(app.audio.paused === true &&
    document.getElementById("jukeboxNowPlaying").textContent === "PAUSED: Track Alpha" &&
    document.getElementById("jukeboxPlayLabel").textContent === "RESUME",
    "pressing play again pauses the current track");

  play.click();
  await settle();
  check(app.audio.paused === false &&
    document.getElementById("jukeboxPlayLabel").textContent === "PAUSE",
    "pressing resume plays the same track");
}

async function runJukeboxFailure() {
  const app = bootJukebox();
  await settle();
  const { document, net } = app;
  const queue = document.getElementById("jukeboxQueue");
  const retry = document.getElementById("jukeboxRetry");
  const message = document.getElementById("jukeboxMessage");

  net.audioFails = true;
  document.getElementById("jukeboxPlay").click();
  await settle();
  net.job = { status: "succeeded", tracks: [TRACK_A, TRACK_B] };
  await app.playback.pollPending();
  await settle();

  check(app.deps.state.current === null &&
    document.getElementById("jukeboxNowPlaying").textContent === "NOT PLAYING",
    "a failed audio load does not claim a current track");
  check(document.getElementById("jukeboxTrackTitle").textContent === "TRACK UNAVAILABLE" &&
    document.getElementById("jukeboxTrackStatus").textContent === "PRESS RETRY TO REQUEST THE STATION AGAIN",
    "the failed load is reported on the deck");
  check(message.hidden === false && message.textContent.includes("Generated audio is unavailable") &&
    retry.hidden === false,
    "the failed load explains the problem and offers Retry");
  check(queue.querySelectorAll("li").length === 1 && queue.textContent.includes("Track Beta"),
    "the unplayed track remains in the playlist after the failure");

  net.audioFails = false;
  net.job = null;
  retry.click();
  await settle();
  check(retry.hidden === true && message.hidden === true &&
    app.deps.state.stationActive === true && app.deps.state.current === null &&
    queue.querySelectorAll("li").length === 1,
    "retrying clears the failure and restarts with a fresh pending track");

  net.job = { status: "succeeded", tracks: [TRACK_A, TRACK_B] };
  await app.playback.pollPending();
  await settle();
  const titles = queue.querySelectorAll("li strong").map((node) => node.textContent);
  check(app.deps.state.current && app.deps.state.current.title === "Track Alpha" &&
    app.audio.paused === false,
    "the retry loads and plays a track");
  check(titles.length === 3 && new Set(titles).size === titles.length,
    "the retry does not duplicate playlist entries");
}

(async function main() {
  try {
    await runResearch();
    await runJukeboxQueue();
    await runJukeboxFailure();
  } catch (error) {
    failed += 1; console.log("FAIL: " + (error && error.stack ? error.stack : error));
  }
  console.log("\n" + passed + " passed, " + failed + " failed");
  if (failed) process.exitCode = 1;
})();
