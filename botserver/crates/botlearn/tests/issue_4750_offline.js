"use strict";
// Run with Node 22.13+. Exercise the backend's bound SQL in memory.
// This checks query semantics, not PostgreSQL locking or Diesel bindings.
const assert = require("node:assert/strict");
const { readFileSync } = require("node:fs");
const { join } = require("node:path");
const { DatabaseSync } = require("node:sqlite");
const read = file => readFileSync(join(__dirname, file), "utf8");
const migration = read("../../../migrations/6.0.5-01-learn/up.sql");
const db = new DatabaseSync(":memory:");
for (const table of ["learn_courses", "learn_quizzes", "learn_quiz_attempts",
  "learn_certificates", "learn_paths", "learn_path_courses",
  "learn_lessons", "learn_user_progress", "learn_course_assignments"]) {
  const block = migration.split("CREATE TABLE IF NOT EXISTS " + table + " (")[1].split("\n);")[0];
  const columns = [...block.matchAll(/^    (\w+)\s+([A-Z]+)\b/gm)]
    .filter(([, name]) => name !== "CONSTRAINT").map(([, name]) => name);
  db.exec("CREATE TABLE " + table + " (" + columns.join(",") + ", PRIMARY KEY(id))");
}

function query(module, prefix) {
  const source = read("../src/durability/" + module + ".rs");
  const match = [...source.matchAll(/diesel::sql_query\(\s*"([^"]+)"/g)]
    .find(([, sql]) => sql.startsWith(prefix));
  assert.ok(match, prefix);
  const sql = match[1].replace(/\\\n\s*/g, " ").replace(/::(?:bigint|int)\b/g, "").replace(/\$(\d+)/g, "?$1");
  const statement = db.prepare(sql);
  const params = args => Object.fromEntries(args.map((value, i) => [String(i + 1), value]));
  return {
    all: (...args) => statement.all(params(args)),
    run: (...args) => statement.run(params(args)),
  };
}

const certificates = query("completion", "SELECT cert.id");
const paths = query("journey", "SELECT p.id");
const events = query("journey", "WITH visible");
const eligibility = query("assessments", "SELECT count(*)");
const reserve = query("assessments", "INSERT INTO learn_quiz_attempts");
const save = query("assessments", "UPDATE learn_quiz_attempts");
const latest = query("assessments", "SELECT id, attempt_number");
db.exec(`
  INSERT INTO learn_courses(id,title,is_published,organization_id) VALUES
    ('a','First',1,'one'),('b','Second',1,NULL),('c','Private',1,'two'),('d','Draft',0,'one');
  INSERT INTO learn_paths(id,name,is_published,organization_id) VALUES
    ('p','Path',1,'one'),('r','Restricted',1,'one'),('h','Hidden',0,'one'),('x','Other',1,'two');
  INSERT INTO learn_path_courses(path_id,course_id,course_order,is_required) VALUES
    ('p','b',2,1),('p','a',1,1),('p','d',3,0),('r','a',1,1),('r','c',2,1),
    ('h','b',1,1),('x','b',1,1);
  INSERT INTO learn_quizzes(id,course_id) VALUES ('q1','a'),('q2','a'),('q3','c');
  INSERT INTO learn_certificates(id,user_id,course_id,issued_at) VALUES
    ('cert1','alice','a',10),('cert2','bob','b',15),('cert3','alice','c',5);
`);
assert.deepEqual(certificates.all("alice", "one").map(row => row.id), ["cert1"]);
assert.deepEqual(certificates.all("alice", "two").map(row => row.id), ["cert3"]);
assert.deepEqual(certificates.all("bob", null).map(row => row.id), ["cert2"]);
assert.deepEqual(certificates.all("alice", null), []);
const steps = user => paths.all(user, "one").map(row => [row.course_id, row.completed]);
assert.deepEqual(steps("alice"), [["a", 1], ["b", 0]]);
assert.deepEqual(steps("bob"), [["a", 0], ["b", 1]]);
assert.deepEqual(paths.all("alice", null), []);
const awards = user => events.all(user, "one").map(row => [row.action, row.earned_at]);
assert.deepEqual(awards("alice"), [["course_complete", 10]]);
const grade = (user, course) => {
  const [row] = eligibility.all(user, course);
  return row.ready ? row.score : null;
};
assert.equal(grade("alice", "b"), 100);
assert.equal(grade("alice", "a"), null);
reserve.run("first", "q1", "alice", 1, 20);
assert.equal(latest.all("alice", "q1")[0].max_score, 0);
assert.equal(grade("alice", "a"), null);
save.run("first", 2, 10, 0, "{}", 21, 1);
reserve.run("second", "q1", "alice", 2, 22);
save.run("second", 8, 10, 1, "{}", 23, 1);
assert.equal(latest.all("alice", "q1")[0].attempt_number, 2);
assert.deepEqual(latest.all("bob", "q1"), []);
reserve.run("other", "q2", "bob", 1, 24);
save.run("other", 10, 10, 1, "{}", 25, 1);
assert.equal(grade("alice", "a"), null);
assert.equal(grade("bob", "a"), null);
reserve.run("third", "q2", "alice", 1, 26);
save.run("third", 10, 10, 1, "{}", 27, 1);
assert.equal(grade("alice", "a"), 90);
const earned = awards("alice");
assert.deepEqual(earned[0], ["course_complete", 10]);
assert.deepEqual(earned.slice(1).sort(), [["all_quizzes_passed", 27], ["quiz_perfect", 27]]);
assert.deepEqual(awards("bob"), [["course_complete", 15], ["quiz_perfect", 25]]);
// The sample pack binds organization_id to a branch, not its owning org.
const scope = read("../src/durability/mod.rs").split("pub fn workspace_from_headers")[1]
  .split("pub fn progress_percent")[0];
assert.match(scope, /branch_from_claims\(headers\)[\s\S]*?or_else\(\|\| tenant::branch_from_request\(headers, conn\)\)/);
assert.doesNotMatch(scope, /org_from_|headers\.get/);
const publish = read("../src/durability/catalog.rs").split("pub fn publish_course")[1]
  .split("pub fn lessons_for_course")[0];
assert.match(publish, /organization_id.eq\(Some\(workspace\)\)/);
assert.match(publish, /created_by.eq\(Some\(user_id\)\)/);
assert.doesNotMatch(publish, /is_null/);
const tenant = read("../../botsecurity-core/src/tenant.rs").split("pub fn branch_from_request")[1];
const branchSql = tenant.match(/diesel::sql_query\(\s*"([^"]+)"/)[1].replace(/\\\n\s*/g, " ");
db.exec(`
  CREATE TABLE branches(id TEXT, org_id TEXT, is_active INTEGER, created_at INTEGER);
  INSERT INTO branches VALUES ('other','other-org',1,0),('disabled','acme',0,1),
    ('uat','acme',1,2),('later','acme',1,3);
`);
const lookup = db.prepare(branchSql.replace("$1", "?"));
const branch = lookup.get("acme").id;
assert.equal(branch, "uat");
assert.equal(lookup.get("unknown"), undefined);
assert.equal(lookup.get(null), undefined);

const pack = read("../../botsampledata/src/branch/learn.rs");
function seed() {
  let inserted = 0;
  for (const [, keys, refs, sql] of pack.matchAll(/keys: &\[([^\]]*)\],\s*refs: &\[([^\]]*)\],\s*sql: r#"([^"]+)"#/g)) {
    const params = [...JSON.parse("[" + keys + "]"), ...JSON.parse("[" + refs + "]")]
      .map(key => key === "branch" ? branch : key === "user" ? "owner" : "uat-" + key);
    const query = sql.replace(/jsonb_build_/g, "json_").replace(/\$(\d+)/g, "?$1");
    inserted += db.prepare(query).all(Object.fromEntries(params.map((value, i) => [i + 1, value]))).length;
  }
  return inserted;
}
assert.equal(seed(), 21);
assert.equal(seed(), 0);
assert.equal(paths.all("owner", "acme").length, 0);
assert.equal(paths.all("owner", "later").length, 0);
assert.deepEqual(paths.all("owner", branch).map(step => step.completed), [1, 0, 0]);
assert.deepEqual(paths.all("peer", branch).map(step => step.completed), [0, 0, 0]);
assert.equal(certificates.all("owner", branch).length, 1);
assert.equal(certificates.all("peer", branch).length, 0);
assert.equal(latest.all("owner", "uat-privacy-quiz")[0].passed, 1);
assert.equal(latest.all("peer", "uat-privacy-quiz").length, 0);
assert.equal(events.all("owner", branch).length, 3);
assert.equal(events.all("peer", branch).length, 0);
const hours = query("progress", "SELECT COALESCE(SUM");
assert.equal(hours.all("owner", branch)[0].minutes, 20);
assert.equal(hours.all("peer", branch)[0].minutes, 0);
assert.equal(hours.all("owner", "other")[0].minutes, 0);
console.log("Learn #4750 branch lookup and 21-row sample owner/peer isolation PASS");
db.close();
console.log("Learn #4750 offline SQL: attempt persistence, eligibility, awards and path isolation PASS");
