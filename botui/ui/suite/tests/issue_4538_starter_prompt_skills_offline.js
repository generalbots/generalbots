#!/usr/bin/env node
"use strict";

/*
 * #4538 — fresh installs and newly created bots inherit a short PROMPT.md and
 * a small curated starter Agent Skills set without enabling all bundled skills.
 * Run: node botui/ui/suite/tests/issue_4538_starter_prompt_skills_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const templatePrompt = read("bottemplates/bots/core/default.gbai/default.gbot/PROMPT.md");
assert.ok(templatePrompt.trim().length > 100);
for (const needle of ["skills.find", "never invent", "user's language"]) {
  assert.ok(templatePrompt.includes(needle), `default template PROMPT.md includes ${needle}`);
}

const sampleSeed = read("botserver/crates/botsampledata/src/db/seed_defaults.rs");
const sampleDrive = read("botserver/crates/botsampledata/src/drive.rs");
const sampleSeedMod = read("botserver/crates/botsampledata/src/db/seed.rs");
const cloudSkills = read("botserver/crates/botcloud/src/bot_create/default_skills.rs");
const cloudMod = read("botserver/crates/botcloud/src/bot_create/mod.rs");
const link = read("botserver/crates/botcloud/src/integration/link_org_to_tenant.rs");

for (const source of [sampleSeed, cloudSkills]) {
  for (const skill of ["office/docx", "office/xlsx", "office/pdf", "content/seo-on-page", "content/ad-copy"]) {
    assert.ok(source.includes(`botskills/${skill}/SKILL.md`), `curated skill ${skill} is embedded`);
  }
  assert.match(source, /assert!\(BUNDLED_SKILLS\.len\(\) <= 8\)/);
  assert.match(source, /sha2::\{Digest, Sha256\}/);
  assert.match(source, /ON CONFLICT \(bot_id, skill_id\) DO NOTHING/);
}
assert.match(sampleSeed, /fn seed_default_skills/);
assert.match(sampleSeedMod, /\("skills", seed_default_skills\)/);
assert.match(sampleDrive, /const SAMPLE_PROMPT_MD: &str/);
assert.match(sampleDrive, /seed_sample_prompt\(pool, drive\)\.await\?;/);
assert.match(cloudMod, /pub\(crate\) mod default_skills;/);
assert.match(cloudSkills, /pub\(crate\) fn seed_default_skills/);
assert.match(cloudSkills, /INSERT INTO bot_skills/);
assert.equal((link.match(/seed_new_bot_skills\(/g) || []).length, 3,
  "one helper definition plus two inner bot creation paths");
assert.match(link, /create_bot_inner\(tx, org_id, branch_id, name\)/,
  "create_bot delegates to create_bot_inner");
assert.ok(link.includes("create_bot(") && link.includes("create_bot_inner(") &&
  link.includes("create_workspace_bot_with_id_inner("));
assert.ok(!fs.existsSync(path.join(ROOT, "botserver/crates/botcloud/src/bot_create/default_skills.rs.bak")));

console.log("issue 4538 starter PROMPT.md and curated skills: PASS");
