"use strict";

(function (root) {
  function fail(message) { throw new Error(message); }
  function day(value, field) {
    if (typeof value !== "string" || !/^\d{4}-\d{2}-\d{2}$/.test(value)) fail("invalid_" + field);
    var date = new Date(value + "T00:00:00Z");
    if (!isFinite(date.getTime()) || date.toISOString().slice(0, 10) !== value) fail("invalid_" + field);
    return Math.floor(date.getTime() / 86400000);
  }
  function iso(value) { return new Date(value * 86400000).toISOString().slice(0, 10); }
  function workday(value) { var weekday = new Date(value * 86400000).getUTCDay(); return weekday !== 0 && weekday !== 6; }
  function nextWorkday(value) { while (!workday(value)) value += 1; return value; }
  function addWorkdays(start, count) {
    var cursor = nextWorkday(start);
    var weeks = Math.floor((count - 1) / 5);
    cursor += weeks * 7;
    if (cursor > day("9999-12-31", "end")) fail("date_out_of_range");
    for (var n = 1; n < count - weeks * 5; n += 1) { cursor += 1; cursor = nextWorkday(cursor); }
    return cursor;
  }
  function calculate(rows, targetEnd) {
    if (!Array.isArray(rows)) fail("invalid_rows");
    var endLimit = day(targetEnd, "target_end"), byKey = Object.create(null), inputs = [];
    rows.forEach(function (row, index) {
      if (!row || typeof row.key !== "string" || !row.key || byKey[row.key]) fail("invalid_key");
      var start = day(row.start, "start"), due = day(row.due, "due");
      if (due < start || !Number.isFinite(row.hours) || row.hours < 0 ||
          !Number.isFinite(row.available) || row.available < 0 || !Array.isArray(row.dependencies)) fail("invalid_row");
      var entry = { row: row, index: index, start: start, due: due, deps: row.dependencies.slice(), state: 0 };
      byKey[row.key] = entry; inputs.push(entry);
    });
    function place(entry) {
      if (entry.state === 1) fail("dependency_cycle");
      if (entry.state === 2) return;
      entry.state = 1;
      var start = nextWorkday(entry.start);
      entry.deps.forEach(function (key) {
        var predecessor = byKey[key];
        if (!predecessor) fail("missing_dependency");
        place(predecessor);
        start = Math.max(start, nextWorkday(predecessor.finish + 1));
      });
      entry.calculatedStart = start;
      entry.finish = addWorkdays(start, Math.max(1, Math.ceil(entry.row.hours / 8)));
      if (entry.finish > day("9999-12-31", "end")) fail("date_out_of_range");
      entry.uncovered = Math.max(0, entry.row.hours - entry.row.available);
      entry.outside = entry.finish > entry.due || entry.finish > endLimit;
      entry.state = 2;
    }
    inputs.forEach(place);
    var output = inputs.map(function (entry) {
      return Object.assign({}, entry.row, { calculatedStart: iso(entry.calculatedStart), finish: iso(entry.finish),
        uncovered: entry.uncovered, outside: entry.outside });
    });
    return { rows: output, uncovered: output.reduce(function (sum, row) { return sum + row.uncovered; }, 0),
      outside: output.filter(function (row) { return row.outside; }) };
  }
  root.ProjectGrowthSchedule = { calculate: calculate };
})(window);
