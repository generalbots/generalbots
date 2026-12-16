"use strict";

// Static renderer assertions from issue_3853_chat_ptbr_action_list_offline.js.
const h = require("./shared_ui_harness");

h.test("streaming and completed renderers share the list pre-filter", () => {
  const stream = h.src("chat/messages/70_stream.js");
  const message = h.src("chat/messages/50_message_b.js");
  const renderer = h.src("chat/chat-render.js");
  h.assert(/stripMarkdownBlocks\s*\(/.test(stream), "streaming renderer no longer uses stripMarkdownBlocks");
  h.assert(/stripMarkdownBlocks\s*\(/.test(message), "completed renderer no longer uses stripMarkdownBlocks");
  h.assert(!/stripSectorInfo/.test(renderer), "the sector-word deletion helper is back");
  h.assert(!/Setor\|Departamento\|Cargo/.test(renderer), "a sector-word deletion expression is back in chat-render.js");
});

h.finish();
