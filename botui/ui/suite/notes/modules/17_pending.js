"use strict";

/*
 * Sticky Notes pending creates (#4134).
 * A note added before the server list was known is kept in local storage with
 * `pending: true`. The next successful sync shows it on the board as a normal
 * card and posts it exactly once, so an older GET can never drop it. The core
 * store owns the network and rendering; this module owns only the local queue.
 */
(function () {
  if (!window.GBNotes) return;

  var KEY = "gb-sticky-notes";
  var flushing = false;

  function read() {
    try {
      return gbStoreGet(KEY, []);
    } catch (err) {
      return [];
    }
  }

  function write(list) {
    try {
      localStorage.setItem(KEY, JSON.stringify(list));
    } catch (err) {
      window.gbLogError ? gbLogError(err, "notes-pending") : console.error("notes-pending", err);
    }
  }

  function pending() {
    return read().filter(function (note) {
      return note && note.pending === true;
    });
  }

  function merge(notes) {
    pending().forEach(function (note) {
      notes.unshift(Object.assign({}, note, {
        id: "pending-" + note.ts,
        role: "owner",
        mine: true,
      }));
    });
    return notes;
  }

  function forget(ts) {
    write(read().filter(function (note) {
      return !(note && note.pending === true && Number(note.ts) === Number(ts));
    }));
  }

  // post is the store's api(); onCreated(created, note) reconciles the board.
  function flush(post, onCreated, onError) {
    if (flushing) return;
    var queue = pending();
    if (!queue.length) return;
    flushing = true;
    var index = 0;
    function next() {
      if (index >= queue.length) { flushing = false; return; }
      var note = queue[index];
      index += 1;
      post("/api/notes", {
        method: "POST",
        body: JSON.stringify({ text: note.text, color: note.color, x: note.x, y: note.y }),
      }).then(function (created) {
        forget(note.ts);
        onCreated(created, note);
        next();
      }).catch(function (err) {
        flushing = false;
        if (onError) onError(err, note);
      });
    }
    next();
  }

  window.GBNotesPending = {
    pending: pending,
    merge: merge,
    forget: forget,
    flush: flush,
  };
})();
