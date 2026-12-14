"use strict";

/*
 * #3592 — a placeholder must not be the only name of a field.
 *
 * These checks load the shipped `form-field-identity.js` against a small
 * offline DOM and prove the post-mount contract: existing labels are bound,
 * unlabeled fields in a field group get a persistent visible label, compact
 * controls get a localized aria-label, repeated fields are told apart, hidden
 * and file inputs stay untouched, and a locale/placeholder change refreshes
 * the name without duplicating the label.
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("./lib/mini_dom.js");

const ROOT = path.join(__dirname, "..", "..");
const SOURCE = path.join(ROOT, "botui/ui/suite/js/form-field-identity.js");

let passed = 0;
let failed = 0;

function check(condition, label) {
  if (condition) passed += 1;
  else {
    failed += 1;
    console.error("FAIL " + label);
  }
}

const document = createDocument();
document.readyState = "loading";
const sandbox = {
  window: null,
  document,
  console,
  String,
  Object,
  Array,
  Math,
  Date,
  JSON,
  Set,
  RegExp,
};
sandbox.window = sandbox;
sandbox.setTimeout = (fn) => { fn(); return 0; };
sandbox.requestAnimationFrame = (fn) => { fn(); return 0; };
vm.createContext(sandbox);
vm.runInContext(fs.readFileSync(SOURCE, "utf8"), sandbox, { filename: "form-field-identity.js" });

const fields = sandbox.GBFormFields;
check(!!fields && typeof fields.scan === "function", "module exposes GBFormFields.scan");

document.body.innerHTML = [
  '<form id="record">',
  '  <div class="form-group">',
  '    <label for="contact-name">Full name</label>',
  '    <input id="contact-name" name="name" placeholder="e.g. Maria">',
  "  </div>",
  '  <div class="form-group">',
  '    <input id="contact-email" name="email" placeholder="Email address">',
  "  </div>",
  '  <div class="form-group">',
  '    <input id="phone-a" name="phone" placeholder="Phone">',
  "  </div>",
  '  <div class="form-group">',
  '    <input id="phone-b" name="phone" placeholder="Phone">',
  "  </div>",
  '  <input id="search" type="search" placeholder="Search tickets">',
  '  <input id="hidden-one" type="hidden" name="secret" value="x">',
  '  <input id="file-one" type="file" name="upload">',
  '  <input id="submit-one" type="submit" value="Save">',
  '  <input id="check-one" type="checkbox" name="agree">',
  '  <div class="form-group">',
  '    <input id="required-one" required placeholder="Account number">',
  "  </div>",
  "</form>",
].join("\n");

fields.scan(document);

const nameInput = document.getElementById("contact-name");
const nameLabel = document.querySelector('label[for="contact-name"]');
check(nameLabel && nameLabel.textContent.trim() === "Full name", "existing label is kept for the named field");
check(fields.accessibleName(nameInput) === "Full name", "existing label is the accessible name");

const email = document.getElementById("contact-email");
const emailLabel = document.querySelector('label[for="contact-email"]');
check(!!emailLabel, "unlabeled field in a form-group gets a visible label");
check(emailLabel && emailLabel.textContent.trim() === "Email address", "generated label uses the localized placeholder text");
check(emailLabel && emailLabel.classList.contains("gb-form-field-label"), "generated label carries the shipped class");
check(emailLabel && emailLabel.getAttribute("for") === "contact-email", "generated label is bound to its own control");
check(fields.accessibleName(email) === "Email address", "generated label names the control after the placeholder disappears");
check(email.getAttribute("data-gb-form-identity") === "labeled", "generated identity is marked on the control");

const search = document.getElementById("search");
check(search.getAttribute("aria-label") === "Search tickets", "compact control gets a persistent aria-label");
check(search.getAttribute("data-gb-form-identity") === "compact", "compact identity is marked distinctly");
check(!document.querySelector('label[for="search"]'), "compact control does not gain a layout-breaking label");

const phoneA = document.querySelector('label[for="phone-a"]');
const phoneB = document.querySelector('label[for="phone-b"]');
check(phoneA && phoneB, "both repeated fields get labels");
check(phoneA && phoneB && phoneA.textContent.trim() === "Phone (1)", "first repeated field is numbered");
check(phoneA && phoneB && phoneB.textContent.trim() === "Phone (2)", "second repeated field is numbered");
check(phoneA && phoneA.getAttribute("for") === "phone-a" && phoneB && phoneB.getAttribute("for") === "phone-b",
  "each repeated label points at its own input");
check(fields.accessibleName(document.getElementById("phone-a")) !== fields.accessibleName(document.getElementById("phone-b")),
  "repeated fields do not share one accessible name");

check(!document.getElementById("hidden-one").hasAttribute("data-gb-form-identity"), "hidden input is skipped");
check(!document.getElementById("file-one").hasAttribute("data-gb-form-identity"), "file input is skipped");
check(!document.getElementById("submit-one").hasAttribute("data-gb-form-identity"), "submit input is skipped");
check(!document.getElementById("check-one").hasAttribute("data-gb-form-identity"), "checkbox is skipped");

const required = document.getElementById("required-one");
const requiredLabel = document.querySelector('label[for="required-one"]');
check(requiredLabel && requiredLabel.textContent.trim() === "Account number*", "required state stays visible beside the label");
check(requiredLabel && requiredLabel.querySelector(".gb-form-field-required"), "required marker is a separate aria-hidden span");
check(requiredLabel && requiredLabel.querySelector(".gb-form-field-required").getAttribute("aria-hidden") === "true",
  "required marker is not read as part of the name");

// Translation can arrive after the first mount: the placeholder text changes.
email.setAttribute("placeholder", "Endereco de e-mail");
search.setAttribute("placeholder", "Buscar tickets");
fields.scan(document);
check(document.querySelector('label[for="contact-email"]').textContent.trim() === "Endereco de e-mail",
  "generated label follows a late translation");
check(document.querySelectorAll('label[for="contact-email"]').length === 1,
  "a second scan does not duplicate the generated label");
check(search.getAttribute("aria-label") === "Buscar tickets", "compact aria-label follows a late translation");

// Typing empties the placeholder; the name must survive that moment.
email.value = "maria@example.com";
email.setAttribute("placeholder", "");
search.setAttribute("placeholder", "");
fields.scan(document);
check(fields.accessibleName(email) === "Endereco de e-mail", "visible label survives an empty placeholder");
check(search.getAttribute("aria-label") === "Buscar tickets", "compact name survives an empty placeholder");
check(email.value === "maria@example.com", "scanning the field does not touch its value");

// A label that belongs to another control must not be stolen.
document.body.innerHTML = '<div class="form-group"><label for="other">Other field</label>' +
  '<input id="orphan" placeholder="Orphan value"></div>';
fields.scan(document);
const orphan = document.getElementById("orphan");
const orphanLabel = document.querySelector('label[for="orphan"]');
check(fields.accessibleName(orphan) === "Orphan value", "wrong-for label is not reused as the field name");
check(orphanLabel && orphanLabel.textContent.trim() === "Orphan value", "collision produces a correct generated label");

console.log(passed + " passed, " + failed + " failed");
if (failed) process.exitCode = 1;
