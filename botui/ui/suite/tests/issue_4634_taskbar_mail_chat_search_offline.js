#!/usr/bin/env node
"use strict";
/*
 * #4634 — unified taskbar search includes permissioned Mail body and Chat
 * history sources; admin callers keep chat results scoped to their own rows.
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const src = read("botserver/src/main_module/routes/unified_search.rs");
assert.match(src, /app: "mail"[\s\S]*?table: "email_messages"[\s\S]*?searchable_columns: &\["subject", "body_text", "from_address"\]/);
assert.match(src, /app: "chat"[\s\S]*?table: "conversation_messages"[\s\S]*?searchable_columns: &\["content"\]/);
assert.match(src, /matches!\(source\.app, "mail" \| "chat"\)/);
assert.match(src, /user_id = '\{uid\}' AND bot_id IN \(SELECT id FROM bots WHERE org_id = '\{org\}'\)/);
assert.match(src, /None => Some\(format!\("user_id = '\{uid\}'"\)\)/);
assert.match(src, /account_id IN \(SELECT id FROM user_email_accounts WHERE user_id = '\{uid\}'\)/);
assert.match(src, /Some\("FALSE"\.to_string\(\)\)/);

const ui = read("botui/ui/suite/js/gb-search.js");
assert.match(ui, /\/api\/ui\/search\?q=/);
for (const loc of ["en","pt-BR","es","fr","de","it","ja","ko","ru","zh-CN"]) {
  const ftl = read(`botlib/locales/${loc}/suite-search.ftl`);
  assert.match(ftl, /search-app-mail\s*=/, `${loc}: search-app-mail`);
  assert.match(ftl, /search-app-chat\s*=/, `${loc}: search-app-chat`);
  assert.match(ftl, /search-type-message\s*=/, `${loc}: search-type-message`);
}
console.log("issue 4634 taskbar mail/chat search: PASS");
