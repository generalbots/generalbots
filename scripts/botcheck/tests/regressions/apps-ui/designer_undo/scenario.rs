//! End-to-end scenario run inside QuickJS against the shipped Designer modules.

pub const SCENARIO_JS: &str = r##"
function assert(condition, message) {
  if (!condition) throw new Error("assertion failed: " + message);
}
function S() { return window.GBDesignerState; }
function node(id) { return S().nodes.get(id); }
function inlineInput(id, field) {
  var el = document.getElementById(id);
  assert(el, "node element " + id);
  var input = el.querySelector('[data-field="' + field + '"]');
  assert(input, "inline field " + id + "." + field);
  return input;
}
function propertyInput(field) {
  var input = document.getElementById('properties-content').querySelector('[data-field="' + field + '"]');
  assert(input, "properties field " + field);
  return input;
}
function editInline(id, field, value) {
  var input = inlineInput(id, field);
  input.value = value;
  input.trigger('change');
}
function editProperty(field, value) {
  var input = propertyInput(field);
  input.value = value;
  input.trigger('change');
}
function clickToolbar(id) {
  var match = __DESIGNER_HTML__.match(new RegExp('id="' + id + '"[^>]*onclick="([^"]+)"'));
  assert(match, "toolbar onclick for " + id);
  eval(match[1]);
}
function pressShortcut(key, extra) {
  var event = {
    type: 'keydown',
    key: key,
    ctrlKey: Boolean(extra && extra.ctrlKey),
    metaKey: Boolean(extra && extra.metaKey),
    shiftKey: Boolean(extra && extra.shiftKey),
    altKey: false,
    target: extra && extra.target || null
  };
  event.preventDefault = function () { event.defaultPrevented = true; };
  event.stopPropagation = function () {};
  (documentListeners.keydown || []).slice().forEach(function (fn) { fn(event, true); });
  return event;
}
function exportWaitValue() {
  var match = generateBasCode().match(/WAIT\s+(\d+)/);
  assert(match, "export contains WAIT");
  return match[1];
}
function historyNodeDuration(index, id) {
  var found = S().history[index].nodes.filter(function (item) { return item.id === id; })[0];
  assert(found, "history node " + id + " at " + index);
  return found.fields.duration;
}
function durationAgrees(expected, label) {
  assert(node('node-1').fields.duration === expected, label + ": model=" + node('node-1').fields.duration);
  assert(inlineInput('node-1', 'duration').value === expected, label + ": inline input");
  assert(propertyInput('duration').value === expected, label + ": properties input");
  assert(exportWaitValue() === expected, label + ": export");
}

initKeyboardShortcuts();

// Issue reproduction: WAIT defaults to 5, edit to 10, toolbar Undo returns 5.
createNode('WAIT', 100, 100);
assert(S().history.length === 1 && S().historyIndex === 0, "creation records history");
window.selectNode('node-1');
durationAgrees('5', "initial WAIT");
editInline('node-1', 'duration', '10');
assert(S().history.length === 2 && S().historyIndex === 1, "inline edit records history");
assert(historyNodeDuration(0, 'node-1') === '5', "past snapshot keeps original field");
assert(historyNodeDuration(1, 'node-1') === '10', "new snapshot records edited field");
clickToolbar('btn-undo');
assert(S().historyIndex === 0, "toolbar Undo moves history index");
durationAgrees('5', "toolbar Undo");
clickToolbar('btn-redo');
assert(S().historyIndex === 1, "toolbar Redo moves history index");
durationAgrees('10', "toolbar Redo");

// Deep clone nested data on save and restore.
var liveWait = node('node-1');
liveWait.fields.meta = { tags: ['a', { deep: 'one' }] };
saveToHistory();
assert(S().historyIndex === 2, "nested field records history");
liveWait.fields.meta.tags[1].deep = 'mutated';
assert(S().history[2].nodes[0].fields.meta.tags[1].deep === 'one', "snapshot clones nested data");
clickToolbar('btn-undo');
clickToolbar('btn-redo');
var restoredWait = node('node-1');
assert(restoredWait.fields.meta.tags[1].deep === 'one', "restore keeps nested value");
restoredWait.fields.meta.tags[1].deep = 'changed';
assert(S().history[2].nodes[0].fields.meta.tags[1].deep === 'one', "restored node is independent of history");

// Properties-panel edit, undo, third value discards redo branch, later edits keep history.
editProperty('duration', '12');
assert(S().history.length === 4 && S().historyIndex === 3, "properties edit records history");
durationAgrees('12', "properties edit");
clickToolbar('btn-undo');
durationAgrees('10', "Undo after properties edit");
editInline('node-1', 'duration', '15');
assert(S().history.length === 4 && S().historyIndex === 3, "new edit drops discarded redo branch");
assert(historyNodeDuration(0, 'node-1') === '5', "first snapshot unchanged");
assert(historyNodeDuration(1, 'node-1') === '10', "restored snapshot unchanged");
assert(historyNodeDuration(2, 'node-1') === '10', "nested snapshot unchanged");
assert(historyNodeDuration(3, 'node-1') === '15', "third value recorded");
assert(S().history.every(function (snapshot) {
  return snapshot.nodes[0].fields.duration !== '12';
}), "discarded redo branch stays discarded");
editProperty('duration', '18');
assert(S().history.length === 5 && S().historyIndex === 4, "subsequent edit records history");
assert(historyNodeDuration(0, 'node-1') === '5', "later edit keeps snapshot 0");
assert(historyNodeDuration(1, 'node-1') === '10', "later edit keeps snapshot 1");
assert(historyNodeDuration(2, 'node-1') === '10', "later edit keeps snapshot 2");
assert(historyNodeDuration(3, 'node-1') === '15', "later edit keeps snapshot 3");
durationAgrees('18', "subsequent properties edit");
pressShortcut('z', { ctrlKey: true });
assert(S().historyIndex === 3, "Ctrl+Z runs Undo");
durationAgrees('15', "Ctrl+Z");
pressShortcut('y', { ctrlKey: true });
assert(S().historyIndex === 4, "Ctrl+Y runs Redo");
durationAgrees('18', "Ctrl+Y");
clickToolbar('btn-undo');
durationAgrees('15', "toolbar Undo after shortcut");

// Inline and properties edits plus movement and connections on multiple nodes.
clearDesign();
createNode('TALK', 100, 100);
createNode('WAIT', 400, 100);
editInline('node-1', 'message', 'Alpha');
editInline('node-2', 'duration', '10');
window.selectNode('node-2');
var waitEl = document.getElementById('node-2');
startNodeDrag({ pointerId: 7, clientX: 400, clientY: 100 }, node('node-2'), waitEl);
waitEl.trigger('pointermove', { pointerId: 7, clientX: 500, clientY: 160 });
waitEl.trigger('pointerup', { pointerId: 7, clientX: 500, clientY: 160 });
assert(node('node-2').x === 500 && node('node-2').y === 160, "drag updates model position");
assert(waitEl.style.left === '500px' && waitEl.style.top === '160px', "drag updates DOM position");
var latestNodes = S().history[S().historyIndex].nodes;
var movedSnapshot = latestNodes.filter(function (item) { return item.id === 'node-2'; })[0];
assert(movedSnapshot.x === 500 && movedSnapshot.y === 160, "move is recorded in history");
startConnection('node-1', 'output');
endConnection('node-2', 'input');
assert(S().connections.length === 1, "connection added");
assert(S().connections[0].from === 'node-1' && S().connections[0].fromPort === 'output'
  && S().connections[0].to === 'node-2' && S().connections[0].toPort === 'input', "connection endpoints kept");
assert(S().history[S().historyIndex].connections.length === 1, "connection recorded in history");
clickToolbar('btn-undo');
assert(S().connections.length === 0, "Undo removes connection");
assert(node('node-1').fields.message === 'Alpha' && node('node-2').fields.duration === '10', "field edits survive connection Undo");
assert(node('node-2').x === 500 && node('node-2').y === 160, "move survives connection Undo");
assert(inlineInput('node-1', 'message').value === 'Alpha', "canvas textarea agrees after Undo");
assert(document.getElementById('node-2').style.left === '500px', "canvas position agrees after Undo");
clickToolbar('btn-redo');
assert(S().connections.length === 1 && S().connections[0].to === 'node-2', "Redo restores connection");
assert(node('node-1').fields.message === 'Alpha' && node('node-2').fields.duration === '10', "field edits survive connection Redo");
assert(node('node-2').x === 500 && node('node-2').y === 160, "move survives connection Redo");
var code = generateBasCode();
assert(code.indexOf('TALK "Alpha"') !== -1 && code.indexOf('WAIT 10') !== -1, "export agrees with Redo state");

// Connection objects are deep cloned in history too.
S().connections[0].extra = { nested: { flag: 'old' } };
saveToHistory();
S().connections[0].extra.nested.flag = 'live';
assert(S().history[S().historyIndex].connections[0].extra.nested.flag === 'old', "connection snapshot is deep cloned");
clickToolbar('btn-undo');
clickToolbar('btn-redo');
assert(S().connections[0].extra.nested.flag === 'old', "restore keeps connection nested value");
S().connections[0].extra.nested.flag = 'changed';
assert(S().history[S().historyIndex].connections[0].extra.nested.flag === 'old', "restored connection is independent");

// Native text editing and shortcuts in other windows must not act on the canvas.
window.selectNode('node-1');
var textTarget = inlineInput('node-1', 'message');
var container = new Element('div');
container.className = 'designer-container';
container.appendChild(document.getElementById('canvas-inner'));
var before = S().historyIndex;
assert(!pressShortcut('z', {ctrlKey: true, target: textTarget}).defaultPrevented, "native text undo");
pressShortcut('Delete', {target: textTarget});
pressShortcut('Delete', {target: new Element('button')});
assert(S().historyIndex === before && node('node-1'), "typing and events outside Designer preserve selection");

S().driveSource = {bucket: 'example', path: 'previous.bas'};
document.getElementById('current-filename').value = 'previous.bas';
document.getElementById('selected-file').value = 'previous.bas';
S().selectedNodes = new Set(['node-1']);
clearDesign();
assert(!S().driveSource && !document.getElementById('selected-file').value &&
  !document.getElementById('current-filename').value, "New cannot overwrite the previous file");
assert(!S().selectedNodes.size && !S().selectedNode, "New clears all previous selections");
createNode('WAIT', 0, 0);
initKeyboardShortcuts();
pressShortcut('z', {ctrlKey: true});
assert(!S().nodes.size, "Undo removes the first insertion on a new canvas");
pressShortcut('Z', {ctrlKey: true, shiftKey: true});
assert(S().nodes.size === 1, "Ctrl+Shift+Z restores the first insertion");
parseBasicCodeToNodes('WAIT 3\nWAIT 8');
pressShortcut('z', {ctrlKey: true});
assert(S().nodes.size === 2 && node('node-2').fields.duration === '8', "Undo never removes part of a file load");
globalThis.__DESIGNER_UNDO_OK__ = 'ok';
"##;
