(function (files, settingsNames, modules, filename, test) {
  "use strict";

  // Paths are virtual repository paths. No adapter has access to the host filesystem.
  function normalize(path) {
    const components = [];
    for (const part of path.split("/")) {
      if (part === "..") components.pop();
      else if (part && part !== ".") components.push(part);
    }
    return "/" + components.join("/");
  }
  const path = {
    resolve(...parts) {
      let combined = "";
      for (const part of parts) {
        combined = part.startsWith("/") ? part : combined + "/" + part;
      }
      return normalize(combined);
    },
    join(...parts) { return normalize(parts.join("/")); },
    basename(name) { return name.slice(name.lastIndexOf("/") + 1); }
  };
  const dirname = filename.slice(0, filename.lastIndexOf("/"));
  const settings = path.join(dirname, "..", "settings");
  const own = (object, name) => Object.prototype.hasOwnProperty.call(object, name);
  const fs = {
    readFileSync(name, encoding) {
      if (encoding !== "utf8" || !own(files, name)) throw new Error("input unavailable");
      return files[name];
    },
    readdirSync(name) {
      if (name !== settings) throw new Error("directory unavailable");
      return settingsNames.slice();
    }
  };

  const contexts = new WeakSet();
  const vm = {
    createContext(box) { contexts.add(box); return box; },
    runInContext(source, box, options) {
      const name = options.filename;
      if (!contexts.has(box) || !own(modules, name) || files[name] !== source) {
        throw new Error("script unavailable");
      }
      const run = modules[name];
      return run(box.window, box.document, box.localStorage, box.sessionStorage,
        box.fetch, box.URL, box.Promise, box.JSON, box.Error, box.String,
        box.Number, box.Math, box.console);
    }
  };
  function require(name) {
    if (name === "fs") return fs;
    if (name === "path") return path;
    if (name === "vm") return vm;
    throw new Error("module unavailable");
  }

  // The two modules only read .hostname when confirming a model endpoint.
  class URL {
    constructor(value) {
      const host = /^https?:\/\/(?:[^\s/?#@]+@)?(\[[0-9a-f:.]+\]|[^\s/:?#@]+)(?::[0-9]+)?(?:[/?#]|$)/i
        .exec(String(value).trim());
      if (!host) throw new TypeError("invalid model endpoint");
      this.hostname = host[1].toLowerCase();
    }
  }

  const pending = [];
  function setImmediate(run) { pending.push(run); }

  let passed = 0;
  let failed = 0;
  let crashed = false;
  let totals;
  const process = Object.create(null);
  const console = {
    log(message) {
      // Assertion details may contain complete request bodies. Keep only counts.
      if (typeof message !== "string") return;
      if (message.startsWith("[PASS] ")) passed++;
      if (message.startsWith("[FAIL] ")) failed++;
      const match = /^TOTAL: (\d+) \| PASS: (\d+) \| FAIL: (\d+)$/.exec(message);
      if (match) {
        if (totals) crashed = true;
        totals = match.slice(1).map(Number);
      }
    },
    error() { crashed = true; }
  };

  test(require, filename, dirname, console, process, setImmediate, URL);
  return {
    step() {
      if (pending.length === 0) return false;
      const run = pending.shift();
      run();
      return true;
    },
    report() {
      const complete = Boolean(totals && totals[0] === passed + failed &&
        totals[1] === passed && totals[2] === failed &&
        process.exitCode === (failed === 0 ? 0 : 1));
      return { passed, failed, crashed, complete };
    }
  };
})
