#!/usr/bin/env node
"use strict";
/* #4653 — signup and Free-plan quota hardening offline contract.
 * Run: node botui/ui/cloud/tests/issue_4653_signup_quota_offline.js */
const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const Review = require("../../login/js/signup-review.js");

const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

function main() {
  // A Standard trial offer is never presented as a self-service trial.
  const trial = Review.normalizeOffer({
    id: "shared-trial",
    plan: "shared",
    mode: "trial",
    trialDays: 14,
    trialEndRule: "14-day trial",
    price: "$3.99/mo"
  }, 0, {});
  assert.strictEqual(trial.mode, "paid");
  assert.strictEqual(trial.trialRequiresCheckout, true);
  assert.strictEqual(trial.trialDays, null);
  assert.strictEqual(trial.trialEndRule, "");
  assert.strictEqual(Review.actionKind(trial), "paid");
  assert.strictEqual(Review.publicSignupMode("shared", "trial"), "paid");
  assert.strictEqual(Review.publicSignupMode("shared", "paid"), "paid");
  assert.strictEqual(Review.publicSignupMode("free", "free"), "free");

  const presentation = Review.actionPresentation(trial, { win: {} });
  assert.strictEqual(presentation.kind, "paid");
  assert.ok(presentation.help.indexOf("not self-service") !== -1,
    "Standard trial offers explain the voucher or paid checkout requirement");

  // Free and Private offers remain unchanged.
  const free = Review.normalizeOffer({ id: "free", plan: "free", mode: "free" }, 0, {});
  assert.strictEqual(free.mode, "free");
  assert.strictEqual(free.trialRequiresCheckout, false);
  assert.strictEqual(Review.actionKind(free), "free");
  const quote = Review.normalizeOffer({ id: "pc", plan: "private-cloud", mode: "quote" }, 0, {});
  assert.strictEqual(Review.actionKind(quote), "quote");

  // Signup page offers only Free and Private Server; no self-service trial.
  const signupHtml = read("botui/ui/login/signup.html");
  assert.ok(signupHtml.indexOf('name="plan" value="free"') !== -1);
  assert.ok(signupHtml.indexOf('name="plan" value="private-cloud"') !== -1);
  assert.strictEqual(signupHtml.indexOf('name="plan" value="shared"'), -1,
    "Standard trial radio is not offered on public signup");

  // Backend admission rejects trial aliases with 402 and counts fallback-Free orgs.
  const hardeningRs = read("botserver/crates/botcloud/src/resume/hardening.rs");
  assert.ok(hardeningRs.indexOf("TrialRequiresCheckout") !== -1);
  assert.ok(hardeningRs.indexOf("standard-trial") !== -1);
  assert.ok(hardeningRs.indexOf("summarize_capacity_plan_rows") !== -1);
  const allocationRs = read("botserver/crates/botcloud/src/resume/allocation.rs");
  assert.ok(allocationRs.indexOf("FROM organizations o") !== -1);
  assert.ok(allocationRs.indexOf("NOT EXISTS") !== -1);
  const signupRs = read("botserver/crates/botcloud/src/api/signup.rs");
  assert.ok(signupRs.indexOf("trial_requires_checkout") !== -1);
  assert.ok(signupRs.indexOf("normalize_plan") !== -1);

  // Unverified expired/cancelled attempts delete owned directory identities.
  const cleanupRs = read("botserver/crates/botcloud/src/resume/cleanup.rs");
  assert.ok(cleanupRs.indexOf("cleanup_directory_identity_for_attempt") !== -1);
  assert.ok(cleanupRs.indexOf("sweep_unverified_signup_cleanup") !== -1);
  assert.ok(cleanupRs.indexOf("directory_identity") !== -1);
  const dirRs = read("botserver/crates/botcloud/src/resume/directory.rs");
  assert.ok(dirRs.indexOf("StatusCode::NOT_FOUND") !== -1);
  const resumeApi = read("botserver/crates/botcloud/src/api/signup_resume.rs");
  assert.ok(resumeApi.indexOf("spawn_directory_cleanup_if_due") !== -1);

  // Deterministic fixture mirrors the production snapshot composition.
  const fixture = JSON.parse(read("botserver/crates/botcloud/fixtures/signup_quota_4653.json"));
  assert.strictEqual(fixture.length, 32);
  const real = fixture.filter((row) => row.org_id !== "00000000-0000-0000-0000-000000000000");
  const shared = real.filter((row) => row.plan_key === "shared" && row.status === "trialing");
  assert.strictEqual(real.length, 31);
  assert.strictEqual(shared.length, 2);

  // Every locale carries both new keys with a non-empty translation.
  for (const locale of LOCALES) {
    const ftl = read("botlib/locales/" + locale + "/login.ftl");
    for (const key of [
      "signup-review-help-standard-trial",
      "signup-review-error-standard-trial"
    ]) {
      const match = new RegExp("^" + key + " = .+$", "m").exec(ftl);
      assert.ok(match, locale + " defines " + key);
    }
  }

  console.log("issue_4653_signup_quota_offline: PASS");
}

main();
