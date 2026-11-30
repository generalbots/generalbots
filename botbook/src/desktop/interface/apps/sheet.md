# Sheets — Spreadsheets

<img src="../../../assets/suite/sheet-screen.svg" alt="Sheets spreadsheet screen">

<img src="../../../assets/guides/desktop-map.svg" alt="Where Sheets appears in the General Bots desktop">

## What it is

Sheets is a spreadsheet app with formulas, charts, filtering, sorting, merge, freeze panes, validation and CSV/XLSX import/export (registry description for `sheet`).

## Open it

The registry lists `sheet` as always visible. Click **Start**, type **Sheets** and select its tile; see [Find an app](../../find-an-app.md).

## Do this

| Task | Label you will see |
|---|---|
| Save and undo | **Save**, **Undo**, **Redo** |
| Enter data | **Name box, enter a cell reference**, **Enter value or formula**, **Formula bar** |
| Format cells | **Bold**, **Italic**, **Custom Number Format**, **Merge Cells**, **Conditional Formatting** |
| Find and check | **Find & Replace**, **Check accessibility**, **Open formula auditing** |
| Add a chart | **Insert Chart**, **Advanced charts**, **Pivot Table**, **Sparklines**, **Slicer** |
| Work with data | **Import**, **Function wizard**, **Data connectivity and refresh**, **Goal Seek**, **Scenarios** |
| Panels and export | **Files**, **Panels**, **Named Ranges**, **Charts**, **Print**, **Share** |

1. Open **Sheets** and choose **Import** for a CSV or XLSX file, or type into the **Formula bar**.
2. Format with **Merge Cells** and **Conditional Formatting**; use **Insert Chart** or **Advanced charts** for a chart.
3. Choose **Save**. Use **Check accessibility** and **Open formula auditing** before sharing.

## Collaboration

- **Share** records the recipient's email with one permission: **View**, **Comment** or **Edit**.
- A **View** or **Comment** grant is read-only on the server: a save or a live cell edit from that recipient is refused with `sheet_acl_denied` / `insufficient-role`.
- An **Edit** grant can save and type into cells; the owner always can. Workbooks with no grants stay editable by their owner, as before sharing.

## Limits

- **Save or open a sheet before exporting** and **Save or open a sheet before merging cells** are the app's own guards; nothing is written when no sheet is open (**Nothing was opened and nothing can be saved. The Drive file is unchanged.**).
- The gap list and its order live in [Sheet Parity Plan](./sheet-parity-plan.md); do not assume every desktop feature is present.
- **Service unavailable** is the app's message when the backing service cannot be reached.

## Related

- [Mail](./mail.md)
- [Sheet Parity Plan](./sheet-parity-plan.md)
- [AI Sheet Cache](../../../dev/knowledge-ai/ai-sheet-cache.md)
- [Office fidelity contract](./office-fidelity.md)
- [Sheets API](../../../dev/api/sheets-api.md)
- [Suite manual](../suite-manual.md)
- [Drive](./drive.md)
- [Chat](./chat.md)
