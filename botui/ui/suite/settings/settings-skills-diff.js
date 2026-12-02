"use strict";

/* Line-level diff for a learned skill (#3099).

   Sibling of settings-skills.js and settings-skills-learned.js, loaded by the
   review panel before it first renders. It mirrors
   `botsources::skills_learning::diff::line_diff`: the same LCS walk over the
   two line lists, the same kind names (context / added / removed) and the same
   wholesale-replacement fallback for an oversized document, so what the reviewer
   reads in the card is the diff the backend would compute for the same pair of
   documents. */

(function (ns) {
  var shared = ns && ns.shared;
  if (!shared) return;
  var t = shared.t;
  var MAX_DIFF_LINES = 400;

  /// LCS line diff: unchanged lines are context, the rest is added or removed.
  /// A pathological body degrades to a wholesale replacement instead of a
  /// quadratic table.
  function of(oldText, newText) {
    var oldLines = String(oldText).split("\n");
    var newLines = String(newText).split("\n");
    var rows = oldLines.length;
    var cols = newLines.length;
    var lines = [];
    if (rows === 0 && cols === 0) return lines;
    if (rows * cols > 250000) {
      oldLines.forEach(function (text) {
        lines.push({ kind: "removed", text: text });
      });
      newLines.forEach(function (text) {
        lines.push({ kind: "added", text: text });
      });
      return lines;
    }
    var table = [];
    for (var i = 0; i <= rows; i++) table.push(new Array(cols + 1).fill(0));
    for (var r = rows - 1; r >= 0; r--) {
      for (var c = cols - 1; c >= 0; c--) {
        table[r][c] =
          oldLines[r] === newLines[c]
            ? table[r + 1][c + 1] + 1
            : Math.max(table[r + 1][c], table[r][c + 1]);
      }
    }
    var a = 0;
    var b = 0;
    while (a < rows && b < cols) {
      if (oldLines[a] === newLines[b]) {
        lines.push({ kind: "context", text: oldLines[a] });
        a++;
        b++;
      } else if (table[a + 1][b] >= table[a][b + 1]) {
        lines.push({ kind: "removed", text: oldLines[a] });
        a++;
      } else {
        lines.push({ kind: "added", text: newLines[b] });
        b++;
      }
    }
    while (a < rows) {
      lines.push({ kind: "removed", text: oldLines[a] });
      a++;
    }
    while (b < cols) {
      lines.push({ kind: "added", text: newLines[b] });
      b++;
    }
    return lines;
  }

  function count(lines, kind) {
    return lines.filter(function (line) {
      return line.kind === kind;
    }).length;
  }

  function summary(lines) {
    return t("settings-skill-diff-summary", "{ $added } added, { $removed } removed", {
      added: count(lines, "added"),
      removed: count(lines, "removed"),
    });
  }

  /// One span per line, marked with the kind the stylesheet tints. A long diff
  /// is capped and the remainder is reported as a count.
  function markup(lines) {
    var text = lines
      .slice(0, MAX_DIFF_LINES)
      .map(function (line) {
        var marker = line.kind === "added" ? "+" : line.kind === "removed" ? "-" : " ";
        var tone = line.kind === "added" ? " is-added" : line.kind === "removed" ? " is-removed" : "";
        return (
          '<span class="settings-skill-diff-line' + tone + '">' + marker + " " + shared.escapeHtml(line.text) + "</span>"
        );
      })
      .join("");
    if (lines.length > MAX_DIFF_LINES) {
      text +=
        '<span class="settings-skill-diff-line is-context">' +
        shared.escapeHtml(
          t("settings-skill-diff-truncated", "… { $count } more lines", {
            count: lines.length - MAX_DIFF_LINES,
          })
        ) +
        "</span>";
    }
    return text;
  }

  ns.diff = {
    of: of,
    count: count,
    summary: summary,
    markup: markup,
  };
})((window.GBSettingsSkills = window.GBSettingsSkills || {}));