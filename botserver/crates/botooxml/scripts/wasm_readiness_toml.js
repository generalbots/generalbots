"use strict";

// Minimal TOML parser for Cargo.toml / Cargo.lock (no external packages).

function isObject(value) {
  return value !== null && typeof value === "object" && !Array.isArray(value);
}

function parseToml(text) {
  let index = 0;
  const length = text.length;
  const root = {};
  let current = root;

  if (text.charCodeAt(0) === 0xfeff) index = 1;

  function parseError(message) {
    throw new Error(`TOML parse error at offset ${index}: ${message}`);
  }

  function startsWith(token) {
    return text.startsWith(token, index);
  }

  function skipInlineWhitespace() {
    while (index < length && (text[index] === " " || text[index] === "\t")) {
      index += 1;
    }
  }

  function skipComment() {
    if (text[index] === "#") {
      while (index < length && text[index] !== "\n") index += 1;
    }
  }

  function skipWhitespaceAndComments() {
    while (index < length) {
      const ch = text[index];
      if (ch === " " || ch === "\t" || ch === "\r" || ch === "\n") {
        index += 1;
        continue;
      }
      if (ch === "#") {
        skipComment();
        continue;
      }
      break;
    }
  }

  function expectLineEnd() {
    skipInlineWhitespace();
    skipComment();
    if (index >= length) return;
    if (text[index] === "\r") {
      if (text[index + 1] !== "\n") parseError("bare carriage return");
      index += 1;
    }
    if (text[index] === "\n") {
      index += 1;
      return;
    }
    parseError(`unexpected character ${JSON.stringify(text[index])}`);
  }

  function parseUnicodeEscape(width) {
    const hex = text.slice(index, index + width);
    if (hex.length !== width || !/^[0-9A-Fa-f]+$/.test(hex)) {
      parseError("invalid unicode escape");
    }
    index += width;
    const codePoint = Number.parseInt(hex, 16);
    try {
      return String.fromCodePoint(codePoint);
    } catch (_) {
      parseError("invalid unicode code point");
    }
  }

  function parseBasicString() {
    if (text[index] !== '"') parseError("expected basic string");
    index += 1;
    let out = "";
    while (index < length) {
      const ch = text[index];
      if (ch === '"') {
        index += 1;
        return out;
      }
      if (ch === "\n" || ch === "\r") parseError("newline in basic string");
      if (ch === "\\") {
        index += 1;
        if (index >= length) parseError("unterminated escape");
        const escape = text[index];
        index += 1;
        switch (escape) {
          case "b": out += "\b"; break;
          case "t": out += "\t"; break;
          case "n": out += "\n"; break;
          case "f": out += "\f"; break;
          case "r": out += "\r"; break;
          case '"': out += '"'; break;
          case "\\": out += "\\"; break;
          case "u": out += parseUnicodeEscape(4); break;
          case "U": out += parseUnicodeEscape(8); break;
          default: parseError(`invalid escape \\${escape}`);
        }
        continue;
      }
      out += ch;
      index += 1;
    }
    parseError("unterminated basic string");
  }

  function parseLiteralString() {
    if (text[index] !== "'") parseError("expected literal string");
    index += 1;
    const start = index;
    while (index < length && text[index] !== "'") {
      if (text[index] === "\n" || text[index] === "\r") {
        parseError("newline in literal string");
      }
      index += 1;
    }
    if (index >= length) parseError("unterminated literal string");
    const value = text.slice(start, index);
    index += 1;
    return value;
  }

  function parseMultilineBasicString() {
    index += 3;
    if (text[index] === "\r" && text[index + 1] === "\n") index += 2;
    else if (text[index] === "\n") index += 1;
    let out = "";
    while (index < length) {
      if (startsWith('"""')) {
        index += 3;
        return out;
      }
      const ch = text[index];
      if (ch === "\\") {
        index += 1;
        if (index >= length) parseError("unterminated escape");
        const escape = text[index];
        index += 1;
        switch (escape) {
          case "b": out += "\b"; break;
          case "t": out += "\t"; break;
          case "n": out += "\n"; break;
          case "f": out += "\f"; break;
          case "r": out += "\r"; break;
          case '"': out += '"'; break;
          case "\\": out += "\\"; break;
          case "u": out += parseUnicodeEscape(4); break;
          case "U": out += parseUnicodeEscape(8); break;
          case "\r":
            if (text[index] === "\n") index += 1;
            while (index < length && (text[index] === " " || text[index] === "\t" ||
              text[index] === "\r" || text[index] === "\n")) {
              index += 1;
            }
            break;
          case "\n":
            while (index < length && (text[index] === " " || text[index] === "\t" ||
              text[index] === "\r" || text[index] === "\n")) {
              index += 1;
            }
            break;
          default: parseError(`invalid escape \\${escape}`);
        }
        continue;
      }
      out += ch;
      index += 1;
    }
    parseError("unterminated multiline basic string");
  }

  function parseMultilineLiteralString() {
    index += 3;
    if (text[index] === "\r" && text[index + 1] === "\n") index += 2;
    else if (text[index] === "\n") index += 1;
    const start = index;
    while (index < length) {
      if (startsWith("'''")) {
        const value = text.slice(start, index);
        index += 3;
        return value;
      }
      index += 1;
    }
    parseError("unterminated multiline literal string");
  }

  function parseKeySegment() {
    skipInlineWhitespace();
    if (index >= length) parseError("expected key");
    const ch = text[index];
    if (ch === '"') {
      if (startsWith('"""')) parseError("multiline key");
      return parseBasicString();
    }
    if (ch === "'") {
      if (startsWith("'''")) parseError("multiline key");
      return parseLiteralString();
    }
    const start = index;
    while (index < length && /[A-Za-z0-9_-]/.test(text[index])) index += 1;
    if (index === start) parseError("expected key");
    return text.slice(start, index);
  }

  function parseKeyPath() {
    const parts = [parseKeySegment()];
    while (true) {
      skipInlineWhitespace();
      if (text[index] !== ".") break;
      index += 1;
      parts.push(parseKeySegment());
    }
    return parts;
  }

  function assign(target, keyPath, value) {
    let node = target;
    for (let part = 0; part < keyPath.length - 1; part += 1) {
      const key = keyPath[part];
      if (!Object.prototype.hasOwnProperty.call(node, key)) {
        node[key] = {};
      } else if (!isObject(node[key])) {
        parseError(`cannot extend inline key ${keyPath.join(".")}`);
      }
      node = node[key];
    }
    const last = keyPath[keyPath.length - 1];
    if (Object.prototype.hasOwnProperty.call(node, last)) {
      parseError(`duplicate key ${keyPath.join(".")}`);
    }
    node[last] = value;
  }

  function resolveParent(keyPath) {
    let node = root;
    for (const key of keyPath) {
      if (!Object.prototype.hasOwnProperty.call(node, key)) node[key] = {};
      const next = node[key];
      if (Array.isArray(next)) {
        if (next.length === 0) parseError(`empty table array ${key}`);
        node = next[next.length - 1];
      } else if (isObject(next)) {
        node = next;
      } else {
        parseError(`cannot descend into ${key}`);
      }
    }
    return node;
  }

  function openTable(keyPath, isArray) {
    const parent = resolveParent(keyPath.slice(0, -1));
    const last = keyPath[keyPath.length - 1];
    if (isArray) {
      if (!Object.prototype.hasOwnProperty.call(parent, last)) parent[last] = [];
      if (!Array.isArray(parent[last])) parseError(`table ${last} is not an array`);
      const entry = {};
      parent[last].push(entry);
      return entry;
    }
    if (!Object.prototype.hasOwnProperty.call(parent, last)) parent[last] = {};
    if (!isObject(parent[last])) parseError(`table ${last} is not a table`);
    return parent[last];
  }

  function parseValue() {
    skipInlineWhitespace();
    if (index >= length) parseError("expected value");
    const ch = text[index];
    if (ch === '"') {
      if (startsWith('"""')) return parseMultilineBasicString();
      return parseBasicString();
    }
    if (ch === "'") {
      if (startsWith("'''")) return parseMultilineLiteralString();
      return parseLiteralString();
    }
    if (ch === "[") return parseArray();
    if (ch === "{") return parseInlineTable();

    const start = index;
    while (index < length && !/[ \t\r\n,\]\}#]/.test(text[index])) index += 1;
    const token = text.slice(start, index);
    if (token === "true") return true;
    if (token === "false") return false;
    if (token.length === 0) parseError("expected value");

    if (/^[+-]?(?:\d[\d_]*)(?:\.\d[\d_]*)?(?:[eE][+-]?\d+)?$/.test(token) ||
        /^0x[0-9A-Fa-f_]+$/.test(token) || /^0o[0-7_]+$/.test(token) ||
        /^0b[01_]+$/.test(token)) {
      const cleaned = token.replace(/_/g, "");
      if (/^0x/i.test(cleaned)) return Number.parseInt(cleaned.slice(2), 16);
      if (/^0o/i.test(cleaned)) return Number.parseInt(cleaned.slice(2), 8);
      if (/^0b/i.test(cleaned)) return Number.parseInt(cleaned.slice(2), 2);
      if (!/[.eE]/.test(cleaned)) return Number.parseInt(cleaned, 10);
      return Number(cleaned);
    }
    if (/^\d{4}-\d{2}-\d{2}/.test(token)) return token;
    parseError(`unsupported value ${JSON.stringify(token)}`);
  }

  function parseArray() {
    index += 1;
    const values = [];
    while (true) {
      skipWhitespaceAndComments();
      if (index >= length) parseError("unterminated array");
      if (text[index] === "]") {
        index += 1;
        return values;
      }
      values.push(parseValue());
      skipWhitespaceAndComments();
      if (index >= length) parseError("unterminated array");
      if (text[index] === ",") {
        index += 1;
        continue;
      }
      if (text[index] === "]") {
        index += 1;
        return values;
      }
      parseError("expected ',' or ']' in array");
    }
  }

  function parseInlineTable() {
    index += 1;
    const table = {};
    skipInlineWhitespace();
    if (text[index] === "}") {
      index += 1;
      return table;
    }
    while (true) {
      skipInlineWhitespace();
      const keyPath = parseKeyPath();
      skipInlineWhitespace();
      if (text[index] !== "=") parseError("expected '=' in inline table");
      index += 1;
      skipInlineWhitespace();
      assign(table, keyPath, parseValue());
      skipInlineWhitespace();
      if (text[index] === ",") {
        index += 1;
        continue;
      }
      if (text[index] === "}") {
        index += 1;
        return table;
      }
      parseError("expected ',' or '}' in inline table");
    }
  }

  while (true) {
    skipWhitespaceAndComments();
    if (index >= length) break;
    if (text[index] === "[") {
      if (text[index + 1] === "[") {
        index += 2;
        const keyPath = parseKeyPath();
        skipInlineWhitespace();
        if (!startsWith("]]")) parseError("expected ']]'");
        index += 2;
        expectLineEnd();
        current = openTable(keyPath, true);
      } else {
        index += 1;
        const keyPath = parseKeyPath();
        skipInlineWhitespace();
        if (text[index] !== "]") parseError("expected ']'");
        index += 1;
        expectLineEnd();
        current = openTable(keyPath, false);
      }
      continue;
    }
    const keyPath = parseKeyPath();
    skipInlineWhitespace();
    if (text[index] !== "=") parseError("expected '=' after key");
    index += 1;
    skipInlineWhitespace();
    assign(current, keyPath, parseValue());
    expectLineEnd();
  }
  return root;
}

module.exports = { parseToml };
