"use strict";

(function (D) {
  let worker, pending, serial = 0;

  function snapshot(editor) {
    if (editor.tagName === "TEXTAREA") {
      return { text: editor.value, start: editor.selectionStart, end: editor.selectionEnd,
        backward: editor.selectionDirection === "backward" };
    }
    const selection = window.getSelection();
    if (!selection.rangeCount || !editor.contains(selection.anchorNode) ||
        !editor.contains(selection.focusNode)) return null;
    const range = document.createRange();
    range.selectNodeContents(editor);
    range.setEnd(selection.anchorNode, selection.anchorOffset);
    const anchor = range.toString().length;
    range.setEnd(selection.focusNode, selection.focusOffset);
    const focus = range.toString().length;
    return { text: editor.textContent, start: Math.min(anchor, focus),
      end: Math.max(anchor, focus), backward: anchor > focus };
  }

  function apply(editor, {text, start, end}, backward) {
    if (editor.tagName === "TEXTAREA") {
      editor.value = text;
      editor.setSelectionRange(start, end, backward ? "backward" : "forward");
    } else {
      editor.textContent = text;
      const node = editor.firstChild;
      // A trailing break needs a line box for the caret in contenteditable.
      if (text.endsWith("\n")) editor.appendChild(document.createElement("br"));
      window.getSelection().setBaseAndExtent(node, backward ? end : start,
        node, backward ? start : end);
    }
    editor.dispatchEvent(new Event("input", { bubbles: true }));
  }

  function cancel() {
    if (!pending) return;
    clearTimeout(pending.timer);
    pending.editor.removeEventListener("blur", cancel);
    pending.editor.removeEventListener("input", cancel);
    pending.editor.removeEventListener("compositionstart", cancel);
    pending = null;
  }

  function cycle(editor, original, queued) {
    const id = ++serial;
    try {
      if (!worker) {
        worker = new Worker("/suite/sheet/js/sheet-input-worker.js");
        worker.onerror = () => {
          cancel();
          worker.terminate();
          worker = null;
        };
        worker.onmessage = ({data}) => {
          if (!pending || data.id !== pending.id) return;
          const {editor, original, queued} = pending;
          cancel();
          if (!data.changed || !editor.isConnected || document.activeElement !== editor) return;
          const current = snapshot(editor);
          if (!current || Object.keys(original).some(key => original[key] !== current[key])) return;
          apply(editor, data, original.backward);
          if (queued) cycle(editor, snapshot(editor), queued - 1);
        };
      }
      pending = { id, editor, original, queued, timer: setTimeout(cancel, 2000) };
      editor.addEventListener("blur", cancel);
      editor.addEventListener("input", cancel);
      editor.addEventListener("compositionstart", cancel);
      worker.postMessage({ id, command: 0, ...original });
    } catch {
      cancel();
    }
  }

  D.handleCellInput = function (e, editor) {
    if (e.isComposing || e.keyCode === 229 || e.ctrlKey || e.metaKey || e.shiftKey) return false;
    const newline = e.key === "Enter" && e.altKey;
    if (!newline && (e.key !== "F4" || e.altKey)) return false;
    e.preventDefault();
    e.stopPropagation();
    const current = snapshot(editor);
    if (!current) return true;
    if (!newline && pending && pending.editor === editor &&
        Object.keys(current).every(key => pending.original[key] === current[key])) {
      pending.queued++;
      return true;
    }
    cancel();
    const {text, start, end} = current;
    if (newline) {
      apply(editor, {text: text.slice(0, start) + "\n" + text.slice(end),
        start: start + 1, end: start + 1}, false);
    } else if (text.startsWith("=")) {
      cycle(editor, current, 0);
    }
    return true;
  };
})(window.SheetDefaults);
