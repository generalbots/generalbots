function __docs4208RunCase(spec) {
  try {
    __docs4208Reset();
    if (spec.setup) spec.setup();
    var html = spec.html || STRICT_TABLE;
    var table = __docs4208Attach(html);
    __docs4208CheckA11y(table, spec.name + " baseline");
    var cells = spec.select(table);
    __docs4208SelectCells(cells);
    var beforeHtml = __docs4208Article.innerHTML;
    var beforeLayout = __docs4208Layout(table);
    var beforeFocus = __docs4208FocusSnapshot(table);
    var savesBefore = __docs4208Events.saves.length;
    var result = spec.run(window.DocsTables, table);
    if (spec.noop) {
      __docs4208Check(result === false, spec.name + ": operation rejected");
      __docs4208Check(__docs4208Article.innerHTML === beforeHtml, spec.name + ": rejected op leaves structure unchanged");
      __docs4208Check(JSON.stringify(__docs4208Layout(table)) === JSON.stringify(beforeLayout),
        spec.name + ": rejected op leaves rendered layout unchanged");
      __docs4208Check(JSON.stringify(__docs4208FocusSnapshot(table)) === JSON.stringify(beforeFocus),
        spec.name + ": rejected op leaves focus unchanged");
      __docs4208Check(__docs4208Events.saves.length === savesBefore, spec.name + ": rejected op does not save");
      __docs4208Check(window.gbFormat("undo") === false, spec.name + ": rejected op adds no undo entry");
      if (spec.structure) spec.structure(table, spec.name + " rejected");
      if (spec.verify) spec.verify(table, spec.name + " rejected");
      __docs4208CheckA11y(table, spec.name + " rejected");
      return;
    }
    __docs4208Check(result === true, spec.name + ": operation succeeds");
    var afterTable = __docs4208Article.querySelector("table");
    __docs4208Check(afterTable === table, spec.name + ": live table node is patched in place");
    var afterHtml = __docs4208Article.innerHTML;
    var afterLayout = __docs4208Layout(table);
    var afterFocus = __docs4208FocusSnapshot(table);
    __docs4208Check(afterHtml !== beforeHtml, spec.name + ": changes serialized structure");
    __docs4208Check(JSON.stringify(afterLayout) !== JSON.stringify(beforeLayout),
      spec.name + ": changes rendered layout signature");
    __docs4208Check(afterFocus.inTable && afterFocus.anchorInTable && afterFocus.focusInTable,
      spec.name + ": keyboard focus stays inside the table after op");
    if (spec.focus) {
      __docs4208Check(afterFocus.row === spec.focus[0] && afterFocus.col === spec.focus[1],
        spec.name + ": focus lands on the expected cell " + spec.focus.join(","));
    }
    __docs4208Check(__docs4208Events.saves.length === savesBefore + 1, spec.name + ": operation saves once");
    var savedAfter = __docs4208Events.saves[__docs4208Events.saves.length - 1];
    __docs4208Check(!!savedAfter && savedAfter.id === "doc-4208" &&
      savedAfter.html === __docs4208Article.innerHTML,
      spec.name + ": saved content matches live DOM after op");
    if (spec.structure) spec.structure(table, spec.name + " after");
    if (spec.verify) spec.verify(table, spec.name + " after");
    __docs4208CheckA11y(table, spec.name + " after");

    __docs4208Check(window.gbFormat("undo") === true, spec.name + ": one undo step applies");
    __docs4208Check(__docs4208Article.innerHTML === beforeHtml,
      spec.name + ": undo restores serialized structure");
    var undoneTable = __docs4208Article.querySelector("table");
    __docs4208Check(JSON.stringify(__docs4208Layout(undoneTable)) === JSON.stringify(beforeLayout),
      spec.name + ": undo restores rendered layout");
    var undoneFocus = __docs4208FocusSnapshot(undoneTable);
    __docs4208Check(JSON.stringify(undoneFocus) === JSON.stringify(beforeFocus),
      spec.name + ": undo restores keyboard focus");
    __docs4208Check(__docs4208Events.saves.length === savesBefore + 2, spec.name + ": undo saves once");
    var savedUndo = __docs4208Events.saves[__docs4208Events.saves.length - 1];
    __docs4208Check(!!savedUndo && savedUndo.id === "doc-4208" &&
      savedUndo.html === __docs4208Article.innerHTML,
      spec.name + ": saved content matches restored DOM after undo");
    if (spec.structure) spec.structure(undoneTable, spec.name + " undo", "undo");
    __docs4208CheckA11y(undoneTable, spec.name + " undo");

    __docs4208Check(window.gbFormat("redo") === true, spec.name + ": one redo step applies");
    __docs4208Check(__docs4208Article.innerHTML === afterHtml,
      spec.name + ": redo restores serialized structure");
    var redoneTable = __docs4208Article.querySelector("table");
    __docs4208Check(JSON.stringify(__docs4208Layout(redoneTable)) === JSON.stringify(afterLayout),
      spec.name + ": redo restores rendered layout");
    var redoneFocus = __docs4208FocusSnapshot(redoneTable);
    __docs4208Check(JSON.stringify(redoneFocus) === JSON.stringify(afterFocus),
      spec.name + ": redo restores keyboard focus");
    __docs4208Check(__docs4208Events.saves.length === savesBefore + 3, spec.name + ": redo saves once");
    var savedRedo = __docs4208Events.saves[__docs4208Events.saves.length - 1];
    __docs4208Check(!!savedRedo && savedRedo.id === "doc-4208" &&
      savedRedo.html === __docs4208Article.innerHTML,
      spec.name + ": saved content matches live DOM after redo");
    if (spec.structure) spec.structure(redoneTable, spec.name + " redo", "redo");
    if (spec.verify) spec.verify(redoneTable, spec.name + " redo");
    __docs4208CheckA11y(redoneTable, spec.name + " redo");
  } catch (error) {
    __docs4208Failures.push(spec.name + " threw: " + (error && error.message ? error.message : String(error)));
  }
}

globalThis.__runDocs4208 = function () {
  __docs4208Passed = 0;
  __docs4208Failures = [];
  __docs4208Document.body.replaceChildren(__docs4208Article);
  __docs4208Article.replaceChildren();
  __docs4208Selection._ranges = [];
  __docs4208Selection.anchorNode = null;
  __docs4208Selection.focusNode = null;
  __docs4208Events.saves = [];
  __docs4208Events.formats = [];
  __docs4208Events.styles = [];

  var qtyCell = function (table) { return [__docs4208CellOf(table, "row-a", 1)]; };

  var cases = [
    {
      name: "toggleShading",
      select: qtyCell,
      run: function (NS) { return NS.ops.toggleShading(); },
      focus: [1, 1],
      structure: __docs4208CheckStrict,
      verify: function (table, label) {
        __docs4208Check(__docs4208CellOf(table, "row-a", 1).classList.contains("docs-cell-shade"),
          label + ": target cell shaded");
      },
    },
    {
      name: "vAlign",
      select: qtyCell,
      run: function (NS) { return NS.ops.vAlign("middle"); },
      focus: [1, 1],
      structure: __docs4208CheckStrict,
      verify: function (table, label) {
        var cell = __docs4208CellOf(table, "row-a", 1);
        __docs4208Check(cell.classList.contains("docs-cell-valign-middle"),
          label + ": vertical alignment class applied");
      },
    },
    {
      name: "setColumnWidth",
      select: qtyCell,
      run: function (NS) { return NS.ops.setColumnWidth(217); },
      focus: [1, 1],
      structure: __docs4208CheckStrict,
      verify: function (table, label) {
        __docs4208Check((table.querySelector("#col-b").getAttribute("style") || "").indexOf("217px") >= 0,
          label + ": matching col definition updated to 217px");
        __docs4208Check((__docs4208CellOf(table, "row-a", 1).getAttribute("style") || "").indexOf("217px") >= 0,
          label + ": column cells updated to 217px");
        __docs4208Check((table.querySelector("#col-a").getAttribute("style") || "").indexOf("80%") >= 0,
          label + ": other col definition preserved");
      },
    },
    {
      name: "autofitContents",
      select: qtyCell,
      run: function (NS) { return NS.ops.autofit("contents"); },
      focus: [1, 1],
      structure: __docs4208CheckStrict,
      verify: function (table, label) {
        var style = table.getAttribute("style") || "";
        __docs4208Check(table.getAttribute("data-docs-tbl-fit") === "contents" &&
          table.classList.contains("docs-tbl-fit-contents"), label + ": contents policy marked");
        __docs4208Check(!/(?:^|;)\s*width\s*:/i.test(style), label + ": contents policy clears table width");
        __docs4208Check(/margin-left\s*:\s*20px/.test(style) && /background/.test(style),
          label + ": contents policy keeps unrelated table style");
      },
    },
    {
      name: "autofitPage",
      select: qtyCell,
      run: function (NS) { return NS.ops.autofit("page"); },
      focus: [1, 1],
      structure: __docs4208CheckStrict,
      verify: function (table, label) {
        var style = table.getAttribute("style") || "";
        __docs4208Check(table.getAttribute("data-docs-tbl-fit") === "page" &&
          table.classList.contains("docs-tbl-fit-page"), label + ": page policy marked");
        __docs4208Check(/width\s*:\s*100%/.test(style) && /table-layout\s*:\s*auto/.test(style),
          label + ": page policy uses 100% auto layout");
        __docs4208Check(/margin-left\s*:\s*20px/.test(style) && /background/.test(style),
          label + ": page policy keeps unrelated table style");
      },
    },
    {
      name: "autofitFixed",
      select: qtyCell,
      run: function (NS) { return NS.ops.autofit("fixed", 300); },
      focus: [1, 1],
      structure: __docs4208CheckStrict,
      verify: function (table, label) {
        var style = table.getAttribute("style") || "";
        __docs4208Check(table.getAttribute("data-docs-tbl-fit") === "fixed" &&
          table.classList.contains("docs-tbl-fit-fixed"), label + ": fixed policy marked");
        __docs4208Check(/width\s*:\s*300px/.test(style) && /table-layout\s*:\s*fixed/.test(style),
          label + ": fixed policy sets 300px fixed layout");
        __docs4208Check(/margin-left\s*:\s*20px/.test(style) && /background/.test(style),
          label + ": fixed policy keeps unrelated table style");
      },
    },
    {
      name: "autofitDistribute",
      select: qtyCell,
      run: function (NS) { return NS.ops.autofit("distribute"); },
      focus: [1, 1],
      structure: __docs4208CheckStrict,
      verify: function (table, label) {
        var style = table.getAttribute("style") || "";
        __docs4208Check(table.getAttribute("data-docs-tbl-fit") === "distribute" &&
          table.classList.contains("docs-tbl-fit-distribute"), label + ": distribute policy marked");
        __docs4208Check(/table-layout\s*:\s*fixed/.test(style), label + ": distribute uses fixed layout");
        __docs4208Check((table.querySelector("#col-a").getAttribute("style") || "").indexOf("50%") >= 0 &&
          (table.querySelector("#col-b").getAttribute("style") || "").indexOf("50%") >= 0,
          label + ": distribute equalizes outer columns");
        __docs4208Check((table.querySelector(".inner-col").getAttribute("style") || "").indexOf("33%") >= 0,
          label + ": distribute leaves nested colgroup alone");
        __docs4208Check(/margin-left\s*:\s*20px/.test(style) && /background/.test(style),
          label + ": distribute keeps unrelated table style");
      },
    },
    {
      name: "insertRow",
      select: qtyCell,
      run: function (NS) { return NS.ops.insertRow("below"); },
      focus: [2, 1],
      structure: __docs4208CheckStrict,
      verify: function (table, label) {
        __docs4208Check(table.querySelector("#group-a").rows.length === 2 &&
          table.querySelector("#group-b").rows.length === 1,
          label + ": inserted row stays inside current tbody");
      },
    },
    {
      name: "deleteRow",
      select: function (table) { return [__docs4208CellOf(table, "row-b", 1)]; },
      run: function (NS) { return NS.ops.deleteRow(); },
      structure: __docs4208CheckDeletedRow,
      verify: function (table, label) {
        __docs4208Check(table.querySelector("#group-a").rows.length === 1 &&
          table.querySelector("#group-b").rows.length === 0,
          label + ": deleted row removed from its tbody only");
      },
    },
    {
      name: "insertCol",
      select: qtyCell,
      run: function (NS) { return NS.ops.insertCol("right"); },
      focus: [1, 2],
      structure: __docs4208CheckStrict,
      verify: function (table, label) {
        __docs4208Check(table.querySelector("#row-a").cells.length === 3 &&
          table.querySelector("#row-b").cells.length === 3 &&
          table.querySelector("#row-foot").cells.length === 3,
          label + ": inserted column adds cells to every row");
      },
    },
    {
      name: "deleteCol",
      select: qtyCell,
      run: function (NS) { return NS.ops.deleteCol(); },
      focus: [1, 0],
      structure: __docs4208CheckStrict,
      verify: function (table, label) {
        __docs4208Check(table.querySelector("#row-a").cells.length === 1 &&
          table.querySelector("#row-b").cells.length === 1 &&
          table.querySelector("#row-foot").cells.length === 1,
          label + ": deleted column removes cells from every row");
      },
    },
    {
      name: "merge",
      select: function (table) {
        return [__docs4208CellOf(table, "row-a", 0), __docs4208CellOf(table, "row-a", 1)];
      },
      run: function (NS) { return NS.ops.merge(); },
      focus: [1, 0],
      structure: __docs4208CheckStrict,
      verify: function (table, label) {
        var row = table.querySelector("#row-a");
        __docs4208Check(row.cells.length === 1 && row.cells[0].getAttribute("colspan") === "2",
          label + ": merge sets colspan on one cell");
        __docs4208Check(!!table.querySelector("tbody#group-b #row-b"), label + ": merge leaves other tbody untouched");
      },
    },
    {
      name: "split",
      html: MERGED_TABLE,
      select: function (table) { return [__docs4208CellOf(table, "m-row", 0)]; },
      run: function (NS) { return NS.ops.split(); },
      focus: [1, 0],
      structure: __docs4208CheckMerged,
      verify: function (table, label) {
        var row = table.querySelector("#m-row");
        __docs4208Check(row.cells.length === 2 && row.cells[0].getAttribute("colspan") === null &&
          row.cells[1].getAttribute("colspan") === null, label + ": split restores two cells");
        __docs4208Check(!!table.querySelector("span.rich"), label + ": split keeps rich content");
      },
    },
    {
      name: "toggleHeader",
      select: qtyCell,
      run: function (NS) { return NS.ops.toggleHeader(); },
      focus: [0, 1],
      structure: __docs4208CheckToggledHeader,
      verify: function (table, label) {
        __docs4208Check(table.querySelectorAll("thead").length === 0, label + ": header row removed");
        __docs4208Check(table.querySelector("#group-a").rows.length === 2,
          label + ": former header row joins first tbody");
      },
    },
    {
      name: "sortNumeric",
      html: SORT_NUMERIC_TABLE,
      select: function (table) { return [table.querySelectorAll("tbody tr")[0].cells[1]]; },
      run: function (NS) { return NS.ops.sort(false, { type: "numeric", scope: "table" }); },
      structure: __docs4208CheckSort,
      verify: function (table, label) {
        __docs4208Check(__docs4208AttrOrder(table, "tbody tr", "data-name") === "One,Two,Ten",
          label + ": numeric sort orders 1,2,10");
        __docs4208Check(table.querySelectorAll("tbody span.rich").length === 3 &&
          !!table.querySelector("tbody td[data-formula='1']"),
          label + ": sort moves complete rich records with attributes");
      },
    },
    {
      name: "sortDate",
      html: SORT_DATE_TABLE,
      select: function (table) { return [table.querySelectorAll("tbody tr")[0].cells[1]]; },
      run: function (NS) { return NS.ops.sort(false, { type: "date" }); },
      structure: __docs4208CheckSort,
      verify: function (table, label) {
        __docs4208Check(__docs4208AttrOrder(table, "tbody tr", "data-date") === "2023-01-15,2024-02-10,2024-12-01",
          label + ": date sort orders chronologically");
      },
    },
    {
      name: "sortText",
      html: SORT_TEXT_TABLE,
      select: function (table) { return [table.querySelectorAll("tbody tr")[0].cells[0]]; },
      run: function (NS) { return NS.ops.sort(false, { type: "text", locale: "en" }); },
      structure: __docs4208CheckSort,
      verify: function (table, label) {
        __docs4208Check(__docs4208AttrOrder(table, "tbody tr", "data-text") === "Apple,banana,cherry",
          label + ": locale-aware text sort orders case-insensitively");
      },
    },
    {
      name: "sortGroupScope",
      html: SCOPED_SORT_TABLE,
      select: function (table) { return [table.querySelector("#scope-a tr").cells[1]]; },
      run: function (NS) { return NS.ops.sort(false, { type: "numeric", scope: "group" }); },
      structure: __docs4208CheckSort,
      verify: function (table, label) {
        __docs4208Check(__docs4208CellTextOrder(table, "#scope-a tr", 1) === "1,3",
          label + ": group scope sorts first tbody independently");
        __docs4208Check(__docs4208CellTextOrder(table, "#scope-b tr", 1) === "2,4",
          label + ": group scope sorts second tbody independently");
      },
    },
    {
      name: "sortTableScope",
      html: SCOPED_SORT_TABLE,
      select: function (table) { return [table.querySelector("#scope-a tr").cells[1]]; },
      run: function (NS) { return NS.ops.sort(false, { type: "numeric", scope: "table" }); },
      structure: __docs4208CheckSort,
      verify: function (table, label) {
        __docs4208Check(__docs4208CellTextOrder(table, "tbody tr", 1) === "1,2,3,4",
          label + ": table scope sorts complete records across groups");
        __docs4208Check(table.querySelectorAll("#scope-a tr").length === 2 &&
          table.querySelectorAll("#scope-b tr").length === 2,
          label + ": table scope preserves group ids and counts");
      },
    },
    {
      name: "sortRejectSpans",
      html: SPAN_TABLE,
      noop: true,
      select: function (table) { return [table.querySelector("tbody tr").cells[0]]; },
      run: function (NS) { return NS.ops.sort(false, { type: "numeric" }); },
      structure: __docs4208CheckSpan,
      verify: function (table, label) {
        __docs4208Check(__docs4208CellTextOrder(table, "tbody tr", 0) === "Wide,Apple,Pear",
          label + ": rejected span sort leaves row order untouched");
      },
    },
  ];

  cases.forEach(__docs4208RunCase);
  return { passed: __docs4208Passed, failures: __docs4208Failures, cases: cases.length };
};
