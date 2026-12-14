#!/usr/bin/env node
"use strict";

/*
 * #3598 — one money contract from price list to receipt.
 *
 * The shared contract is `botui/ui/suite/js/gb-money.js`: exact amount plus an
 * explicit ISO 4217 currency, locale only changes presentation, missing values
 * are unavailable (never zero), ambiguous symbols show the code, and mixed
 * currencies are grouped rather than added.
 *
 * This test executes that module and the Retail metric formatter in a VM, then
 * pins that POS/Retail route their amounts through it instead of hardcoding
 * `$` / `en-US` / `USD`.
 *
 * Run: node botui/ui/suite/tests/issue_3598_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
let passed = 0;
function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}

function load(retail) {
  const sandbox = {
    Intl: Intl,
    console: console,
    document: { documentElement: { lang: "en" } },
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(fs.readFileSync(path.join(ROOT, "botui/ui/suite/js/gb-money.js"), "utf8"),
    sandbox, { filename: "gb-money.js" });
  if (retail) {
    vm.runInContext(fs.readFileSync(path.join(ROOT, "botui/ui/suite/retail/retail-metrics.js"), "utf8"),
      sandbox, { filename: "retail-metrics.js" });
  }
  return sandbox;
}

const money = load(true);
const GBMoney = money.GBMoney;
check(!!GBMoney && typeof GBMoney.format === "function", "the shared money contract is committed");

/* Same amount, two locales: presentation changes, the amount does not. */
const en = GBMoney.format({ amount: "1234.50", currency: "BRL" }, { locale: "en-US" });
const pt = GBMoney.format({ amount: "1234.50", currency: "BRL" }, { locale: "pt-BR" });
check(pt !== en, "two locales present the same amount differently");
check(en.replace(/[^0-9]/g, "") === "123450" && pt.replace(/[^0-9]/g, "") === "123450",
  "locale never converts or truncates the amount");

/* Explicit currency, and ambiguous symbols carry the code. */
check(/USD/.test(GBMoney.format({ amount: "12.30", currency: "USD" }, { locale: "en-US" })),
  "an ambiguous currency shows its ISO code");
check(/BRL/.test(GBMoney.format({ amount: "12.30", currency: "BRL" }, { locale: "pt-BR" })) ||
  /R\$/.test(GBMoney.format({ amount: "12.30", currency: "BRL" }, { locale: "pt-BR" })),
  "BRL is unambiguous in pt-BR");

/* Missing currency/amount is unavailable; a real zero is zero. */
check(GBMoney.format({ amount: "12.30" }) === "\u2014", "a missing currency is unavailable, not zero");
check(GBMoney.format({ currency: "USD" }) === "\u2014", "a missing amount is unavailable, not zero");
check(/0/.test(GBMoney.format({ amount: 0, currency: "BRL" }, { locale: "pt-BR" })) &&
  GBMoney.format({ amount: 0, currency: "BRL" }) !== "\u2014", "an explicit zero renders as zero");

/* Mixed currencies are grouped, never silently added. */
const mixed = GBMoney.sum([{ amount: "10.00", currency: "USD" }, { amount: "20.00", currency: "BRL" }]);
check(mixed && mixed.mixed === true && Array.isArray(mixed.groups) && mixed.groups.length === 2,
  "mixed currencies stay separate instead of being added");
check(!("amount" in mixed) || mixed.amount == null, "no exchange rate is invented for a mixed total");

/* Fractional and negative values round-trip without drift. */
check(GBMoney.format({ amount: "-0.05", currency: "BRL" }, { locale: "pt-BR" }).includes("0,05") ||
  GBMoney.format({ amount: "-0.05", currency: "BRL" }, { locale: "pt-BR" }).includes("0.05"),
  "a negative fractional amount keeps both digits");
check(GBMoney.formatMinor(-5, "BRL", { locale: "pt-BR" }).includes("0,05") ||
  GBMoney.formatMinor(-5, "BRL", { locale: "pt-BR" }).includes("0.05"),
  "minor units preserve the fraction");

/* Retail metrics go through the contract and keep missing distinct from zero. */
const metrics = money.GBRetailMetrics;
check(typeof metrics.money === "function", "Retail exposes its metric formatter");
check(metrics.money(null) === "\u2014", "Retail shows unavailable for a missing reading");
check(metrics.money(0) !== "\u2014", "Retail shows a real zero as zero");
check(metrics.money(1234.5, "BRL") === GBMoney.format({ amount: 1234.5, currency: "BRL" }),
  "Retail delegates to the shared money contract");

/* POS routes through the same contract instead of en-US/USD. */
const pos = fs.readFileSync(path.join(ROOT, "botui/ui/suite/pos/pos.js"), "utf8");
check(/GBMoney\.format/.test(pos), "POS formats through GBMoney.format");
check(!/Intl\.NumberFormat\('en-US', \{ style: 'currency', currency: 'USD' \}\)/.test(pos),
  "POS no longer hardcodes en-US/USD");
check(/state\.currency/.test(pos), "POS passes the configured currency to the formatter");

/* Retail no longer prefixes a bare dollar sign. */
const retail = fs.readFileSync(path.join(ROOT, "botui/ui/suite/retail/retail-metrics.js"), "utf8");
check(!/return number === null \? DASH : "\$"/.test(retail),
  "Retail no longer prints a bare dollar sign");
check(/GBMoney/.test(retail), "Retail uses the shared money contract");

console.log("issue #3598 offline: PASS (" + passed + " checks)");
