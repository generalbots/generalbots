const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const root = path.resolve(__dirname, "..");
const app = fs.readFileSync(path.join(root, "src/ui_fragments/minutes_app.rs"), "utf8");
const forms = fs.readFileSync(path.join(root, "src/ui_fragments/minutes_app_forms.rs"), "utf8");
const meeting = fs.readFileSync(path.join(root, "src/ui_fragments/minutes_meeting.rs"), "utf8");

assert.match(app, /async fn actions\(headers: HeaderMap\)/);
assert.match(app, /minutes_actions WHERE branch_id = \$1/);
assert.match(app, /async fn templates\(headers: HeaderMap\)/);
assert.match(app, /botminutes::request_branch\(&headers, &mut conn\)\?/);
assert.match(app, /minutes::list_meetings\(headers\)\.await\?/);
assert.match(app, /minutes::list_signatures\(headers\)\.await\?/);
assert.match(app, /minutes::list_attendance\(headers, axum::extract::Path\(meeting_id\)\)\.await\?/);

assert.equal((forms.match(/botminutes::request_branch\(&headers, &mut conn\)\?/g) || []).length, 6,
    "every form read/write resolves verified branch");
assert.match(forms, /minutes_actions SET status = 'done' WHERE id = \$1 AND branch_id = \$2/);
assert.match(forms, /SELECT title, content, status FROM minutes_documents WHERE id = \$1 AND branch_id = \$2/);
assert.match(forms, /updated_at = NOW\(\) WHERE id = \$1 AND branch_id = \$2/);
assert.match(forms, /updated_at = NOW\(\) WHERE id = \$1 AND branch_id = \$4/);
assert.match(forms, /VALUES \(\$1, \$2, 'minutes', \$3, 1, NOW\(\), NOW\(\), \$4\)/);
assert.equal((forms.match(/if updated == 0/g) || []).length, 4,
    "every scoped update returns not found for a missing or foreign-branch row");

assert.match(meeting, /botminutes::request_branch\(&headers, &mut conn\)\?/);
assert.doesNotMatch(app + forms + meeting, /branch_from_claims/);
assert.doesNotMatch(app + forms + meeting, /branch[^\n]*unwrap_or_default/);

console.log("issue 4755 Minutes branch scope: PASS");
