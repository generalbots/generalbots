/* #4000 — word-level OCR review state, corrections and provenance.
 *
 * The engine result is never overwritten: every word keeps the text, box and
 * score the OCR run returned. The reviewer's value lives in an edit map bound
 * to `source digest + run id + word id`, so two identical words at different
 * positions are separate entries and corrections never migrate to another run
 * of the same file. The view module renders this state and binds the actions.
 */
(function (global) {
  "use strict";

  var DEFAULT_THRESHOLD = 0.6;
  var STATES = {};
  var RECORDS = {};

  function t(key, fallback, params) {
    var text;
    try {
      text = global.gbT ? global.gbT(key, fallback, params) : fallback;
    } catch (error) {
      text = fallback;
    }
    if (text == null || text === "") text = fallback;
    Object.keys(params || {}).forEach(function (name) {
      text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
  }

  function digestOf(record) {
    return record && record.evidence && record.evidence.sha256
      ? String(record.evidence.sha256) : "";
  }

  function runIdOf(record) {
    return record && record.id != null ? String(record.id) : "";
  }

  function runKey(record) {
    var run = runIdOf(record);
    if (run) return "run:" + run;
    var digest = digestOf(record);
    return digest ? "digest:" + digest : "anonymous";
  }

  function textOf(record) {
    if (record && typeof record.text === "string") return record.text;
    if (record && record.evidence && typeof record.evidence.ocr_text === "string") {
      return record.evidence.ocr_text;
    }
    return "";
  }

  function sourceWords(record) {
    if (record && Array.isArray(record.words)) return record.words;
    if (record && record.evidence && Array.isArray(record.evidence.ocr_words)) {
      return record.evidence.ocr_words;
    }
    return [];
  }

  function imageSize(record) {
    var image = record && record.image;
    var evidence = record && record.evidence;
    var width = Number(image && image.width != null ? image.width : evidence && evidence.width);
    var height = Number(image && image.height != null ? image.height : evidence && evidence.height);
    if (!Number.isFinite(width) || !Number.isFinite(height) || width <= 0 || height <= 0) {
      return null;
    }
    return { width: width, height: height };
  }

  // A missing score stays null; a genuine 0 stays 0. Only a finite number in
  // 0..1 (or an engine's 0..100 range) is a score.
  function scoreOf(value) {
    if (value == null || value === "") return null;
    var number = Number(value);
    if (!Number.isFinite(number) || number < 0) return null;
    if (number > 1 && number <= 100) number = number / 100;
    if (number > 1) return null;
    return number;
  }

  function boxOf(word, size) {
    var raw = word && (word.box || word.bbox);
    if (!raw || typeof raw !== "object") return null;
    var x = raw.x != null ? Number(raw.x) : Number(raw.left);
    var y = raw.y != null ? Number(raw.y) : Number(raw.top);
    var width = Number(raw.width);
    var height = Number(raw.height);
    if (![x, y, width, height].every(function (item) { return Number.isFinite(item); })) {
      return null;
    }
    if (width <= 0 || height <= 0) return null;
    if (Math.max(x, y, width, height) > 1) {
      if (!size) return null;
      x /= size.width;
      y /= size.height;
      width /= size.width;
      height /= size.height;
    }
    var left = Math.min(1, Math.max(0, x));
    var top = Math.min(1, Math.max(0, y));
    var box = {
      x: left,
      y: top,
      width: Math.min(1 - left, Math.max(0, width)),
      height: Math.min(1 - top, Math.max(0, height))
    };
    return box.width > 0 && box.height > 0 ? box : null;
  }

  // The word list is the engine's printed order; matching it back into the
  // recorded text keeps a correction on the word the reviewer actually saw.
  function locateOffsets(words, text) {
    var cursor = 0;
    words.forEach(function (word) {
      var at = word.text && text ? text.indexOf(word.text, cursor) : -1;
      word.start = at >= 0 ? at : null;
      word.end = at >= 0 ? at + word.text.length : null;
      if (at >= 0) cursor = at + word.text.length;
    });
    return words;
  }

  function normalizeWords(record) {
    var size = imageSize(record);
    var words = sourceWords(record).map(function (raw, index) {
      var text = raw && raw.text != null ? String(raw.text) : "";
      return {
        id: raw && raw.id != null ? String(raw.id) : "w" + index,
        index: index,
        text: text,
        confidence: scoreOf(raw && raw.confidence),
        box: boxOf(raw, size),
        page: raw && raw.page != null ? Number(raw.page) : null
      };
    }).filter(function (word) { return word.text.trim() !== ""; });
    return locateOffsets(words, textOf(record));
  }

  function createState(threshold) {
    return {
      threshold: threshold == null ? DEFAULT_THRESHOLD : threshold,
      current: null,
      reviewed: {},
      edits: {},
      trail: [],
      redo: [],
      seq: 0
    };
  }

  function stateFor(record) {
    var key = runKey(record);
    if (!STATES[key]) STATES[key] = createState();
    STATES[key].key = key;
    RECORDS[key] = record;
    return STATES[key];
  }

  function recordFor(key) {
    return RECORDS[key] || null;
  }

  function pendingWords(words, state) {
    return words.filter(function (word) {
      return word.confidence != null && word.confidence < state.threshold && !state.reviewed[word.id];
    });
  }

  function unscoredWords(words, state) {
    return words.filter(function (word) { return word.confidence == null && !state.reviewed[word.id]; });
  }

  function currentWord(words, state) {
    var chosen = state.current
      ? words.filter(function (word) { return word.id === state.current; })[0]
      : null;
    if (chosen) return chosen;
    return pendingWords(words, state)[0] || unscoredWords(words, state)[0] || null;
  }

  function displayOf(word, state) {
    if (!word) return "";
    return Object.prototype.hasOwnProperty.call(state.edits, word.id) ? state.edits[word.id] : word.text;
  }

  function reviewedText(record, state) {
    var text = textOf(record);
    var words = normalizeWords(record);
    var edits = words
      .filter(function (word) {
        return Object.prototype.hasOwnProperty.call(state.edits, word.id) && word.start != null;
      })
      .sort(function (a, b) { return b.start - a.start; });
    edits.forEach(function (word) {
      text = text.slice(0, word.start) + state.edits[word.id] + text.slice(word.end);
    });
    return text;
  }

  function pushTrail(state, entry) {
    state.seq += 1;
    entry.seq = state.seq;
    entry.runId = entry.runId || "";
    entry.digest = entry.digest || "";
    state.trail.push(entry);
    state.redo.length = 0;
  }

  function correctWord(state, words, id, text) {
    var word = words.filter(function (item) { return item.id === id; })[0];
    if (!word) return null;
    var value = String(text == null ? "" : text);
    var previous = Object.prototype.hasOwnProperty.call(state.edits, id) ? state.edits[id] : null;
    var entry = {
      kind: "correct",
      wordId: id,
      index: word.index,
      original: word.text,
      previous: previous,
      current: value,
      wasReviewed: Boolean(state.reviewed[id]),
      runId: runIdOf(recordFor(state.key)),
      digest: digestOf(recordFor(state.key))
    };
    state.edits[id] = value;
    state.reviewed[id] = true;
    pushTrail(state, entry);
    state.current = null;
    return entry;
  }

  function keepWord(state, words, id) {
    var word = words.filter(function (item) { return item.id === id; })[0];
    if (!word) return null;
    var previous = Object.prototype.hasOwnProperty.call(state.edits, id) ? state.edits[id] : null;
    var entry = {
      kind: "keep",
      wordId: id,
      index: word.index,
      original: word.text,
      previous: previous,
      current: word.text,
      wasReviewed: Boolean(state.reviewed[id]),
      runId: runIdOf(recordFor(state.key)),
      digest: digestOf(recordFor(state.key))
    };
    delete state.edits[id];
    state.reviewed[id] = true;
    pushTrail(state, entry);
    state.current = null;
    return entry;
  }

  function undo(state) {
    var entry = state.trail.pop();
    if (!entry) return null;
    if (entry.previous == null) delete state.edits[entry.wordId];
    else state.edits[entry.wordId] = entry.previous;
    state.reviewed[entry.wordId] = entry.wasReviewed;
    state.current = entry.wordId;
    state.redo.push(entry);
    return entry;
  }

  function redo(state) {
    var entry = state.redo.pop();
    if (!entry) return null;
    if (entry.kind === "correct") state.edits[entry.wordId] = entry.current;
    else delete state.edits[entry.wordId];
    state.reviewed[entry.wordId] = true;
    state.seq += 1;
    entry.seq = state.seq;
    state.trail.push(entry);
    state.current = null;
    return entry;
  }

  function corrections(record, state) {
    var words = normalizeWords(record);
    return state.trail.filter(function (entry) { return entry.kind === "correct"; })
      .map(function (entry) {
        var word = words.filter(function (item) { return item.id === entry.wordId; })[0];
        return {
          word_id: entry.wordId,
          index: entry.index,
          page: word ? word.page : null,
          original: entry.original,
          current: entry.current,
          seq: entry.seq
        };
      });
  }

  function serialize(record, state) {
    return {
      run_id: runIdOf(record),
      digest: digestOf(record),
      threshold: state.threshold,
      engine_text: textOf(record),
      reviewed_text: reviewedText(record, state),
      corrections: corrections(record, state)
    };
  }

  function reset() {
    STATES = {};
    RECORDS = {};
  }

  global.GBVisionWordReviewCore = {
    DEFAULT_THRESHOLD: DEFAULT_THRESHOLD,
    t: t,
    digestOf: digestOf,
    runIdOf: runIdOf,
    runKey: runKey,
    textOf: textOf,
    normalizeWords: normalizeWords,
    stateFor: stateFor,
    recordFor: recordFor,
    pendingWords: pendingWords,
    unscoredWords: unscoredWords,
    currentWord: currentWord,
    displayOf: displayOf,
    reviewedText: reviewedText,
    correctWord: correctWord,
    keepWord: keepWord,
    undo: undo,
    redo: redo,
    corrections: corrections,
    serialize: serialize,
    reset: reset
  };
})(window);
