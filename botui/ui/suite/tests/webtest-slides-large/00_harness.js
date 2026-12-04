"use strict";

var fs = require("fs");
var path = require("path");
var vm = require("vm");

var REPO_DIR = path.resolve(__dirname, "..", "..", "..", "..", "..");
var SUITE_DIR = path.resolve(__dirname, "..", "..");
var PASS = 0;
var FAIL = 0;
var RESULTS = [];

function test(name, fn) {
  try {
    fn();
    PASS++;
    RESULTS.push({ name: name, status: "PASS" });
  } catch (error) {
    FAIL++;
    RESULTS.push({ name: name, status: "FAIL", error: error.message });
  }
}

function assert(condition, msg) {
  if (!condition) throw new Error(msg || "Assertion failed");
}

function assertEqual(actual, expected, msg) {
  if (actual !== expected) {
    throw new Error((msg || "values differ") + " :: <" + actual + "> != <" + expected + ">");
  }
}

function readFile(relPath) {
  return fs.readFileSync(path.join(SUITE_DIR, relPath), "utf8");
}

function readRepo(relPath) {
  return fs.readFileSync(path.join(REPO_DIR, relPath), "utf8");
}

function fileExists(relPath) {
  return fs.existsSync(path.join(REPO_DIR, relPath));
}

function deepEqual(a, b) {
  return JSON.stringify(a) === JSON.stringify(b);
}

function loadModules(relPaths, sandbox) {
  var context = vm.createContext(sandbox);
  relPaths.forEach(function (relPath) {
    vm.runInContext(readFile(relPath), context, { filename: relPath });
  });
  return context;
}

function note(text) {
  RESULTS.push({ name: "[NOTE] " + text, status: "NOTE" });
}

function report() {
  console.log("\n" + "=".repeat(70));
  console.log("SLIDES LARGE .PPTX LOAD PATH STATIC AUDIT (#2529)");
  console.log("=".repeat(70));
  RESULTS.forEach(function (result) {
    console.log("[" + result.status + "] " + result.name + (result.error ? " -- " + result.error : ""));
  });
  console.log("=".repeat(70));
  console.log("TOTAL: " + (PASS + FAIL) + " | PASS: " + PASS + " | FAIL: " + FAIL);
  console.log("NOTES: " + RESULTS.filter(function (r) { return r.status === "NOTE"; }).length);
  console.log("=".repeat(70));
  process.exitCode = FAIL > 0 ? 1 : 0;
}

function finish() {
  report();
}

module.exports = {
  fs,
  path,
  vm,
  REPO_DIR,
  SUITE_DIR,
  test,
  assert,
  assertEqual,
  readFile,
  readRepo,
  fileExists,
  deepEqual,
  loadModules,
  note,
  finish,
};
