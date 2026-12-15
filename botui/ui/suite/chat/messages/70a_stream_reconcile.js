"use strict";

/* #3843 — reconcile the live streaming bubble block by block. The finished
   blocks keep their DOM nodes (and therefore the reader selection); only the
   unfinished tail is replaced or appended. */

function gbStreamNodeSignature(node) {
  if (!node) return "";
  if (node.nodeType === 3) return "#text\u0000" + node.nodeValue;
  if (node.nodeType === 8) return "#comment\u0000" + node.nodeValue;
  var html = typeof node.__gbStreamHtml === "string" ? node.__gbStreamHtml : (node.outerHTML || "");
  return (node.nodeName || "") + "\u0000" + html;
}
function gbStreamMark(node, html) {
  if (node && node.nodeType === 1 && typeof node.__gbStreamHtml !== "string") {
    node.__gbStreamHtml = html;
  }
}
function gbStreamOpenTag(node) {
  var html = node.outerHTML || "";
  var end = html.indexOf(">");
  return end < 0 ? html : html.slice(0, end + 1);
}
/* #3849 — a whitespace delta (" ", "\n", "\n\n") arrives as part of the same
   text run, so it must grow the text node it lands in instead of replacing
   it. Replacing the node re-parses the run through innerHTML and drops the
   reader's position in the unfinished tail; the value is copied verbatim (no
   trim) so leading and trailing whitespace survives every chunk. */
function gbStreamSyncTextNode(current, desired) {
  if (!current || !desired) return false;
  if (current.nodeType !== 3 || desired.nodeType !== 3) return false;
  var value = String(desired.nodeValue == null ? "" : desired.nodeValue);
  if (String(current.nodeValue == null ? "" : current.nodeValue) !== value) {
    current.nodeValue = value;
  }
  return true;
}
function gbStreamCanRecurse(current, desired) {
  if (!current || !desired || current.nodeType !== 1 || desired.nodeType !== 1) return false;
  if (current.nodeName !== desired.nodeName) return false;
  if (!/^(UL|OL|BLOCKQUOTE|TABLE|THEAD|TBODY|TR|DL)$/.test(current.nodeName)) return false;
  return gbStreamOpenTag(current) === gbStreamOpenTag(desired);
}
function gbStreamIsLiveArtifact(node) {
  return !!(node && node.nodeType === 1 && node.classList &&
    node.classList.contains("gb-live-artifact"));
}
/* #3859 — the message action bar lives inside `.message-content` but is not
   streamed prose. It keeps its DOM node (and therefore keyboard focus) while
   the text around it is reconciled; it is never removed or re-created. */
function gbStreamIsActionChrome(node) {
  return !!(node && node.nodeType === 1 && node.classList &&
    (node.classList.contains("message-actions") ||
     node.classList.contains("gb-artifact-btn") ||
     node.classList.contains("gb-retry-btn")));
}
function gbStreamIsPreserved(node) {
  return gbStreamIsLiveArtifact(node) || gbStreamIsActionChrome(node);
}
function gbStreamSelectionPoint(container, node, offset) {
  if (!node || !container.contains(node)) return null;
  var path = [];
  var walk = node;
  while (walk && walk !== container) {
    var parent = walk.parentNode;
    if (!parent) return null;
    path.unshift(Array.prototype.indexOf.call(parent.childNodes, walk));
    walk = parent;
  }
  if (walk !== container) return null;
  return { node: node, offset: offset, path: path };
}
function gbStreamSelectionSnapshot(container) {
  if (!container || typeof window.getSelection !== "function") return null;
  var selection = null;
  try { selection = window.getSelection(); } catch (e) { return null; }
  if (!selection || !selection.rangeCount) return null;
  var range = selection.getRangeAt(0);
  var start = gbStreamSelectionPoint(container, range.startContainer, range.startOffset);
  var end = gbStreamSelectionPoint(container, range.endContainer, range.endOffset);
  if (!start || !end) return null;
  var backward = !range.collapsed &&
    selection.anchorNode === end.node && selection.anchorOffset === end.offset;
  return { start: start, end: end, backward: backward };
}
function gbStreamSelectionNode(container, point) {
  if (!point) return null;
  var node = null;
  if (point.node && point.node.isConnected && container.contains(point.node)) {
    node = point.node;
  } else {
    node = container;
    for (var i = 0; i < point.path.length; i++) {
      if (!node || !node.childNodes) return null;
      node = node.childNodes[point.path[i]];
      if (!node) return null;
    }
  }
  var limit = point.offset;
  if (node.nodeType === 3) limit = Math.min(limit, (node.nodeValue || "").length);
  else if (node.nodeType === 1) limit = Math.min(limit, node.childNodes.length);
  return { node: node, offset: Math.max(0, limit) };
}
function gbStreamRestoreSelection(container, snapshot) {
  if (!snapshot || typeof window.getSelection !== "function") return;
  var start = gbStreamSelectionNode(container, snapshot.start);
  var end = gbStreamSelectionNode(container, snapshot.end);
  if (!start || !end) return;
  try {
    var selection = window.getSelection();
    if (!selection) return;
    var active = selection.rangeCount ? selection.getRangeAt(0) : null;
    var anchor = snapshot.backward ? end : start;
    var focus = snapshot.backward ? start : end;
    // Leave the browser's live range in place while the user is selecting text.
    if (active && active.startContainer === start.node && active.startOffset === start.offset &&
        active.endContainer === end.node && active.endOffset === end.offset &&
        (!snapshot.backward || (selection.anchorNode === anchor.node &&
          selection.anchorOffset === anchor.offset))) return;
    if (typeof selection.setBaseAndExtent === "function") {
      selection.setBaseAndExtent(anchor.node, anchor.offset, focus.node, focus.offset);
      return;
    }
    var doc = container.ownerDocument || document;
    if (typeof doc.createRange !== "function") return;
    var range = doc.createRange();
    range.setStart(start.node, start.offset);
    range.setEnd(end.node, end.offset);
    selection.removeAllRanges();
    selection.addRange(range);
  } catch (e) {   }
}
function gbStreamReconcileNodes(container, current, desired, anchor) {
  var common = 0;
  while (common < current.length && common < desired.length) {
    if (gbStreamSyncTextNode(current[common], desired[common])) {
      common++;
      continue;
    }
    if (gbStreamNodeSignature(current[common]) === gbStreamNodeSignature(desired[common])) {
      gbStreamMark(current[common], desired[common].outerHTML);
      common++;
      continue;
    }
    if (gbStreamCanRecurse(current[common], desired[common])) {
      gbStreamReconcileNodes(
        current[common],
        Array.prototype.slice.call(current[common].childNodes),
        Array.prototype.slice.call(desired[common].childNodes),
        null
      );
      common++;
      continue;
    }
    break;
  }
  for (var i = current.length - 1; i >= common; i--) {
    container.removeChild(current[i]);
  }
  for (var j = common; j < desired.length; j++) {
    var node = desired[j];
    if (node.nodeType === 1) node.__gbStreamHtml = node.outerHTML;
    if (anchor && anchor.parentNode === container) container.insertBefore(node, anchor);
    else container.appendChild(node);
  }
}
function gbStreamPrefixLength(container, desiredPrefix) {
  if (typeof container.__gbStreamPrefixCount === "number") {
    return Math.min(container.__gbStreamPrefixCount, container.childNodes.length);
  }
  var nodes = container.childNodes;
  var structural = 0;
  for (var i = 0; i < nodes.length; i++) {
    var node = nodes[i];
    if (node.nodeType === 3 && !String(node.nodeValue || "").trim()) continue;
    if (node.nodeType === 1 && node.classList &&
        (node.classList.contains("thinking-section") || node.classList.contains("gb-tool-card"))) {
      structural++;
      continue;
    }
    break;
  }
  if (structural > 0) return structural;
  var matched = 0;
  while (matched < desiredPrefix.length && matched < nodes.length &&
      gbStreamNodeSignature(nodes[matched]) === gbStreamNodeSignature(desiredPrefix[matched])) {
    matched++;
  }
  return matched === desiredPrefix.length ? matched : 0;
}
function reconcileStreamingContent(container, prefixHtml, bodyHtml) {
  if (!container) return;
  var doc = container.ownerDocument || document;
  var prefixHost = doc.createElement("div");
  prefixHost.innerHTML = prefixHtml || "";
  var bodyHost = doc.createElement("div");
  bodyHost.innerHTML = bodyHtml || "";
  var desiredPrefix = Array.prototype.slice.call(prefixHost.childNodes);
  var desiredBody = Array.prototype.slice.call(bodyHost.childNodes);
  var current = Array.prototype.slice.call(container.childNodes);
  var preserved = [];
  var managed = [];
  for (var i = 0; i < current.length; i++) {
    if (gbStreamIsPreserved(current[i])) preserved.push(current[i]);
    else managed.push(current[i]);
  }
  var tailAnchor = preserved.length ? preserved[0] : null;
  var selection = gbStreamSelectionSnapshot(container);
  /* Offline DOM stubs have no HTML parser: keep the historical string render
     so those harnesses still observe the streamed text. */
  if (!prefixHost.childNodes.length && !bodyHost.childNodes.length &&
      (prefixHtml || bodyHtml || container.childNodes.length)) {
    container.innerHTML = (prefixHtml || "") + (bodyHtml || "");
    for (var p = 0; p < preserved.length; p++) container.appendChild(preserved[p]);
    container.__gbStreamPrefixCount = 0;
    gbStreamRestoreSelection(container, selection);
    return;
  }
  var prefixCount = Math.min(gbStreamPrefixLength(container, desiredPrefix), managed.length);
  var currentPrefix = managed.slice(0, prefixCount);
  var currentBody = managed.slice(prefixCount);
  var bodyAnchor = currentBody.length ? currentBody[0] : tailAnchor;
  gbStreamReconcileNodes(container, currentPrefix, desiredPrefix, bodyAnchor);
  gbStreamReconcileNodes(container, currentBody, desiredBody, tailAnchor);
  container.__gbStreamPrefixCount = desiredPrefix.length;
  gbStreamRestoreSelection(container, selection);
}
