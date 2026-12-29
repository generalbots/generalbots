"use strict";
/*
 * #4849 — browser-side mirror of the shared Rust `plan_slide_timeline`.
 *
 * The Rust function in botslides/src/timeline.rs is the authority and compiles
 * to WASM (botslides-timeline-wasm). This dependency-free script is the
 * worker/native fallback and implements the same deterministic
 * `gb-slide-timeline-v1` text protocol in integer milliseconds. Planning never
 * writes a deck: every outcome/reply is preview-only.
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) {
    module.exports = factory();
  } else {
    root.GBSlidesTimelineRules = factory();
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function () {
  "use strict";
  var HEADER = "gb-slide-timeline-v1";
  var PROTOCOL_VERSION = 1;
  var MAX_ELEMENTS = 512;
  var MAX_EFFECTS = 1024;
  var MAX_ID_CHARS = 128;
  var MAX_MS = 86400000;
  var MAX_SAFE = 9007199254740991;
  var ALLOWED_BASE = {
    fade: 1, fly: 1, wipe: 1, zoom: 1, appear: 1, pulse: 1,
    spin: 1, grow: 1, line: 1, curve: 1, custom: 1, paragraph: 1
  };

  function refusal(code) {
    return { ok: false, code: code, error: code, saved: false, preview: true, total_ms: 0, elements: [], effects: [], groups: [] };
  }
  function validId(value) {
    return typeof value === "string" && value.length > 0 && value.length <= MAX_ID_CHARS &&
      !/[\t\r\n\u0000-\u001f\u007f]/.test(value);
  }
  function normalizeTrigger(value) {
    var key = String(value == null ? "" : value).trim().toLowerCase().replace(/-/g, "_");
    if (key === "click" || key === "on_click") return "click";
    if (key === "with" || key === "with_previous") return "with";
    if (key === "after" || key === "after_previous") return "after";
    return "";
  }
  function normalizeEffect(value) {
    var key = String(value == null ? "" : value).trim().toLowerCase()
      .replace(/[_\s]+/g, "-");
    if (!key) return "";
    var base = key;
    var suffix = "";
    if (/-in$/.test(key)) { base = key.slice(0, -3); suffix = "-in"; }
    else if (/-out$/.test(key)) { base = key.slice(0, -4); suffix = "-out"; }
    if (!ALLOWED_BASE[base]) return "";
    return base + suffix;
  }
  function parseNumber(value, integer) {
    if (typeof value === "number") {
      if (!isFinite(value)) return null;
      return integer && Math.floor(value) !== value ? null : value;
    }
    if (typeof value !== "string" || !/^[+-]?\d+$/.test(value.trim())) return null;
    var parsed = Number(value.trim());
    return Number.isSafeInteger(parsed) ? parsed : null;
  }
  function parseShapeId(value, index) {
    if (value === undefined || value === null || value === "") return index + 2;
    var parsed = parseNumber(value, true);
    if (parsed === null || parsed < 0 || parsed > 4294967295) return null;
    return parsed;
  }
  function normalizeInput(input) {
    if (!input || typeof input !== "object" || Array.isArray(input)) throw { code: "malformed-encoding" };
    var rawElements = Array.isArray(input.elements) ? input.elements : [];
    var rawEffects = Array.isArray(input.effects) ? input.effects : [];
    if (rawElements.length > MAX_ELEMENTS || rawEffects.length > MAX_EFFECTS) throw { code: "too-large" };
    var elements = [];
    for (var i = 0; i < rawElements.length; i += 1) {
      var rawElement = rawElements[i];
      if (!rawElement || typeof rawElement !== "object") throw { code: "malformed-encoding" };
      var elementId = rawElement.id !== undefined ? rawElement.id : rawElement.element_id;
      var shapeId = parseShapeId(rawElement.shape_id !== undefined ? rawElement.shape_id : rawElement.shapeId, i);
      if (!validId(elementId)) throw { code: "invalid-target" };
      if (shapeId === null) throw { code: "invalid-target" };
      elements.push({ id: elementId, shape_id: shapeId });
    }
    var effects = [];
    for (var j = 0; j < rawEffects.length; j += 1) {
      var rawEffect = rawEffects[j];
      if (!rawEffect || typeof rawEffect !== "object") throw { code: "malformed-encoding" };
      var effectiveId = rawEffect.id !== undefined ? rawEffect.id : "";
      var target = rawEffect.target_id !== undefined ? rawEffect.target_id : rawEffect.element_id;
      var effect = rawEffect.effect !== undefined ? rawEffect.effect : rawEffect.animation_type;
      var duration = rawEffect.duration_ms !== undefined ? rawEffect.duration_ms : rawEffect.durationMs;
      var delay = rawEffect.delay_ms !== undefined ? rawEffect.delay_ms : rawEffect.delayMs;
      effects.push({
        id: effectiveId == null ? "" : String(effectiveId),
        target_id: target == null ? "" : String(target),
        effect: effect == null ? "" : String(effect),
        trigger: rawEffect.trigger == null ? "click" : String(rawEffect.trigger),
        duration_ms: duration,
        delay_ms: delay
      });
    }
    return { elements: elements, effects: effects };
  }
  function encodeInput(input) {
    var clean = normalizeInput(input);
    var lines = [HEADER];
    for (var i = 0; i < clean.elements.length; i += 1) {
      lines.push("E\t" + clean.elements[i].shape_id + "\t" + clean.elements[i].id);
    }
    for (var j = 0; j < clean.effects.length; j += 1) {
      var fx = clean.effects[j];
      lines.push("F\t" + String(fx.duration_ms) + "\t" + String(fx.delay_ms) + "\t" +
        fx.trigger + "\t" + fx.effect + "\t" + fx.target_id + "\t" + fx.id);
    }
    return lines.join("\n") + "\n";
  }
  function validateAndPlan(elements, rawEffects) {
    if (elements.length > MAX_ELEMENTS || rawEffects.length > MAX_EFFECTS) return refusal("too-large");
    var byId = Object.create(null);
    var byShape = Object.create(null);
    for (var i = 0; i < elements.length; i += 1) {
      var el = elements[i];
      if (!validId(el.id)) return refusal("invalid-target");
      if (byId[el.id]) return refusal("duplicate-target");
      if (byShape[el.shape_id]) return refusal("duplicate-target");
      byId[el.id] = el;
      byShape[el.shape_id] = el;
    }
    var effects = [];
    var seenEffectIds = Object.create(null);
    for (var j = 0; j < rawEffects.length; j += 1) {
      var raw = rawEffects[j];
      var trigger = normalizeTrigger(raw.trigger);
      if (!trigger) return refusal("unsupported-trigger");
      var effect = normalizeEffect(raw.effect);
      if (!effect) return refusal("unsupported-effect");
      var duration = parseNumber(raw.duration_ms, true);
      if (duration === null || duration <= 0 || duration > MAX_MS) return refusal("invalid-duration");
      var delay = parseNumber(raw.delay_ms, true);
      if (delay === null || delay < 0 || delay > MAX_MS) return refusal("invalid-delay");
      if (!validId(raw.target_id) || !byId[raw.target_id]) return refusal("missing-target");
      if (raw.id && raw.id.length > MAX_ID_CHARS) return refusal("malformed-encoding");
      if (raw.id && seenEffectIds[raw.id]) return refusal("duplicate-effect");
      if (raw.id) seenEffectIds[raw.id] = true;
      effects.push({
        id: raw.id || "",
        target_id: raw.target_id,
        shape_id: byId[raw.target_id].shape_id,
        effect: effect,
        trigger: trigger,
        duration_ms: duration,
        delay_ms: delay
      });
    }
    // Normalize dependency order: with/after effects before any click belong
    // to the first click group (so reversing paint order keeps A click first
    // and B after previous).
    var groups = [];
    var orphans = [];
    for (var k = 0; k < effects.length; k += 1) {
      var fx = effects[k];
      if (fx.trigger === "click") {
        var group = [fx];
        if (!groups.length && orphans.length) {
          group = group.concat(orphans);
          orphans = [];
        }
        groups.push(group);
      } else if (!groups.length) {
        orphans.push(fx);
      } else {
        groups[groups.length - 1].push(fx);
      }
    }
    if (!groups.length && orphans.length) groups.push(orphans);
    var planned = [];
    var groupBase = 0;
    var total = 0;
    for (var gi = 0; gi < groups.length; gi += 1) {
      var current = groups[gi];
      var prevStart = groupBase;
      var prevEnd = groupBase;
      var groupMax = groupBase;
      for (var pi = 0; pi < current.length; pi += 1) {
        var item = current[pi];
        var start;
        if (pi === 0) start = groupBase + item.delay_ms;
        else if (item.trigger === "with") start = prevStart + item.delay_ms;
        else start = prevEnd + item.delay_ms;
        var end = start + item.duration_ms;
        if (!isFinite(start) || !isFinite(end) || start > MAX_SAFE || end > MAX_SAFE) return refusal("overflow");
        var nodeType = pi === 0 ? "clickEffect" : (item.trigger === "after" ? "afterEffect" : "withEffect");
        planned.push({
          effect_id: item.id,
          target_id: item.target_id,
          shape_id: item.shape_id,
          effect: item.effect,
          trigger: item.trigger,
          duration_ms: item.duration_ms,
          delay_ms: item.delay_ms,
          start_ms: start,
          end_ms: end,
          group_index: gi,
          node_type: nodeType
        });
        prevStart = start;
        prevEnd = end;
        if (end > groupMax) groupMax = end;
      }
      groupBase = groupMax;
      if (groupMax > total) total = groupMax;
    }
    return {
      ok: true, saved: false, preview: true, total_ms: total,
      elements: elements.map(function (item) { return { id: item.id, shape_id: item.shape_id }; }),
      effects: planned,
      groups: groups.map(function (group, index) {
        return { index: index, effect_ids: group.map(function (fx) { return fx.id; }) };
      })
    };
  }
  function encodeOutput(plan) {
    if (!plan.ok) return "refused\t" + plan.code + "\n";
    var lines = ["ok", "T\t" + plan.total_ms];
    for (var i = 0; i < plan.elements.length; i += 1) {
      lines.push("M\t" + plan.elements[i].id + "\t" + plan.elements[i].shape_id);
    }
    for (var j = 0; j < plan.effects.length; j += 1) {
      var fx = plan.effects[j];
      lines.push("R\t" + fx.group_index + "\t" + fx.node_type + "\t" + fx.target_id + "\t" +
        fx.shape_id + "\t" + fx.effect + "\t" + fx.trigger + "\t" + fx.duration_ms + "\t" +
        fx.delay_ms + "\t" + fx.start_ms + "\t" + fx.end_ms + "\t" + fx.effect_id);
    }
    return lines.join("\n") + "\n";
  }
  function planText(text) {
    if (typeof text !== "string" || text.length > 262144) return "refused\tmalformed-encoding\n";
    var lines = text.split("\n");
    if (lines.length && lines[lines.length - 1] === "") lines.pop();
    if (!lines.length || lines[0] !== HEADER) return "refused\tmalformed-encoding\n";
    var elements = [];
    var effects = [];
    for (var i = 1; i < lines.length; i += 1) {
      var fields = lines[i].split("\t");
      if (fields[0] === "E" && fields.length === 3) {
        if (elements.length >= MAX_ELEMENTS) return "refused\ttoo-large\n";
        var shape = parseNumber(fields[1], true);
        if (shape === null || shape < 0 || shape > 4294967295) return "refused\tmalformed-encoding\n";
        elements.push({ id: fields[2], shape_id: shape });
      } else if (fields[0] === "F" && fields.length === 7) {
        if (effects.length >= MAX_EFFECTS) return "refused\ttoo-large\n";
        effects.push({
          duration_ms: fields[1], delay_ms: fields[2], trigger: fields[3],
          effect: fields[4], target_id: fields[5], id: fields[6]
        });
      } else {
        return "refused\tmalformed-encoding\n";
      }
    }
    return encodeOutput(validateAndPlan(elements, effects));
  }
  function parseOutput(text) {
    if (typeof text !== "string") return refusal("malformed-encoding");
    var lines = text.split("\n");
    if (lines.length && lines[lines.length - 1] === "") lines.pop();
    if (!lines.length) return refusal("malformed-encoding");
    if (lines[0].indexOf("refused\t") === 0) {
      var code = lines[0].slice("refused\t".length);
      return refusal(/^[a-z0-9-]+$/.test(code) ? code : "malformed-encoding");
    }
    if (lines[0] !== "ok") return refusal("malformed-encoding");
    var plan = { ok: true, saved: false, preview: true, total_ms: 0, elements: [], effects: [], groups: [] };
    var groupMap = Object.create(null);
    for (var i = 1; i < lines.length; i += 1) {
      var fields = lines[i].split("\t");
      if (fields[0] === "T" && fields.length === 2) {
        plan.total_ms = Number(fields[1]);
      } else if (fields[0] === "M" && fields.length === 3) {
        plan.elements.push({ id: fields[1], shape_id: Number(fields[2]) });
      } else if (fields[0] === "R" && fields.length === 12) {
        var groupIndex = Number(fields[1]);
        var effect = {
          effect_id: fields[11], target_id: fields[3], shape_id: Number(fields[4]),
          effect: fields[5], trigger: fields[6], duration_ms: Number(fields[7]),
          delay_ms: Number(fields[8]), start_ms: Number(fields[9]), end_ms: Number(fields[10]),
          group_index: groupIndex, node_type: fields[2]
        };
        plan.effects.push(effect);
        if (!groupMap[groupIndex]) {
          groupMap[groupIndex] = { index: groupIndex, effect_ids: [] };
          plan.groups.push(groupMap[groupIndex]);
        }
        groupMap[groupIndex].effect_ids.push(effect.effect_id);
      } else {
        return refusal("malformed-encoding");
      }
    }
    return plan;
  }
  function plan(input) {
    var text;
    try { text = encodeInput(input); }
    catch (error) { return refusal(error && error.code ? error.code : "malformed-encoding"); }
    return parseOutput(planText(text));
  }
  function orderEffects(list) {
    var source = Array.isArray(list) ? list : [];
    var groups = [];
    var orphans = [];
    for (var i = 0; i < source.length; i += 1) {
      var fx = source[i] || {};
      var trigger = normalizeTrigger(fx.start) || "click";
      if (trigger === "click") {
        var group = [fx];
        if (!groups.length && orphans.length) { group = group.concat(orphans); orphans = []; }
        groups.push(group);
      } else if (!groups.length) orphans.push(fx);
      else groups[groups.length - 1].push(fx);
    }
    if (!groups.length && orphans.length) groups.push(orphans);
    var out = [];
    for (var g = 0; g < groups.length; g += 1) {
      for (var j = 0; j < groups[g].length; j += 1) out.push(groups[g][j]);
    }
    return out;
  }
  return {
    HEADER: HEADER, PROTOCOL_VERSION: PROTOCOL_VERSION,
    MAX_ELEMENTS: MAX_ELEMENTS, MAX_EFFECTS: MAX_EFFECTS, MAX_MS: MAX_MS,
    normalizeTrigger: normalizeTrigger, normalizeEffect: normalizeEffect,
    encodeInput: encodeInput, planText: planText, parseOutput: parseOutput,
    encodeOutput: encodeOutput, plan: plan, orderEffects: orderEffects,
    refusal: refusal
  };
});
