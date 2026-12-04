"use strict";

const {
  test,
  readFile,
  allJsFiles,
} = require("./00_harness");


allJsFiles.forEach(function (f) {
  test("SYNTAX: " + f, function () {
    var src = readFile(f);
    try { new Function(src); } catch (e) {
      throw new Error("Syntax error: " + e.message);
    }
  });
});
