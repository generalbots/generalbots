"use strict";

// #4837 — formula-input worker. Prefer the shipped Rust/WASM artifact, then
// fall back to the bounded JS mirror when the binary is unavailable. This
// worker only returns an unsaved edit; the editor commits through the normal
// cell write path.
const MAX_INPUT_UNITS = 32767;
const CANONICAL_ERRORS = [
  "#DIV/0!", "#N/A", "#NAME?", "#NULL!", "#NUM!", "#REF!", "#VALUE!", "#SPILL!",
  "#CALC!", "#FIELD!", "#BLOCK!", "#CONNECT!", "#UNKNOWN!", "#BUSY!",
  "#GETTING_DATA", "#ERROR!"
];

const wasmReady = fetch("/suite/sheet/js/sheet-input.wasm")
  .then(response => {
    if (!response.ok) throw new Error("sheet-input.wasm unavailable");
    return response.arrayBuffer();
  })
  .then(bytes => WebAssembly.instantiate(bytes))
  .then(module => module.instance.exports)
  .catch(() => null);

function splitsSurrogate(text, index) {
  if (index <= 0 || index >= text.length) return false;
  const before = text.charCodeAt(index - 1);
  const after = text.charCodeAt(index);
  return before >= 0xd800 && before <= 0xdbff && after >= 0xdc00 && after <= 0xdfff;
}

function validSelection(text, start, end) {
  if (typeof text !== "string" || text.length > MAX_INPUT_UNITS) return false;
  if (!Number.isInteger(start) || !Number.isInteger(end)) return false;
  if (start < 0 || end < start || end > text.length) return false;
  return !splitsSurrogate(text, start) && !splitsSurrogate(text, end);
}

function isWhitespace(code) {
  return code === 0x20 || (code >= 0x09 && code <= 0x0d);
}

function looksLikeReference(word) {
  return /^\$?[A-Za-z]+\$?[0-9]+$/.test(word);
}

function parseReference(raw) {
  const bang = raw.lastIndexOf("!");
  const cell = bang >= 0 ? raw.slice(bang + 1) : raw;
  const match = /^(\$?)([A-Za-z]+)(\$?)([0-9]+)$/.exec(cell);
  if (!match || match[2].length > 3) return null;
  let col = 0;
  const letters = match[2].toUpperCase();
  for (let i = 0; i < letters.length; i += 1) {
    col = col * 26 + (letters.charCodeAt(i) - 64);
  }
  const rowNumber = Number(match[4]);
  if (!Number.isSafeInteger(rowNumber) || rowNumber < 1 || rowNumber > 0xffffffff) return null;
  return {
    col: col - 1,
    row: rowNumber - 1,
    colAbsolute: match[1] === "$",
    rowAbsolute: match[3] === "$"
  };
}

// Mirrors botsheet-core::engine::lexer for the reference tokens the command
// can cycle. Returns null only for a lexer error; edit_cell_input treats that
// as an unchanged draft.
function lexReferences(body) {
  const tokens = [];
  let i = 0;
  while (i < body.length) {
    const code = body.charCodeAt(i);
    if (isWhitespace(code)) {
      i += 1;
      continue;
    }
    const ch = body[i];
    if (ch === "\"") {
      let j = i + 1;
      let closed = false;
      while (j < body.length) {
        if (body[j] === "\"") {
          if (body[j + 1] === "\"") {
            j += 2;
            continue;
          }
          j += 1;
          closed = true;
          break;
        }
        j += 1;
      }
      if (!closed) return null;
      i = j;
      continue;
    }
    if (ch === "'") {
      let j = i + 1;
      let closed = false;
      while (j < body.length) {
        if (body[j] === "'") {
          if (body[j + 1] === "'") {
            j += 2;
            continue;
          }
          j += 1;
          closed = true;
          break;
        }
        j += 1;
      }
      if (!closed || body[j] !== "!") return null;
      j += 1;
      while (j < body.length && /[A-Za-z0-9$]/.test(body[j])) j += 1;
      tokens.push({ kind: "sheetref", raw: body.slice(i, j), start: i + 1, end: j + 1 });
      i = j;
      continue;
    }
    if (ch === "#") {
      let j = i + 1;
      while (j < body.length && /[A-Za-z0-9/?!_%]/.test(body[j])) j += 1;
      const raw = body.slice(i, j);
      const canonical = CANONICAL_ERRORS.some(item => item.toLowerCase() === raw.toLowerCase());
      if (!canonical) return null;
      i = j;
      continue;
    }
    if ((code >= 48 && code <= 57) ||
        (ch === "." && i + 1 < body.length &&
         body.charCodeAt(i + 1) >= 48 && body.charCodeAt(i + 1) <= 57)) {
      let j = i;
      while (j < body.length && (body[j] === "." ||
        (body.charCodeAt(j) >= 48 && body.charCodeAt(j) <= 57))) j += 1;
      if (Number.isNaN(Number(body.slice(i, j)))) return null;
      i = j;
      continue;
    }
    if (i + 1 < body.length &&
        ((ch === "<" && (body[i + 1] === ">" || body[i + 1] === "=")) ||
         (ch === ">" && body[i + 1] === "="))) {
      i += 2;
      continue;
    }
    if ("+-*/^&=<>%".indexOf(ch) >= 0) {
      i += 1;
      continue;
    }
    if (ch === "(" || ch === ")" || ch === "," || ch === ":") {
      i += 1;
      continue;
    }
    const point = body.codePointAt(i);
    const first = String.fromCodePoint(point);
    if (/[\p{L}_$]/u.test(first)) {
      let j = i;
      while (j < body.length) {
        const part = String.fromCodePoint(body.codePointAt(j));
        if (!/[\p{L}\p{N}_$!]/u.test(part)) break;
        j += part.length;
      }
      const word = body.slice(i, j);
      if (word.indexOf("!") >= 0) {
        tokens.push({ kind: "sheetref", raw: word, start: i + 1, end: j + 1 });
      } else if (looksLikeReference(word)) {
        tokens.push({ kind: "ref", raw: word, start: i + 1, end: j + 1 });
      }
      i = j;
      continue;
    }
    return null;
  }
  return tokens;
}

function mapOffset(oldRef, newRef, pos, first) {
  const before = oldRef.slice(0, pos - first);
  let count = 0;
  for (let i = 0; i < before.length; i += 1) {
    if (before[i] !== "$") count += 1;
  }
  if (count === 0) return 0;
  let seen = 0;
  for (let i = 0; i < newRef.length; i += 1) {
    if (newRef[i] === "$") continue;
    seen += 1;
    if (seen === count) return i + 1;
  }
  return 0;
}

function fallbackEdit(text, start, end, command) {
  if (!validSelection(text, start, end)) return null;
  if (command === 1) {
    const next = text.slice(0, start) + "\n" + text.slice(end);
    return { text: next, start: start + 1, end: start + 1, changed: next !== text };
  }
  if (command !== 0) return null;
  const unchanged = { text: text, start: start, end: end, changed: false };
  if (text.charAt(0) !== "=") return unchanged;
  const tokens = lexReferences(text.slice(1));
  if (!tokens) return unchanged;
  for (let t = 0; t < tokens.length; t += 1) {
    const token = tokens[t];
    const bang = token.raw.lastIndexOf("!");
    const oldRef = bang >= 0 ? token.raw.slice(bang + 1) : token.raw;
    const last = token.end;
    const first = last - oldRef.length;
    if (start < first || end > last) continue;
    if (text.slice(last).trimStart().startsWith("(")) continue;
    const reference = parseReference(token.raw);
    if (!reference) continue;
    if (reference.row >= 1048576 || reference.col >= 16384) continue;
    let colAbsolute;
    let rowAbsolute;
    if (!reference.colAbsolute && !reference.rowAbsolute) {
      colAbsolute = true;
      rowAbsolute = true;
    } else if (reference.colAbsolute && reference.rowAbsolute) {
      colAbsolute = false;
      rowAbsolute = true;
    } else if (!reference.colAbsolute && reference.rowAbsolute) {
      colAbsolute = true;
      rowAbsolute = false;
    } else {
      colAbsolute = false;
      rowAbsolute = false;
    }
    let nextRef = oldRef.replace(/\$/g, "");
    if (rowAbsolute) {
      const digit = nextRef.search(/[0-9]/);
      if (digit < 0) continue;
      nextRef = nextRef.slice(0, digit) + "$" + nextRef.slice(digit);
    }
    if (colAbsolute) nextRef = "$" + nextRef;
    const nextStart = first + mapOffset(oldRef, nextRef, start, first);
    const nextEnd = first + mapOffset(oldRef, nextRef, end, first);
    return {
      text: text.slice(0, first) + nextRef + text.slice(last),
      start: nextStart,
      end: nextEnd,
      changed: true
    };
  }
  return unchanged;
}

self.onmessage = async ({ data: { id, text, start, end, command } }) => {
  try {
    const wasm = await wasmReady;
    if (!wasm) throw new Error("sheet-input.wasm unavailable");
    const ptr = wasm.prepare(text.length);
    if (!ptr) throw new RangeError();
    const input = new Uint16Array(wasm.memory.buffer, ptr, text.length);
    for (let i = 0; i < text.length; i += 1) input[i] = text.charCodeAt(i);
    const length = wasm.edit(start, end, command);
    if (!length) throw new RangeError();
    const result = new Uint16Array(wasm.memory.buffer, wasm.result_ptr(), length);
    self.postMessage({
      id, start: result[0], end: result[1], changed: Boolean(result[2]),
      text: String.fromCharCode(...result.subarray(3))
    });
    return;
  } catch {
    /* use the bounded JS mirror below */
  }
  const result = fallbackEdit(text, start, end, command);
  if (!result) {
    self.postMessage({ id, changed: false });
    return;
  }
  self.postMessage({
    id, start: result.start, end: result.end,
    changed: result.changed, text: result.text
  });
};
