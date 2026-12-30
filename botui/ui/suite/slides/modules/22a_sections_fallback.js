"use strict";
/* #4851 — local fallback mirror of the shared Rust planner. */
(function (window) {
  function validatePlanner(order, sections) {
    var orderSeen = {};
    var positions = {};
    order.forEach(function (slide, index) {
      if (!String(slide || "").trim()) throw new Error("invalid-slide-id");
      if (orderSeen[slide]) throw new Error("duplicate-slide-id");
      orderSeen[slide] = true;
      positions[slide] = index;
    });
    var sectionIds = {};
    var seenSlides = {};
    var previousStart = null;
    sections.forEach(function (section) {
      if (!String(section.id || "").trim()) throw new Error("invalid-section-id");
      if (sectionIds[section.id]) throw new Error("duplicate-section-id");
      sectionIds[section.id] = true;
      if (!String(section.name || "").trim()) throw new Error("empty-section-name");
      if (!Array.isArray(section.slide_ids) || !section.slide_ids.length) throw new Error("empty-section");
      var previousPosition = null;
      section.slide_ids.forEach(function (slide) {
        if (!String(slide || "").trim()) throw new Error("invalid-slide-id");
        if (!orderSeen[slide]) throw new Error("unknown-slide-id");
        if (seenSlides[slide]) throw new Error("duplicate-slide-id");
        seenSlides[slide] = true;
        var position = positions[slide];
        if (previousPosition !== null && position <= previousPosition) {
          throw new Error("section-order-mismatch");
        }
        previousPosition = position;
      });
      var start = positions[section.slide_ids[0]];
      if (previousStart !== null && start <= previousStart) {
        throw new Error("section-order-mismatch");
      }
      previousStart = start;
    });
    if (order.some(function (slide) { return !seenSlides[slide]; })) {
      throw new Error("incomplete-sections");
    }
    return order.slice();
  }

  function findSlide(sections, slideId) {
    for (var s = 0; s < sections.length; s += 1) {
      var at = sections[s].slide_ids.indexOf(slideId);
      if (at >= 0) return [s, at];
    }
    return null;
  }

  function sectionIndex(sections, id) {
    for (var i = 0; i < sections.length; i += 1) {
      if (sections[i].id === id) return i;
    }
    return -1;
  }

  function fallbackPlan(input) {
    var copy = JSON.parse(JSON.stringify(input || {}));
    var sections = Array.isArray(copy.sections) ? copy.sections.map(function (section) {
      return {
        id: String(section.id || ""),
        name: String(section.name || ""),
        slide_ids: (section.slide_ids || section.slides || section.slideIds || []).slice()
      };
    }) : [];
    var order = Array.isArray(copy.order) ? copy.order.slice() : [];
    if (!order.length) {
      sections.forEach(function (section) { order = order.concat(section.slide_ids); });
    }
    validatePlanner(order, sections);
    var edit = copy.edit || {};
    var op = String(edit.op || "").trim();
    var inverse = null;
    var target = String(edit.section_id || edit.to_section || "").trim();
    function indexOf() {
      var raw = edit.to_index !== undefined ? edit.to_index : edit.index;
      return raw === undefined || raw === null ? null : Number(raw);
    }
    if (op === "validate" || op === "validate_sections") {
      inverse = null;
    } else if (op === "rename_section" || op === "rename") {
      var atRename = sectionIndex(sections, target);
      if (atRename < 0) throw new Error("unknown-section-id");
      var newName = String(edit.name || "").trim();
      if (!newName) throw new Error("invalid-edit");
      var oldName = sections[atRename].name;
      sections[atRename].name = newName;
      inverse = { op: "rename_section", section_id: target, name: oldName };
    } else if (op === "move_slide" || op === "move") {
      var slideId = String(edit.slide_id || "").trim();
      if (!slideId) throw new Error("invalid-edit");
      var from = findSlide(sections, slideId);
      if (!from) throw new Error("unknown-slide-id");
      var toIndex = sectionIndex(sections, target);
      if (toIndex < 0) throw new Error("unknown-section-id");
      var same = from[0] === toIndex;
      var requested = indexOf();
      if (requested === null) requested = same ? from[1] : sections[toIndex].slide_ids.length;
      if (!isFinite(requested) || requested < 0 || Math.floor(requested) !== requested) throw new Error("invalid-index");
      if (same) {
        if (requested >= sections[from[0]].slide_ids.length) throw new Error("invalid-index");
        var moved = sections[from[0]].slide_ids.splice(from[1], 1)[0];
        sections[from[0]].slide_ids.splice(requested, 0, moved);
        inverse = { op: "move_slide", slide_id: slideId, section_id: target, to_index: from[1] };
      } else {
        if (requested > sections[toIndex].slide_ids.length) throw new Error("invalid-index");
        var sourceId = sections[from[0]].id;
        var sourceName = sections[from[0]].name;
        var moving = sections[from[0]].slide_ids.splice(from[1], 1)[0];
        var removedSection = false;
        var targetPos = toIndex;
        if (!sections[from[0]].slide_ids.length) {
          sections.splice(from[0], 1);
          removedSection = true;
          if (from[0] < targetPos) targetPos -= 1;
        }
        sections[targetPos].slide_ids.splice(requested, 0, moving);
        inverse = { op: "move_slide", slide_id: slideId, section_id: sourceId, to_index: from[1] };
        if (removedSection) {
          inverse.section_name = sourceName;
          inverse.section_index = from[0];
        }
      }
    } else if (op === "insert_slide" || op === "insert") {
      var insertId = String(edit.slide_id || "").trim();
      if (!insertId) throw new Error("invalid-edit");
      if (findSlide(sections, insertId)) throw new Error("duplicate-slide-id");
      var insertTarget = sectionIndex(sections, target);
      if (insertTarget < 0) {
        if (!edit.section_name) throw new Error("unknown-section-id");
        insertTarget = edit.section_index === undefined ? sections.length : Number(edit.section_index);
        if (insertTarget < 0 || insertTarget > sections.length) throw new Error("invalid-index");
        sections.splice(insertTarget, 0, { id: target, name: String(edit.section_name), slide_ids: [] });
      }
      var insertAt = indexOf();
      if (insertAt === null) insertAt = sections[insertTarget].slide_ids.length;
      if (insertAt < 0 || insertAt > sections[insertTarget].slide_ids.length) throw new Error("invalid-index");
      sections[insertTarget].slide_ids.splice(insertAt, 0, insertId);
      inverse = { op: "delete_slide", slide_id: insertId };
    } else if (op === "delete_slide" || op === "delete") {
      var deleteId = String(edit.slide_id || "").trim();
      if (!deleteId) throw new Error("invalid-edit");
      var found = findSlide(sections, deleteId);
      if (!found) throw new Error("unknown-slide-id");
      var deletedSectionId = sections[found[0]].id;
      var deletedSectionName = sections[found[0]].name;
      sections[found[0]].slide_ids.splice(found[1], 1);
      var sectionRemoved = false;
      if (!sections[found[0]].slide_ids.length) {
        sections.splice(found[0], 1);
        sectionRemoved = true;
      }
      inverse = { op: "insert_slide", slide_id: deleteId, section_id: deletedSectionId, to_index: found[1] };
      if (sectionRemoved) {
        inverse.section_name = deletedSectionName;
        inverse.section_index = found[0];
      }
    } else if (op === "add_section" || op === "split_section") {
      var splitName = String(edit.name || "").trim();
      var splitSlide = String(edit.slide_id || "").trim();
      if (!splitName || !splitSlide) throw new Error("invalid-edit");
      var splitAt = findSlide(sections, splitSlide);
      if (!splitAt) throw new Error("unknown-slide-id");
      if (splitAt[1] === 0) throw new Error("empty-section");
      var splitId = String(edit.section_id || "").trim() || ("section-" + (sections.length + 1));
      if (sectionIndex(sections, splitId) >= 0) throw new Error("duplicate-section-id");
      var tail = sections[splitAt[0]].slide_ids.splice(splitAt[1]);
      sections.splice(splitAt[0] + 1, 0, { id: splitId, name: splitName, slide_ids: tail });
      inverse = { op: "remove_section", section_id: splitId };
    } else if (op === "remove_section" || op === "merge_section") {
      var removeAt = sectionIndex(sections, target);
      if (removeAt < 0) throw new Error("unknown-section-id");
      if (sections.length <= 1) throw new Error("last-section");
      var removed = sections.splice(removeAt, 1)[0];
      var dest = removeAt > 0 ? removeAt - 1 : 0;
      sections[dest].slide_ids = sections[dest].slide_ids.concat(removed.slide_ids);
      inverse = removed.slide_ids.length ? {
        op: "add_section", section_id: removed.id, name: removed.name, slide_id: removed.slide_ids[0]
      } : null;
    } else if (op === "move_section") {
      var moveAt = sectionIndex(sections, target);
      if (moveAt < 0) throw new Error("unknown-section-id");
      var moveTo = indexOf();
      if (moveTo === null) moveTo = moveAt;
      if (moveTo < 0 || moveTo >= sections.length) throw new Error("invalid-index");
      if (moveTo !== moveAt) {
        var section = sections.splice(moveAt, 1)[0];
        sections.splice(moveTo, 0, section);
      }
      inverse = { op: "move_section", section_id: target, to_index: moveAt };
    } else {
      throw new Error("unsupported-operation");
    }
    var nextOrder;
    if (op === "validate" || op === "validate_sections" ||
        op === "rename_section" || op === "rename") {
      nextOrder = order.slice();
      validatePlanner(nextOrder, sections);
    } else {
      nextOrder = [];
      sections.forEach(function (section) { nextOrder = nextOrder.concat(section.slide_ids); });
      validatePlanner(nextOrder, sections);
    }
    var membership = {};
    sections.forEach(function (section) {
      section.slide_ids.forEach(function (slide, index) {
        membership[slide] = { section_id: section.id, index: index };
      });
    });
    return { order: nextOrder, sections: sections, membership: membership, inverse: inverse };
  }
  window.GBSlidesSectionsFallback = { validate: validatePlanner, plan: fallbackPlan };
})(window);
