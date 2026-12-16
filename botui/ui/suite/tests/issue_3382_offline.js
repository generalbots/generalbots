"use strict";
/*
 * #3382 — reversible branch-level sample data for POS and the supported apps.
 *
 * No database, server, browser or cargo. The committed workflow is exercised
 * three ways offline:
 *   1. the deterministic UUID-v5 scope/tag contract is recomputed and compared
 *      with known ids for two branches;
 *   2. the inventory/source is parsed so every supported app maps to exactly
 *      one pack, blocked surfaces have no pack, and every seed insert is
 *      idempotent and registered in the branch/run ledger;
 *   3. the CLI, schema and purge rules are asserted as contracts: preview
 *      counts/dependencies, --yes, edited/referenced preservation, --force,
 *      status and audit columns.
 *
 * Run: node botui/ui/suite/tests/issue_3382_offline.js
 */
var fs = require("fs");
var path = require("path");
var crypto = require("crypto");
var h = require("./shared_ui_harness");
var test = h.test;
var assert = h.assert;

var ROOT = path.resolve(__dirname, "../../../..");
function repo(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

var inventory = repo("botserver/crates/botsampledata/src/branch/inventory.rs");
var seed = repo("botserver/crates/botsampledata/src/branch/seed.rs");
var store = repo("botserver/crates/botsampledata/src/branch/store.rs");
var cli = repo("botserver/crates/botsampledata/src/branch/cli.rs");
var moduleSource = repo("botserver/crates/botsampledata/src/branch/mod.rs");
var migration = repo("botserver/migrations/6.9.42-sample-data-registry/up.sql");
var mainBody = repo("botserver/src/main_body.rs");

function stringsOf(text) {
  var values = [];
  var match;
  var re = /"([^"]*)"/g;
  while ((match = re.exec(text))) values.push(match[1]);
  return values;
}

function modules() {
  var found = [];
  var re = /ModuleSpec\s*\{([\s\S]*?)\n\s{4}\},/g;
  var match;
  while ((match = re.exec(inventory))) {
    var body = match[1];
    var name = /name:\s*"([^"]+)"/.exec(body);
    var apps = /apps:\s*&\[([\s\S]*?)\]/.exec(body);
    var tables = /tables:\s*&\[([\s\S]*?)\]/.exec(body);
    var planned = /planned_rows:\s*(\d+)/.exec(body);
    assert(name && apps && tables && planned, "parsed module spec");
    found.push({
      name: name[1],
      apps: stringsOf(apps[1]),
      tables: stringsOf(tables[1]),
      planned: Number(planned[1])
    });
  }
  return found;
}

function appPacks() {
  var found = [];
  var re = /pack!\(\s*"([^"]+)"\s*,\s*"([^"]*)"\s*,\s*(Supported|Unsupported|Blocked)\s*,\s*"([^"]*)"\s*\)/g;
  var match;
  while ((match = re.exec(inventory))) {
    found.push({ app: match[1], module: match[2], status: match[3], reason: match[4] });
  }
  return found;
}

/* UUID v5 over the OID namespace, the same algorithm as Rust's new_v5. */
var OID_NAMESPACE = Buffer.from("6ba7b8129dad11d180b400c04fd430c8", "hex");
function uuid5(name) {
  var hash = crypto.createHash("sha1").update(OID_NAMESPACE)
    .update(Buffer.from(name, "utf8")).digest();
  var bytes = Buffer.from(hash.subarray(0, 16));
  bytes[6] = (bytes[6] & 0x0f) | 0x50;
  bytes[8] = (bytes[8] & 0x3f) | 0x80;
  var hex = bytes.toString("hex");
  return [hex.slice(0, 8), hex.slice(8, 12), hex.slice(12, 16),
    hex.slice(16, 20), hex.slice(20)].join("-");
}
function runId(branch) { return uuid5("gb-sample:run:" + branch); }
function rowId(branch, module, key) {
  return uuid5("gb-sample:" + branch + ":" + module + ":" + key);
}

var BRANCH = "70000000-0000-0000-0000-000000000003";
var OTHER = "70000000-0000-0000-0000-000000000099";

test("branch, module and key deterministically tag every sample row", function () {
  assert(moduleSource.indexOf("Uuid::new_v5(") >= 0, "ids are UUID v5");
  assert(moduleSource.indexOf("format!(\"{MARKER}:run:{branch_id}\")") >= 0,
    "the run id is derived from the branch");
  assert(moduleSource.indexOf("format!(\"{MARKER}:{branch_id}:{module}:{key}\")") >= 0,
    "the row id is derived from branch + module + key");
  assert(moduleSource.indexOf("Uuid::NAMESPACE_OID") >= 0,
    "the OID namespace is the shared namespace");
  assert(moduleSource.indexOf("pub fn run_id(branch_id: Uuid)") >= 0, "one run per branch");
  assert(moduleSource.indexOf("pub fn row_id(branch_id: Uuid, module: &str, key: &str)") >= 0,
    "row ids take the mandatory scope triple");

  assert(runId(BRANCH) === "0589fd50-847d-587b-9e72-271e1e84be63", "known run id");
  assert(rowId(BRANCH, "pos", "latte") === "add912f6-f31f-50ae-80b7-08dada505bd1",
    "known POS row id");
  assert(rowId(BRANCH, "products", "latte") === "db923250-43d0-5d73-86a2-1305a51cafd1",
    "the module is part of the id");
  assert(rowId(OTHER, "pos", "latte") !== rowId(BRANCH, "pos", "latte"),
    "the branch is part of the id");
  assert(rowId(BRANCH, "pos", "latte") === rowId(BRANCH, "pos", "latte"),
    "re-running a branch reuses the same row id");
  assert(moduleSource.indexOf("branch_id.simple().to_string()[..8]") >= 0,
    "visible sample identifiers carry a stable branch suffix");
});

test("re-running enable is idempotent and two branches never share rows", function () {
  var first = [runId(BRANCH)];
  var second = [runId(BRANCH)];
  ["pos", "products", "people", "calendar", "tickets", "billing"].forEach(function (module) {
    ["latte", "order-1", "customer-1", "event-1", "ticket-1", "invoice-1"].forEach(function (key) {
      first.push(rowId(BRANCH, module, key));
      second.push(rowId(BRANCH, module, key));
    });
  });
  assert(first.length === second.length, "same number of planned rows");
  first.forEach(function (id, index) { assert(id === second[index], "same id on rerun"); });

  var other = ["latte", "order-1", "customer-1", "event-1", "ticket-1", "invoice-1"].map(function (key) {
    return rowId(OTHER, "pos", key);
  });
  first.slice(1).forEach(function (id) {
    assert(other.indexOf(id) < 0, "branch B cannot collide with branch A");
  });
  assert(runId(OTHER) !== runId(BRANCH), "each branch has its own run row");
  assert(seed.indexOf("ON CONFLICT (id) DO NOTHING") >= 0,
    "seed inserts keep their deterministic id on rerun");
  assert(store.indexOf("ON CONFLICT (marker, branch_id) DO UPDATE") >= 0,
    "the run row is reused/reactivated for the same branch");
});

test("the inventory names every app and blocks every outbound surface", function () {
  var packs = appPacks();
  var names = packs.map(function (pack) { return pack.app; });
  assert(packs.length > 60, "the inventory covers the suite: " + packs.length);
  names.forEach(function (name) {
    assert(names.indexOf(name) === names.lastIndexOf(name), name + " appears once");
  });
  ["pos", "products", "people", "xrm", "calendar", "tickets", "billing"].forEach(function (app) {
    assert(names.indexOf(app) >= 0, "inventory includes " + app);
  });
  ["mail", "campaigns", "automations", "store"].forEach(function (app) {
    var pack = packs.filter(function (item) { return item.app === app; })[0];
    assert(pack, app + " is inventoried");
    assert(pack.status === "Blocked", app + " is blocked, not silently seeded");
    assert(pack.module === "", app + " has no module");
  });
  packs.forEach(function (pack) {
    if (pack.status === "Supported") {
      assert(pack.module.length > 0, pack.app + " names its pack");
    } else {
      assert(pack.module === "", pack.app + " cannot claim a pack");
    }
  });
});

test("supported packs map back to modules and unsupported apps do not", function () {
  var mods = modules();
  var packs = appPacks();
  var tableOwners = {};
  mods.forEach(function (module) {
    assert(module.name.length > 0, "module has a name");
    assert(module.planned > 0, module.name + " previews a nonzero plan");
    assert(module.apps.length > 0, module.name + " names an app");
    module.tables.forEach(function (table) {
      assert(/^[a-z0-9_]+$/.test(table), "safe table " + table);
      assert(!tableOwners[table], table + " is owned once");
      tableOwners[table] = module.name;
    });
    module.apps.forEach(function (app) {
      var pack = packs.filter(function (item) { return item.app === app; })[0];
      assert(pack, module.name + " names an inventoried app " + app);
      assert(pack.module === module.name, app + " maps to " + module.name);
      assert(pack.status === "Supported", app + " is supported");
    });
  });
  packs.filter(function (pack) {
    return pack.status !== "Supported";
  }).forEach(function (pack) {
    var match = mods.filter(function (module) {
      return module.apps.indexOf(pack.app) >= 0;
    })[0];
    assert(!match, pack.app + " must not be claimed by a seed pack");
  });
  var pos = mods.filter(function (module) { return module.name === "pos"; })[0];
  var products = mods.filter(function (module) { return module.name === "products"; })[0];
  assert(pos && pos.apps.indexOf("pos") >= 0, "POS has a pack");
  assert(pos.tables.indexOf("pos_products") >= 0 && pos.tables.indexOf("pos_orders") >= 0,
    "POS owns products and orders");
  assert(products.tables.indexOf("product_prices") >= 0 &&
    products.tables.indexOf("product_stock") >= 0,
    "the product pack owns prices and stock");
});

test("the POS pack includes products, prices, stock, customers, orders and a return", function () {
  assert(/"latte",\s*"LATTE",\s*"Sample Latte",\s*4\.50_f64,\s*40_i64/.test(seed),
    "seeded POS product and price");
  assert(/"croissant"/.test(seed) && /"beans"/.test(seed), "more seeded products");
  assert(seed.indexOf("sample-cash") >= 0, "the completed sale is marked sample");
  assert(seed.indexOf("'returned'") >= 0 && seed.indexOf("sample-return") >= 0,
    "a returned POS order is seeded");
  assert(seed.indexOf("-4.50") >= 0, "the return carries a negative total");
  assert(seed.indexOf("INSERT INTO pos_orders") >= 0, "orders are seeded");
  assert(seed.indexOf("INSERT INTO product_prices") >= 0, "prices are seeded");
  assert(seed.indexOf("INSERT INTO product_stock") >= 0, "stock is seeded");
  assert(seed.indexOf("INSERT INTO xrm_contacts") >= 0 &&
    seed.indexOf("ana.sample@example.com") >= 0, "sample customers are seeded");
  assert(/"customer-1",\s*"Ana"/.test(seed), "customer key is deterministic");
});

test("every seed insert is idempotent and registered in the branch/run ledger", function () {
  var inserts = [];
  var re = /"INSERT INTO (\w+)[\s\S]*?"/g;
  var match;
  while ((match = re.exec(seed))) inserts.push({ table: match[1], sql: match[0] });
  assert(inserts.length === 14, "all seed inserts are accounted for: " + inserts.length);
  inserts.forEach(function (insert) {
    assert(insert.sql.indexOf("ON CONFLICT") >= 0, insert.table + " insert is idempotent");
  });
  var ledgerCalls = (seed.match(/super::store::record_object\(/g) || []).length;
  assert(ledgerCalls === inserts.length,
    "every insert registers one owned row (" + ledgerCalls + "/" + inserts.length + ")");
  assert(migration.indexOf("CREATE TABLE IF NOT EXISTS sample_data_runs") >= 0,
    "the run table exists");
  assert(migration.indexOf("UNIQUE (marker, branch_id)") >= 0,
    "one run per marker and branch");
  assert(migration.indexOf("CREATE TABLE IF NOT EXISTS sample_data_objects") >= 0,
    "the object ledger exists");
  ["seed_run UUID NOT NULL", "branch_id UUID NOT NULL", "module TEXT NOT NULL",
    "table_name TEXT NOT NULL", "row_id UUID NOT NULL", "row_hash TEXT"].forEach(function (column) {
    assert(migration.indexOf(column) >= 0, "ledger column " + column);
  });
  assert(migration.indexOf("UNIQUE (table_name, row_id)") >= 0,
    "a row is registered at most once");
  assert(store.indexOf("INSERT INTO sample_data_objects") >= 0, "rows are registered on seed");
  assert(store.indexOf("ON CONFLICT (table_name, row_id) DO NOTHING") >= 0,
    "re-registering the same row is a no-op");
  assert(store.indexOf("SELECT md5(to_jsonb(t)::text) AS hash") >= 0,
    "the ledger records a content hash for conflict detection");
});

test("disable removes only this branch's registered rows and reports conflicts", function () {
  assert(store.indexOf(
    "SELECT id, table_name, row_id, row_hash FROM sample_data_objects \\\n         WHERE marker = $1 AND branch_id = $2") >= 0 ||
    /sample_data_objects[\s\S]{0,160}WHERE marker = \$1 AND branch_id = \$2/.test(store),
    "cleanup selects the marker and one branch");
  assert(store.indexOf("ledger.sort_by_key(|row| table_rank(&row.table_name))") >= 0,
    "children are attempted before parents");
  assert(store.indexOf("fn table_rank(table: &str) -> u8") >= 0 &&
    store.indexOf('"product_prices" | "product_stock" | "product_variations" => 0') >= 0,
    "dependent price/stock rows go first");
  assert(store.indexOf("!force && entry.row_hash.as_deref() != Some(hash.as_str())") >= 0,
    "an edited row is skipped unless --force is explicit");
  assert(store.indexOf('skipped.push(format!("edited: {}/{}"') >= 0,
    "edited rows are reported");
  assert(store.indexOf('skipped.push(format!(\n                    "referenced: {}/{} ({error})"') >= 0 ||
    /skipped\.push\(format!\([\s\S]{0,90}"referenced:/.test(store),
    "referenced rows are reported instead of forced");
  assert(store.indexOf("fn delete_row(conn: &mut PgConnection, table: &str, row_id: Uuid)") >= 0 &&
    store.indexOf('DELETE FROM {table} WHERE id = $1') >= 0,
    "deletion is by one registered id, never by name scan");
  assert(store.indexOf("fn safe_table(name: &str)") >= 0, "table identifiers are constrained");
  assert(store.indexOf('let status = if skipped.is_empty()') >= 0, "conflicts change the run status");
  assert(store.indexOf('"disabled_with_conflicts"') >= 0,
    "the operator can see a partial cleanup");
  assert(store.indexOf("DELETE FROM sample_data_objects WHERE id = $1") >= 0,
    "removed rows are retired from the ledger");
  assert(cli.indexOf("--force") >= 0, "the CLI exposes the explicit force override");
  var deletes = store.match(/DELETE FROM/g) || [];
  assert(deletes.length === 2, "cleanup has exactly two scoped deletes");
});

test("preview counts and dependencies, enable requires --yes, status audits actor", function () {
  ["preview", "enable", "disable", "status"].forEach(function (command) {
    assert(new RegExp('"' + command + '" =>').test(cli), "CLI command " + command);
  });
  assert(cli.indexOf("--branch needs a UUID") >= 0, "branch selection is explicit and validated");
  assert(cli.indexOf("Uuid::parse_str(value)") >= 0, "the branch must be a UUID");
  assert(cli.indexOf("if !options.yes") >= 0, "enable refuses without an explicit confirmation");
  assert(cli.indexOf("Refusing to seed branch") >= 0, "the refusal is explained");
  assert(cli.indexOf("module.planned_rows") >= 0, "preview prints planned rows");
  assert(cli.indexOf("module.tables.join(\", \")") >= 0,
    "preview prints module dependencies");
  assert(cli.indexOf("Unsupported apps are listed, not silently ignored") >= 0,
    "preview inventories unsupported apps");
  assert(cli.indexOf("PackStatus::Blocked") >= 0 && cli.indexOf("PackStatus::Unsupported") >= 0,
    "preview separates blocked and unsupported packs");
  assert(cli.indexOf("--actor") >= 0 && cli.indexOf('"cli".to_string()') >= 0,
    "the operator actor is selectable and defaults");
  assert(cli.indexOf("enabled_by: {}") >= 0 && cli.indexOf("disabled_by: {actor}") >= 0,
    "status prints who enabled and disabled the run");
  assert(cli.indexOf("banner: {}") >= 0, "status prints the demo banner");
  assert(moduleSource.indexOf("pub const BANNER") >= 0 &&
    moduleSource.indexOf("DEMO DATA: rows are tagged gb-sample") >= 0,
    "the demo banner is part of the committed contract");
  assert(mainBody.indexOf("botsampledata::branch::cli::run") >= 0,
    "the server dispatches `sampledata` to this CLI");
  assert(mainBody.indexOf("#[cfg(feature = \"sampledata\")]") >= 0,
    "the workflow is feature-gated");
});

h.finish();
