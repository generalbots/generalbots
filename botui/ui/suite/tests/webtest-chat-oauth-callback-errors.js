"use strict";

const assert = require("assert");
const fs = require("fs");
const path = require("path");

const root = path.resolve(__dirname, "../../../..");
const source = fs.readFileSync(
  path.join(root, "botserver/crates/botintegrations/src/oauth/callback.rs"),
  "utf8"
);

const cancelBranch = source.indexOf("if let Some(error) = query.error {");
const callbackValidation = source.indexOf("let (code, signed) = match (query.code, query.state)");
const successRedirect = source.indexOf("Ok(Redirect::to(&return_to).into_response())");

assert.ok(cancelBranch >= 0, "provider cancellation/error has an explicit branch");
assert.match(source.slice(cancelBranch, callbackValidation), /StatusCode::BAD_REQUEST/);
assert.match(source.slice(cancelBranch, callbackValidation), /IntegrationError::Validation\(error\)/);
assert.ok(callbackValidation > cancelBranch, "code exchange follows error handling");
assert.ok(successRedirect > callbackValidation, "success redirect is after callback validation");

console.log("#3289 OAuth callback error/cancel contract passed");
