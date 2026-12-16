"use strict";

// Static style and controller assertions from issue_3706_chat_composer_offline.js.
const h = require("./shared_ui_harness");

h.test("primary targets are 44px and the row is a non-scrolling grid", () => {
  const css = h.src("chat/chat-composer-actions.css");
  h.assert(/grid-template-columns:\s*auto auto minmax\(0, 1fr\) auto auto/.test(css),
    "four actions plus one flexible spacer");
  h.assert(/min-inline-size:\s*44px/.test(css) && /min-block-size:\s*44px/.test(css),
    "44px primary target floor");
  h.assert(/inline-size:\s*44px/.test(css) && /block-size:\s*44px/.test(css),
    "square primary targets");
  h.assert(/box-shadow:\s*var\(--id-focus\)/.test(css), "focus uses the identity focus token");
  h.assert(/@media \(max-width: 768px\)/.test(css), "narrow layout has its own rule");
  h.assert(/\.composer-actions > #fileBtn/.test(css) && /display:\s*none/.test(css),
    "phone replaces the local-file Add with the intake Add");
  h.assert(/\.composer-actions > #voiceBtn/.test(css), "phone keeps Voice in the primary row");
  h.assert(/chatControlsPanel #composerMoreActions \.composer-more-item/.test(css),
    "compact shell keeps overflow rows reachable");
  h.assert(/\.has-agent::after/.test(css), "enabled Agent is shown as a quiet status dot");
});

h.test("the options controller reuses the shipped panel and is keyboard complete", () => {
  const controls = h.src("chat/modules/46_chat_controls.js");
  h.assert(/document\.getElementById\("chatControlsPanel"\)/.test(controls),
    "controller adopts the existing panel");
  h.assert(/aria-expanded/.test(controls), "controller updates aria-expanded");
  h.assert(/e\.key === "Escape"/.test(controls), "Escape closes the panel");
  h.assert(/\.focus\(\{ preventScroll: true \}\)/.test(controls), "focus moves into the panel and back");
  h.assert(!/panel\.addEventListener\("click"/.test(controls),
    "panel clicks still reach camera/voice/usage delegated handlers");
  h.assert(/panel\.contains\(e\.target\)/.test(controls), "outside clicks close the panel");
});

h.finish();
