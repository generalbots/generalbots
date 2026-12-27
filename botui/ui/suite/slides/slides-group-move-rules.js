"use strict";
/*
 * #4847 — browser-side mirror of the shared Rust slide-group translation.
 *
 * The Rust `translate_slide_group` is the authority and compiles to WASM
 * (group-move-wasm). This dependency-free script is the fallback used when the
 * worker/WASM is unavailable and the worker's own fallback; it implements the
 * same deterministic rules and bounded `gb-slide-group-v1` text protocol.
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) {
    module.exports = factory();
  } else {
    root.GBSlidesGroupMoveRules = factory();
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function () {
  "use strict";
  var HEADER = "gb-slide-group-v1";
  var MAX_CHILDREN = 256;
  var MAX_CONNECTORS = 512;
  var MAX_ABS_EMU = 1000000000000;
  var MAX_ABS_EDITOR_UNITS = 1000000;
  var EMU_PER_POINT = 12700;
  var EMU_PER_CSS_PX = 9525;
  var EMU_PER_TWIP = 635;
  var UNITS = { twip: "twip", twips: "twip", pt: "pt", point: "pt", editor_px: "pt", px: "pt", emu: "emu", emus: "emu", css_px: "css_px", csspx: "css_px" };

  function finite(value) {
    return typeof value === "number" && isFinite(value);
  }
  function roundHalfAway(value) {
    return value >= 0 ? Math.floor(value + 0.5) : Math.ceil(value - 0.5);
  }
  function formatNumber(value) {
    var rounded = roundHalfAway(value * 1000) / 1000;
    if (rounded === 0) return "0";
    if (Math.floor(rounded) === rounded) return String(rounded);
    var text = rounded.toFixed(3);
    while (text.charAt(text.length - 1) === "0") text = text.slice(0, -1);
    if (text.charAt(text.length - 1) === ".") text = text.slice(0, -1);
    return text;
  }
  function parseNumber(value) {
    if (typeof value !== "string") return null;
    var trimmed = value.trim();
    if (!/^[+-]?(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?$/.test(trimmed)) return null;
    var parsed = Number(trimmed);
    return isFinite(parsed) ? parsed : null;
  }
  function parseIntValue(value, min, max) {
    if (typeof value !== "string" || !/^[+-]?\d+$/.test(value.trim())) return null;
    var parsed = Number(value.trim());
    if (!isFinite(parsed) || Math.floor(parsed) !== parsed || parsed < min || parsed > max) return null;
    return parsed;
  }
  function parseUnit(value) {
    var key = String(value == null ? "" : value).trim();
    return UNITS[key] || null;
  }
  function unitToEmu(value, unit) {
    if (!finite(value)) return { ok: false, code: "non-finite-delta" };
    if (Math.abs(value) > MAX_ABS_EMU) return { ok: false, code: "overflow" };
    var emu;
    if (unit === "pt") {
      var points = value * EMU_PER_POINT;
      if (!isFinite(points) || Math.abs(points) > MAX_ABS_EMU) return { ok: false, code: "overflow" };
      emu = roundHalfAway(points);
    } else if (unit === "css_px") {
      var css = value * EMU_PER_CSS_PX;
      if (!isFinite(css) || Math.abs(css) > MAX_ABS_EMU) return { ok: false, code: "overflow" };
      emu = roundHalfAway(css);
    } else if (unit === "twip") {
      var twips = roundHalfAway(value);
      emu = twips * EMU_PER_TWIP;
      if (!isFinite(emu) || Math.abs(emu) > MAX_ABS_EMU) return { ok: false, code: "overflow" };
    } else {
      emu = roundHalfAway(value);
    }
    if (emu < -9007199254740991 || emu > 9007199254740991) return { ok: false, code: "overflow" };
    return { ok: true, value: emu };
  }
  function emuToEditor(value) {
    if (!finite(value) || Math.abs(value) > MAX_ABS_EMU) return { ok: false, code: "overflow" };
    var rounded = roundHalfAway(value);
    var points = rounded / EMU_PER_POINT;
    if (!finite(points) || Math.abs(points) > MAX_ABS_EDITOR_UNITS) return { ok: false, code: "overflow" };
    return { ok: true, value: points };
  }
  function projectBounds(parentOrigin, parentExtent, childOrigin, childExtent, local, childId) {
    if (!(parentExtent[0] > 0) || !(parentExtent[1] > 0) ||
        !(childExtent[0] > 0) || !(childExtent[1] > 0)) {
      return { ok: false, code: "invalid-transform" };
    }
    if (!(local.width >= 0) || !(local.height >= 0)) {
      return { ok: false, code: "invalid-child-bounds", id: childId || 0 };
    }
    var scaleX = parentExtent[0] / childExtent[0];
    var scaleY = parentExtent[1] / childExtent[1];
    if (!isFinite(scaleX) || !isFinite(scaleY)) return { ok: false, code: "overflow" };
    var x = parentOrigin[0] + (local.x - childOrigin[0]) * scaleX;
    var y = parentOrigin[1] + (local.y - childOrigin[1]) * scaleY;
    var width = local.width * scaleX;
    var height = local.height * scaleY;
    var xu = emuToEditor(x); if (!xu.ok) return xu;
    var yu = emuToEditor(y); if (!yu.ok) return yu;
    var wu = emuToEditor(width); if (!wu.ok) return wu;
    var hu = emuToEditor(height); if (!hu.ok) return hu;
    return {
      ok: true,
      center: { x: xu.value + wu.value / 2, y: yu.value + hu.value / 2 },
      bounds: { x: xu.value, y: yu.value, width: wu.value, height: hu.value }
    };
  }

  function refuse(code, message) {
    return { ok: false, code: code, message: message || code };
  }
  function translate(input) {
    if (!input || typeof input !== "object") return refuse("malformed-encoding");
    if (!input.group_present) return refuse("unknown-group");
    if (input.group_duplicate) return refuse("duplicate-id");
    if (!input.group_top_level) return refuse("group-not-top-level");
    if (input.group_nested) return refuse("nested-transform-unsupported");
    if (input.group_rotated || input.group_flipped) return refuse("rotated-transform-unsupported");
    var children = Array.isArray(input.children) ? input.children : [];
    var connectors = Array.isArray(input.connectors) ? input.connectors : [];
    if (children.length > MAX_CHILDREN) return refuse("too-many-children");
    if (connectors.length > MAX_CONNECTORS) return refuse("too-many-connectors");
    if (!children.length) return refuse("empty-group");
    var childIds = Object.create(null);
    for (var i = 0; i < children.length; i += 1) {
      var child = children[i];
      if (!child || !Number.isInteger(child.id) || child.id < 0 || child.id > 4294967295) {
        return refuse("malformed-encoding");
      }
      if (childIds[child.id]) return refuse("duplicate-id");
      childIds[child.id] = true;
      var bounds = child.local_bounds_emu;
      if (!bounds || !Number.isInteger(bounds.x) || !Number.isInteger(bounds.y) ||
          !Number.isInteger(bounds.width) || !Number.isInteger(bounds.height)) {
        return refuse("malformed-encoding");
      }
      if (bounds.width < 0 || bounds.height < 0) return refuse("invalid-child-bounds");
    }
    var seenEndpoints = Object.create(null);
    var endpoints = [];
    var endpointSet = Object.create(null);
    for (var k = 0; k < connectors.length; k += 1) {
      var link = connectors[k];
      if (!link || !Number.isInteger(link.connector_id) || !Number.isInteger(link.target_id) ||
          (link.endpoint !== "start" && link.endpoint !== "end")) {
        return refuse("malformed-encoding");
      }
      if (!!link.connector_in_group !== !!link.target_in_group) return refuse("external-connector");
      if (!link.connector_in_group && !link.target_in_group) continue;
      if (!childIds[link.target_id]) return refuse("invalid-connector");
      var key = link.connector_id + ":" + link.endpoint;
      if (seenEndpoints[key]) return refuse("duplicate-endpoint");
      seenEndpoints[key] = true;
      endpointSet[link.target_id] = true;
      endpoints.push({ connector_id: link.connector_id, endpoint: link.endpoint, target_id: link.target_id });
    }
    var unit = parseUnit(input.delta_unit);
    if (!unit) return refuse("malformed-encoding");
    var delta = Array.isArray(input.delta) ? input.delta : null;
    if (!delta || delta.length !== 2 || !finite(delta[0]) || !finite(delta[1])) {
      return refuse("non-finite-delta");
    }
    var dx = unitToEmu(delta[0], unit); if (!dx.ok) return refuse(dx.code);
    var dy = unitToEmu(delta[1], unit); if (!dy.ok) return refuse(dy.code);
    var parentOrigin = input.parent_origin_emu;
    var parentExtent = input.parent_extent_emu;
    var childOrigin = input.child_origin_emu;
    var childExtent = input.child_extent_emu;
    if (!Array.isArray(parentOrigin) || parentOrigin.length !== 2 ||
        !Array.isArray(parentExtent) || parentExtent.length !== 2 ||
        !Array.isArray(childOrigin) || childOrigin.length !== 2 ||
        !Array.isArray(childExtent) || childExtent.length !== 2) {
      return refuse("malformed-encoding");
    }
    var newX = parentOrigin[0] + dx.value;
    var newY = parentOrigin[1] + dy.value;
    if (!finite(newX) || !finite(newY) || Math.abs(newX) > MAX_ABS_EMU || Math.abs(newY) > MAX_ABS_EMU) {
      return refuse("overflow");
    }
    var projected = [];
    for (var c = 0; c < children.length; c += 1) {
      var projectedChild = projectBounds([newX, newY], parentExtent, childOrigin, childExtent,
        children[c].local_bounds_emu, children[c].id);
      if (!projectedChild.ok) {
        return refuse(projectedChild.code === "invalid-child-bounds" ? "invalid-child-bounds" : projectedChild.code);
      }
      projected.push({
        id: children[c].id,
        center: projectedChild.center,
        bounds: projectedChild.bounds
      });
    }
    var endpointIds = Object.keys(endpointSet).map(Number).sort(function (a, b) { return a - b; });
    return {
      ok: true,
      output: {
        group_id: input.group_id,
        source_revision: input.source_revision,
        new_parent_off_emu: [newX, newY],
        projected_children: projected,
        endpoints: endpoints,
        endpoint_ids: endpointIds
      }
    };
  }
  function projectChild(input, localBounds, childId) {
    return projectBounds(input.parent_origin_emu, input.parent_extent_emu,
      input.child_origin_emu, input.child_extent_emu, localBounds, childId);
  }
  function flag(value) { return value ? "1" : "0"; }
  function encodeRequest(input) {
    var out = [HEADER];
    out.push(["G", input.group_id, input.source_revision, flag(input.group_present),
      flag(input.group_duplicate), flag(input.group_top_level), flag(input.group_nested),
      flag(input.group_rotated), flag(input.group_flipped)].join("\t"));
    out.push(["P"].concat(input.parent_origin_emu, input.parent_extent_emu,
      input.child_origin_emu, input.child_extent_emu).join("\t"));
    out.push(["D", formatNumber(input.delta[0]), formatNumber(input.delta[1]),
      parseUnit(input.delta_unit) || input.delta_unit].join("\t"));
    (input.children || []).forEach(function (child) {
      out.push(["C", child.id, child.local_bounds_emu.x, child.local_bounds_emu.y,
        child.local_bounds_emu.width, child.local_bounds_emu.height].join("\t"));
    });
    (input.connectors || []).forEach(function (link) {
      out.push(["K", link.connector_id, link.endpoint, link.target_id,
        flag(link.connector_in_group), flag(link.target_in_group)].join("\t"));
    });
    return out.join("\n") + "\n";
  }
  function parseFlag(value) {
    var trimmed = typeof value === "string" ? value.trim() : value;
    if (trimmed === "0") return false;
    if (trimmed === "1") return true;
    return null;
  }
  function decodeRequest(text) {
    var lines = String(text || "").split("\n");
    if (lines[0] !== HEADER) return null;
    var group = null, geometry = null, delta = null;
    var children = [], connectors = [];
    for (var i = 1; i < lines.length; i += 1) {
      if (!lines[i]) continue;
      var fields = lines[i].split("\t");
      if (fields[0] === "G") {
        if (fields.length !== 9 || group) return null;
        var gid = parseIntValue(fields[1], 0, 4294967295);
        var rev = parseIntValue(fields[2], 0, Number.MAX_SAFE_INTEGER);
        var flags = fields.slice(3).map(parseFlag);
        if (gid === null || rev === null || flags.some(function (value) { return value === null; })) return null;
        group = { group_id: gid, source_revision: rev, present: flags[0], duplicate: flags[1],
          top_level: flags[2], nested: flags[3], rotated: flags[4], flipped: flags[5] };
      } else if (fields[0] === "P") {
        if (fields.length !== 9 || geometry) return null;
        var values = fields.slice(1).map(function (value) { return parseIntValue(value, -9007199254740991, 9007199254740991); });
        if (values.some(function (value) { return value === null; })) return null;
        geometry = { parent_origin_emu: [values[0], values[1]], parent_extent_emu: [values[2], values[3]],
          child_origin_emu: [values[4], values[5]], child_extent_emu: [values[6], values[7]] };
      } else if (fields[0] === "D") {
        if (fields.length !== 4 || delta) return null;
        var dx = parseNumber(fields[1]), dy = parseNumber(fields[2]);
        var unit = parseUnit(fields[3]);
        if (dx === null || dy === null || !unit) return null;
        delta = { delta: [dx, dy], delta_unit: unit };
      } else if (fields[0] === "C") {
        if (fields.length !== 6 || children.length >= MAX_CHILDREN) return null;
        var cid = parseIntValue(fields[1], 0, 4294967295);
        var lx = parseIntValue(fields[2], -9007199254740991, 9007199254740991);
        var ly = parseIntValue(fields[3], -9007199254740991, 9007199254740991);
        var lw = parseIntValue(fields[4], -9007199254740991, 9007199254740991);
        var lh = parseIntValue(fields[5], -9007199254740991, 9007199254740991);
        if (cid === null || lx === null || ly === null || lw === null || lh === null) return null;
        children.push({ id: cid, local_bounds_emu: { x: lx, y: ly, width: lw, height: lh } });
      } else if (fields[0] === "K") {
        if (fields.length !== 6 || connectors.length >= MAX_CONNECTORS) return null;
        var kid = parseIntValue(fields[1], 0, 4294967295);
        var tid = parseIntValue(fields[3], 0, 4294967295);
        var endpoint = fields[2];
        if (endpoint === "stCxn") endpoint = "start";
        else if (endpoint === "endCxn") endpoint = "end";
        if (endpoint !== "start" && endpoint !== "end") return null;
        var cin = parseFlag(fields[4]), tin = parseFlag(fields[5]);
        if (kid === null || tid === null || cin === null || tin === null) return null;
        connectors.push({ connector_id: kid, endpoint: endpoint, target_id: tid,
          connector_in_group: cin, target_in_group: tin });
      } else {
        return null;
      }
    }
    if (!group || !geometry || !delta) return null;
    return {
      group_id: group.group_id, source_revision: group.source_revision,
      group_present: group.present, group_duplicate: group.duplicate,
      group_top_level: group.top_level, group_nested: group.nested,
      group_rotated: group.rotated, group_flipped: group.flipped,
      parent_origin_emu: geometry.parent_origin_emu, parent_extent_emu: geometry.parent_extent_emu,
      child_origin_emu: geometry.child_origin_emu, child_extent_emu: geometry.child_extent_emu,
      delta: delta.delta, delta_unit: delta.delta_unit, children: children, connectors: connectors
    };
  }
  function encodeOutput(output) {
    var out = ["ok"];
    out.push(["H", output.group_id, output.source_revision,
      output.new_parent_off_emu[0], output.new_parent_off_emu[1]].join("\t"));
    output.projected_children.forEach(function (child) {
      out.push(["C", child.id, formatNumber(child.center.x), formatNumber(child.center.y),
        formatNumber(child.bounds.x), formatNumber(child.bounds.y),
        formatNumber(child.bounds.width), formatNumber(child.bounds.height)].join("\t"));
    });
    output.endpoints.forEach(function (endpoint) {
      out.push(["K", endpoint.connector_id, endpoint.endpoint, endpoint.target_id].join("\t"));
    });
    out.push(["I", output.endpoint_ids.join(",")].join("\t"));
    return out.join("\n") + "\n";
  }
  function encodeRefusal(code) {
    return "refused\t" + (code || "malformed-encoding") + "\n";
  }
  function translateText(text) {
    var input = decodeRequest(text);
    if (!input) return encodeRefusal("malformed-encoding");
    var outcome = translate(input);
    return outcome.ok ? encodeOutput(outcome.output) : encodeRefusal(outcome.code);
  }
  function outcomeFromText(text) {
    var lines = String(text || "").split("\n");
    if (lines[0] && lines[0].indexOf("refused\t") === 0) {
      return { ok: false, code: lines[0].split("\t")[1] || "malformed-encoding" };
    }
    if (lines[0] !== "ok") return { ok: false, code: "malformed-encoding" };
    var header = null, children = [], endpoints = [], endpointIds = [];
    for (var i = 1; i < lines.length; i += 1) {
      if (!lines[i]) continue;
      var fields = lines[i].split("\t");
      if (fields[0] === "H" && fields.length === 5) {
        if (header) return { ok: false, code: "malformed-encoding" };
        var gid = parseIntValue(fields[1], 0, 4294967295);
        var rev = parseIntValue(fields[2], 0, Number.MAX_SAFE_INTEGER);
        var ox = parseIntValue(fields[3], -9007199254740991, 9007199254740991);
        var oy = parseIntValue(fields[4], -9007199254740991, 9007199254740991);
        if (gid === null || rev === null || ox === null || oy === null) return { ok: false, code: "malformed-encoding" };
        header = { group_id: gid, source_revision: rev, new_parent_off_emu: [ox, oy] };
      } else if (fields[0] === "C" && fields.length === 8) {
        var values = fields.slice(1).map(Number);
        if (values.some(function (value) { return !isFinite(value); })) return { ok: false, code: "malformed-encoding" };
        children.push({ id: parseIntValue(fields[1], 0, 4294967295),
          center: { x: values[1], y: values[2] }, bounds: { x: values[3], y: values[4], width: values[5], height: values[6] } });
      } else if (fields[0] === "K" && fields.length === 4) {
        var kid = parseIntValue(fields[1], 0, 4294967295);
        var tid = parseIntValue(fields[3], 0, 4294967295);
        if (kid === null || tid === null || (fields[2] !== "start" && fields[2] !== "end")) {
          return { ok: false, code: "malformed-encoding" };
        }
        endpoints.push({ connector_id: kid, endpoint: fields[2], target_id: tid });
      } else if (fields[0] === "I" && fields.length === 2) {
        endpointIds = fields[1] ? fields[1].split(",").map(function (value) {
          return parseIntValue(value, 0, 4294967295);
        }) : [];
        if (endpointIds.some(function (value) { return value === null; })) return { ok: false, code: "malformed-encoding" };
      } else {
        return { ok: false, code: "malformed-encoding" };
      }
    }
    if (!header) return { ok: false, code: "malformed-encoding" };
    return { ok: true, output: {
      group_id: header.group_id, source_revision: header.source_revision,
      new_parent_off_emu: header.new_parent_off_emu, projected_children: children,
      endpoints: endpoints, endpoint_ids: endpointIds
    } };
  }
  return {
    HEADER: HEADER,
    MAX_CHILDREN: MAX_CHILDREN,
    MAX_CONNECTORS: MAX_CONNECTORS,
    EMU_PER_POINT: EMU_PER_POINT,
    translate: translate,
    projectChild: projectChild,
    encodeRequest: encodeRequest,
    decodeRequest: decodeRequest,
    encodeOutput: encodeOutput,
    encodeRefusal: encodeRefusal,
    translateText: translateText,
    outcomeFromText: outcomeFromText
  };
});
