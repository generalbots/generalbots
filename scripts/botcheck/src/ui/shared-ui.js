((harnessSource, caseSource, readFixture) => {
  "use strict";

  const dirname = "/botcheck-suite/tests";
  const normalize = (input) => {
    const parts = [];
    for (const part of input.split("/")) {
      if (part === "..") parts.pop();
      else if (part !== "" && part !== ".") parts.push(part);
    }
    return "/" + parts.join("/");
  };
  const path = Object.freeze({
    join: (...parts) => normalize(parts.join("/")),
    resolve: (...parts) => {
      let resolved = "/";
      for (const part of parts) {
        resolved = part.startsWith("/") ? part : resolved + "/" + part;
      }
      return normalize(resolved);
    },
  });
  const fs = Object.freeze({
    readFileSync(filename, encoding) {
      if (encoding !== "utf8") throw new Error("suite fixtures require utf8 encoding");
      return readFixture(filename);
    },
  });
  const vm = Object.freeze({
    createContext() { throw new Error("VM fixtures are unavailable for static UI cases"); },
  });

  const lines = [];
  const console = Object.freeze({ log: (line) => lines.push(String(line).slice(0, 2048)) });
  let status;
  const process = Object.freeze({ exit: (code) => { status = code; } });
  const harnessModule = { exports: {} };
  function requireHarness(name) {
    if (name === "fs") return fs;
    if (name === "path") return path;
    if (name === "vm") return vm;
    throw new Error("unsupported shared harness module: " + name);
  }
  new Function("require", "module", "__dirname", "console", "process", harnessSource)(
    requireHarness, harnessModule, dirname, console, process,
  );

  const harness = harnessModule.exports;
  let finished = false;
  let activeTests = 0;
  let assertions = 0;
  const exposed = Object.freeze({
    ...harness,
    assert(condition, message) {
      harness.assert(condition, message);
      if (activeTests !== 0) assertions += 1;
    },
    test(name, fn) {
      if (finished) throw new Error("shared UI test registered after finish");
      harness.test(name, () => {
        activeTests += 1;
        try {
          const result = fn();
          if (result && typeof result.then === "function") {
            return Promise.resolve(result).finally(() => { activeTests -= 1; });
          }
          activeTests -= 1;
          return result;
        } catch (error) {
          activeTests -= 1;
          throw error;
        }
      });
    },
    finish() {
      if (finished) throw new Error("shared UI finish was called twice");
      finished = true;
      harness.finish();
    },
  });
  function requireCase(name) {
    if (name === "./shared_ui_harness") return exposed;
    if (name === "fs") return fs;
    if (name === "path") return path;
    throw new Error("unsupported shared UI case module: " + name);
  }
  const body = caseSource.replace(/^#![^\r\n]*/, "");
  new Function("require", "__dirname", "console", body)(requireCase, dirname, console);

  return () => {
    if (!finished || status === undefined || activeTests !== 0) {
      throw new Error("shared UI case did not complete h.finish()");
    }
    if (status !== 0) throw new Error(lines.join("\n"));
    if (assertions === 0) throw new Error("shared UI case ran no assertions");
    return lines.join("\n").trimEnd();
  };
})
