#!/usr/bin/env python3
"""Support validator for XLSX-CLOSE-01 preservation fixtures (#4245/#4792)."""

from __future__ import annotations

import hashlib
import io
import json
import posixpath
import zipfile
import xml.etree.ElementTree as ET
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
MANIFEST_PATH = ROOT / "botsampledocs/manifest.json"
MATRIX_PATH = ROOT / "botsampledocs/matrix.json"
RESULT_PATH = ROOT / "botsampledocs/results/2026-12-17.1/XLSX-CLOSE-01.json"
ISSUE_LOG_PATH = ROOT / "botsampledocs/results/2026-12-17.1/issue_4169_log.json"
SOURCE_PATH = ROOT / "botsampledocs/cases/XLSX-CLOSE-01.xlsx"
NO_EDIT_PATH = ROOT / "botsampledocs/cases/controls/XLSX-CLOSE-01.no-edit.xlsx"
EDITED_PATH = ROOT / "botsampledocs/cases/controls/XLSX-CLOSE-01.edited.xlsx"
UNMODIFIED_PATH = ROOT / "botsampledocs/results/2026-12-17.1/unmodified/XLSX-CLOSE-01.xlsx"
EDITED_OUTPUT_PATH = ROOT / "botsampledocs/results/2026-12-17.1/edited/XLSX-CLOSE-01.xlsx"

CASE_ID = "XLSX-CLOSE-01"
SOURCE_SHA = "40e956380fb1208a6d34d54d115482ec4f863df4564850fc960acfdd82c3ab94"
EDITED_SHA = "a2707f06c0c7874118945649484101864f6ad70acd471bc7bcb787a7e0be6e28"
NS = {"m": "http://schemas.openxmlformats.org/spreadsheetml/2006/main"}
CHART_NS = "{http://schemas.openxmlformats.org/drawingml/2006/chart}"
REL_NS = "{http://schemas.openxmlformats.org/package/2006/relationships}Relationship"
REL_TYPE_NS = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"
EXPECTED_EDIT_REPLACEMENTS = {
    "xl/worksheets/sheet1.xml": [
        ('<c r="B7"><v>120</v></c>', '<c r="B7"><v>121</v></c>'),
        (
            '<f t="shared" ref="C7:C10" si="0">ROUND(B7*4,0)</f><v>480</v>',
            '<f t="shared" ref="C7:C10" si="0">ROUND(B7*4,0)</f><v>484</v>',
        ),
    ],
    "xl/worksheets/sheet3.xml": [
        (
            '<c r="B4"><f>Transactions!B7</f><v>120</v></c>',
            '<c r="B4"><f>Transactions!B7</f><v>121</v></c>',
        )
    ],
    "xl/pivotCache/pivotCacheRecords1.xml": [
        (
            '<r><x v="5"/><n v="120"/><n v="480"/><n v="2024"/><x v="0"/></r>',
            '<r><x v="5"/><n v="121"/><n v="484"/><n v="2024"/><x v="0"/></r>',
        )
    ],
    "xl/charts/chart1.xml": [
        (
            '<c:f>Transactions!$B$7:$B$8</c:f><c:numCache><c:formatCode>General</c:formatCode>'
            '<c:ptCount val="2"/><c:pt idx="0"><c:v>120</c:v></c:pt>',
            '<c:f>Transactions!$B$7:$B$8</c:f><c:numCache><c:formatCode>General</c:formatCode>'
            '<c:ptCount val="2"/><c:pt idx="0"><c:v>121</c:v></c:pt>',
        )
    ],
}


def require(condition, message):
    if not condition:
        raise AssertionError(message)


def read_json(path):
    return json.loads(path.read_text(encoding="utf-8"))


def sha256_bytes(data):
    return hashlib.sha256(data).hexdigest()


def zip_parts(data):
    with zipfile.ZipFile(io.BytesIO(data)) as archive:
        infos = archive.infolist()
        parts = {info.filename: archive.read(info.filename) for info in infos}
    return infos, parts


def rewrite_zip(data, mutator):
    infos, parts = zip_parts(data)
    updated = dict(parts)
    mutator(updated)
    buffer = io.BytesIO()
    with zipfile.ZipFile(buffer, "w") as archive:
        for info in infos:
            if info.filename not in updated:
                continue
            clone = zipfile.ZipInfo(info.filename, date_time=info.date_time)
            clone.compress_type = info.compress_type
            clone.external_attr = info.external_attr
            clone.internal_attr = info.internal_attr
            clone.create_system = info.create_system
            archive.writestr(clone, updated[info.filename])
    return buffer.getvalue()


def rels_path(owner):
    if not owner:
        return "_rels/.rels"
    directory, name = posixpath.split(owner)
    return posixpath.join(directory, "_rels", name + ".rels")


def relationship_target(owner, target):
    if target.startswith("/"):
        return target.lstrip("/")
    return posixpath.normpath(posixpath.join(posixpath.dirname(owner), target))


def relationships(parts, owner):
    path = rels_path(owner)
    require(path in parts, f"missing relationships part {path} for {owner or 'package'}")
    root = ET.fromstring(parts[path])
    return [
        {
            "id": element.get("Id"),
            "type": element.get("Type", ""),
            "target": element.get("Target", ""),
            "mode": element.get("TargetMode"),
        }
        for element in root.findall(REL_NS)
    ]


def resolved_targets(parts, owner):
    return {
        rel["id"]: relationship_target(owner, rel["target"])
        for rel in relationships(parts, owner)
    }


def parse_part(parts, name):
    require(name in parts, f"missing package part {name}")
    return ET.fromstring(parts[name])


def cell_signature(cell):
    formula = cell.find("m:f", NS)
    value = cell.find("m:v", NS)
    inline = cell.find("m:is", NS)
    return {
        "type": cell.get("t"),
        "formula": formula.text if formula is not None else None,
        "formula_attrs": dict(formula.attrib) if formula is not None else {},
        "value": value.text if value is not None else None,
        "inline": "".join(inline.itertext()) if inline is not None else None,
    }


def sheet_cells(parts, part):
    root = parse_part(parts, part)
    return {
        cell.get("r"): cell_signature(cell)
        for cell in root.findall(".//m:c", NS)
    }


def validate_package(data, expected_b7="120"):
    infos, parts = zip_parts(data)
    names = [info.filename for info in infos]
    require(len(names) == len(set(names)), "duplicate ZIP entry names")
    require(all(info.compress_type == zipfile.ZIP_STORED for info in infos), "expected stored ZIP entries")
    require(all(info.date_time == (2026, 12, 17, 0, 0, 0) for info in infos), "expected fixed ZIP timestamps")
    manifest = read_json(MANIFEST_PATH)
    case = next(item for item in manifest["cases"] if item["id"] == CASE_ID)
    expected = case["expected_structure"]
    for part in expected["required_parts"]:
        require(part in parts, f"missing required part {part}")
    for requirement in expected["required_relationships"]:
        owner = requirement["owner"]
        matches = [
            rel for rel in relationships(parts, owner)
            if rel["type"].endswith(requirement["type_suffix"])
            and relationship_target(owner, rel["target"]) == requirement["target"]
        ]
        require(matches, f"missing relationship {owner} -> {requirement['target']}")

    for name in names:
        if not name.endswith(".rels"):
            continue
        root = ET.fromstring(parts[name])
        for rel in root.findall(REL_NS):
            target = rel.get("Target", "")
            require(rel.get("TargetMode") != "External", f"external relationship in {name}")
            require("://" not in target and not target.startswith("/"), f"unsafe relationship target {target} in {name}")
    lowered = [name.lower() for name in names]
    require(not any("vbaproject" in name or "macrosheet" in name or "activex" in name for name in lowered), "macro/active content part present")
    require("docProps/core.xml" not in parts, "personal docProps/core metadata present")
    require("xl/embeddings/Microsoft_Excel_Worksheet1.xlsx" in parts, "embedded chart workbook part missing")
    content_types = parts["[Content_Types].xml"].decode("utf-8")
    require("macroEnabled" not in content_types and "vbaProject" not in content_types, "macro content type present")
    with zipfile.ZipFile(io.BytesIO(parts["xl/embeddings/Microsoft_Excel_Worksheet1.xlsx"])) as embedded:
        require("xl/workbook.xml" in embedded.namelist(), "embedded workbook is not a valid XLSX package")

    workbook = parse_part(parts, "xl/workbook.xml")
    sheets = workbook.findall("m:sheets/m:sheet", NS)
    worksheet_names = [name for name in names if name.startswith("xl/worksheets/") and name.endswith(".xml")]
    counts = {
        "sheets": len(sheets),
        "cells": sum(len(parse_part(parts, name).findall(".//m:c", NS)) for name in worksheet_names),
        "formulas": sum(len(parse_part(parts, name).findall(".//m:f", NS)) for name in worksheet_names),
        "merges": sum(len(parse_part(parts, name).findall(".//m:mergeCell", NS)) for name in worksheet_names),
        "charts": sum(1 for name in names if name.startswith("xl/charts/") and name.endswith(".xml")),
    }
    require(counts == expected["counts"], f"structure counts drifted: {counts} != {expected['counts']}")

    sheet_names = [sheet.get("name") for sheet in sheets]
    require(sheet_names == ["Transactions", "Lookup", "Summary", "PivotA", "PivotB", "Chart"], f"sheet names drifted: {sheet_names}")
    require(sheets[1].get("state") == "hidden", "Lookup sheet must remain hidden")
    workbook_targets = resolved_targets(parts, "xl/workbook.xml")
    require(workbook_targets[sheets[0].get("{" + REL_TYPE_NS + "}id")] == "xl/worksheets/sheet1.xml", "Transactions part binding drifted")
    require(workbook_targets[sheets[5].get("{" + REL_TYPE_NS + "}id")] == "xl/chartsheets/sheet1.xml", "chart sheet binding drifted")
    defined = {
        node.get("name"): (node.get("localSheetId"), node.text)
        for node in workbook.findall("m:definedNames/m:definedName", NS)
    }
    for name, expected_value in {
        "TaxRate": ("0", "Lookup!$B$2"),
        "NamedList": ("0", "Lookup!$A$2:$A$5"),
        "SummaryTotal": ("2", "Summary!$B$2"),
        "_xlnm.Print_Titles": ("0", "Transactions!$1:$1"),
        "_xlnm.Print_Area": ("0", "Transactions!$A$1:$E$14"),
    }.items():
        require(defined.get(name) == expected_value, f"defined name {name} drifted: {defined.get(name)}")
    require(workbook.find("m:calcPr", NS).get("fullCalcOnLoad") == "1", "fullCalcOnLoad must stay set")
    require(len(workbook.findall("m:pivotCaches/m:pivotCache", NS)) == 1, "expected one shared pivot cache")

    sheet1 = parse_part(parts, "xl/worksheets/sheet1.xml")
    pane = sheet1.find("m:sheetViews/m:sheetView/m:pane", NS)
    require(pane is not None and pane.get("state") == "frozen", "frozen pane missing")
    require((pane.get("xSplit"), pane.get("ySplit"), pane.get("topLeftCell")) == ("1", "1", "B2"), "pane geometry drifted")
    require(sheet1.find("m:mergeCells/m:mergeCell", NS).get("ref") == "A2:E2", "merge cell drifted")
    validation = sheet1.find("m:dataValidations/m:dataValidation", NS)
    require(validation is not None and validation.get("type") == "list", "list validation missing")
    require(validation.get("sqref") == "E7:E14" and validation.findtext("m:formula1", namespaces=NS) == "NamedList", "validation binding drifted")
    rule = sheet1.find("m:conditionalFormatting/m:cfRule", NS)
    require(rule is not None and rule.get("type") == "cellIs" and rule.get("operator") == "greaterThan", "conditional format drifted")
    require(sheet1.find("m:conditionalFormatting", NS).get("sqref") == "B7:B14", "conditional format range drifted")
    cells1 = sheet_cells(parts, "xl/worksheets/sheet1.xml")
    require(len(cells1) == 70, f"Transactions cells drifted: {len(cells1)}")
    require(cells1["A2"]["inline"] == "2023-12-01" and cells1["A14"]["inline"] == "2025-12-20", "transaction dates drifted")
    require(cells1["A7"]["inline"] == "2024-01-02", "first January posting drifted")
    require(cells1["B7"]["value"] == expected_b7, f"B7 must be {expected_b7}")
    shared = {ref: cells1[ref] for ref in ("C7", "C8", "C9", "C10")}
    require(shared["C7"]["formula"] == "ROUND(B7*4,0)", "shared formula root drifted")
    require(shared["C7"]["formula_attrs"] == {"t": "shared", "ref": "C7:C10", "si": "0"}, "shared formula range drifted")
    for ref in ("C8", "C9", "C10"):
        require(shared[ref]["formula_attrs"] == {"t": "shared", "si": "0"}, f"{ref} shared formula link drifted")
        require(not (shared[ref]["formula"] or ""), f"{ref} must reference shared formula group")
    require(cells1["C2"]["formula"] == "ROUND(B2*4,0)" and cells1["C2"]["value"] == "360", "C2 formula/cache drifted")
    require(sum(1 for row in sheet1.findall("m:sheetData/m:row", NS)) == 14, "transaction row count drifted")
    sheet1_targets = resolved_targets(parts, "xl/worksheets/sheet1.xml")
    table_part = sheet1.find("m:tableParts/m:tablePart", NS).get("{" + REL_TYPE_NS + "}id")
    require(sheet1_targets[table_part] == "xl/tables/table1.xml", "table relationship drifted")
    table = parse_part(parts, "xl/tables/table1.xml")
    require(table.get("name") == "TransactionsTable" and table.get("ref") == "A1:E14", "structured table drifted")

    pivot_parts = ["xl/pivotTables/pivotTable1.xml", "xl/pivotTables/pivotTable2.xml"]
    pivot_names = [parse_part(parts, part).get("name") for part in pivot_parts]
    require(pivot_names == ["PivotA", "PivotB"], f"pivot table names drifted: {pivot_names}")
    pivot_cache_targets = []
    for part in pivot_parts:
        cache_rels = [rel for rel in relationships(parts, part) if rel["type"].endswith("/pivotCacheDefinition")]
        require(len(cache_rels) == 1, f"{part} must bind one pivot cache")
        pivot_cache_targets.append(relationship_target(part, cache_rels[0]["target"]))
        require(parse_part(parts, part).get("cacheId") == "1", f"{part} cacheId drifted")
    require(pivot_cache_targets == ["xl/pivotCache/pivotCacheDefinition1.xml"] * 2, "pivot tables must share one cache")
    cache_def = parse_part(parts, "xl/pivotCache/pivotCacheDefinition1.xml")
    require(cache_def.get("recordCount") == "13", "pivot cache record count drifted")
    source_ref = cache_def.find("m:cacheSource/m:worksheetSource", NS)
    require(source_ref.get("ref") == "A1:E14" and source_ref.get("sheet") == "Transactions", "pivot cache source drifted")
    require(len(parse_part(parts, "xl/pivotCache/pivotCacheRecords1.xml").findall("m:r", NS)) == 13, "pivot cache records drifted")

    chart_targets = resolved_targets(parts, "xl/chartsheets/sheet1.xml")
    drawing = parse_part(parts, "xl/chartsheets/sheet1.xml").find("m:drawing", NS)
    require(chart_targets[drawing.get("{" + REL_TYPE_NS + "}id")] == "xl/drawings/drawing1.xml", "chartsheet drawing drifted")
    drawing_targets = resolved_targets(parts, "xl/drawings/drawing1.xml")
    require("xl/charts/chart1.xml" in drawing_targets.values(), "chart relationship drifted")
    chart = parse_part(parts, "xl/charts/chart1.xml")
    require(len(chart.findall(f".//{CHART_NS}barChart")) == 1 and len(chart.findall(f".//{CHART_NS}lineChart")) == 1, "combo chart drifted")
    series_formulas = [node.text for node in chart.findall(f".//{CHART_NS}f")]
    require(series_formulas == ["Transactions!$A$2:$A$3", "Transactions!$B$7:$B$8", "Transactions!$C$1", "Transactions!$C$2:$C$3"], f"chart refs drifted: {series_formulas}")
    chart_rel = [rel for rel in relationships(parts, "xl/charts/chart1.xml") if rel["type"].endswith("/package")]
    require(chart_rel and relationship_target("xl/charts/chart1.xml", chart_rel[0]["target"]) == "xl/embeddings/Microsoft_Excel_Worksheet1.xlsx", "embedded workbook relationship drifted")
    return parts


def num_cache_values(root, index):
    series = root.findall(f".//{CHART_NS}ser")[index]
    return [node.text for node in series.findall(f".//{CHART_NS}numCache/{CHART_NS}pt/{CHART_NS}v")]


def validate_edited_control(source_parts, edited_parts):
    require(list(source_parts) == list(edited_parts), "edited control package part list/order drifted")
    changed = sorted(name for name in source_parts if source_parts[name] != edited_parts[name])
    require(changed == sorted(EXPECTED_EDIT_REPLACEMENTS), f"unexpected edited parts: {changed}")
    for name, replacements in EXPECTED_EDIT_REPLACEMENTS.items():
        expected_text = source_parts[name].decode("utf-8")
        for old, new in replacements:
            require(old in expected_text, f"expected source fragment missing in {name}")
            expected_text = expected_text.replace(old, new, 1)
        require(edited_parts[name] == expected_text.encode("utf-8"), f"{name} changed outside declared delta")

    before1 = sheet_cells(source_parts, "xl/worksheets/sheet1.xml")
    after1 = sheet_cells(edited_parts, "xl/worksheets/sheet1.xml")
    require(before1["B7"]["value"] == "120" and after1["B7"]["value"] == "121", "Transactions!B7 delta must be +1")
    require(before1["C7"]["formula"] == after1["C7"]["formula"] == "ROUND(B7*4,0)", "shared formula root must stay live")
    require(before1["C7"]["value"] == "480" and after1["C7"]["value"] == "484", "C7 cached result must reconcile")
    require(before1["C7"]["formula_attrs"] == after1["C7"]["formula_attrs"], "shared formula metadata must be preserved")
    require(set(before1) == set(after1), "cell set changed")
    for ref in before1:
        if ref in ("B7", "C7"):
            continue
        require(before1[ref] == after1[ref], f"unexpected cell change at Transactions!{ref}")
    root_before = parse_part(source_parts, "xl/worksheets/sheet1.xml")
    root_after = parse_part(edited_parts, "xl/worksheets/sheet1.xml")
    for root in (root_before, root_after):
        sheet_data = root.find("m:sheetData", NS)
        root.remove(sheet_data)
    require(ET.tostring(root_before) == ET.tostring(root_after), "nonsheet Transactions structure changed")

    before3 = sheet_cells(source_parts, "xl/worksheets/sheet3.xml")
    after3 = sheet_cells(edited_parts, "xl/worksheets/sheet3.xml")
    require(before3["B4"]["formula"] == after3["B4"]["formula"] == "Transactions!B7", "Summary!B4 formula changed")
    require(before3["B4"]["value"] == "120" and after3["B4"]["value"] == "121", "Summary!B4 cached value did not reconcile")
    for ref in before3:
        if ref != "B4":
            require(before3[ref] == after3[ref], f"unexpected cell change at Summary!{ref}")

    records_before = parse_part(source_parts, "xl/pivotCache/pivotCacheRecords1.xml").findall("m:r", NS)
    records_after = parse_part(edited_parts, "xl/pivotCache/pivotCacheRecords1.xml").findall("m:r", NS)
    require(len(records_before) == len(records_after) == 13, "pivot cache record count changed")
    changed_rows = [i for i, (a, b) in enumerate(zip(records_before, records_after)) if ET.tostring(a) != ET.tostring(b)]
    require(changed_rows == [5], f"unexpected pivot cache rows changed: {changed_rows}")
    after_values = [node.get("v") for node in records_after[5]]
    require(after_values == ["5", "121", "484", "2024", "0"], f"pivot cache row drifted: {after_values}")

    chart_before = parse_part(source_parts, "xl/charts/chart1.xml")
    chart_after = parse_part(edited_parts, "xl/charts/chart1.xml")
    require(num_cache_values(chart_before, 0) == ["120", "140"] and num_cache_values(chart_after, 0) == ["121", "140"], "bar chart cache did not reconcile")
    require(num_cache_values(chart_before, 1) == num_cache_values(chart_after, 1) == ["360", "380"], "unchanged line chart series drifted")
    require(len(chart_before.findall(f".//{CHART_NS}barChart")) == 1 and len(chart_after.findall(f".//{CHART_NS}barChart")) == 1, "bar chart lost")
    require(len(chart_before.findall(f".//{CHART_NS}lineChart")) == 1 and len(chart_after.findall(f".//{CHART_NS}lineChart")) == 1, "line chart lost")

    for part in ("xl/worksheets/sheet4.xml", "xl/worksheets/sheet5.xml"):
        cells = sheet_cells(source_parts, part)
        require(cells["B2"]["value"] == "480" and cells["B4"]["value"] == "1380", f"pivot display cells drifted in {part}")


def validate_report_honesty(report, manifest, matrix, issue_log, case, matrix_case):
    require(report["schema_version"] == 1 and report["tool"] == "office-fidelity-corpus-results", "result report schema drifted")
    require((report["corpus"], report["revision"], report["issue"], report["case_id"], report["format"], report["role"]) == ("botsampledocs", "2026-12-17.1", 4245, CASE_ID, "xlsx", "combined-complex-case"), "result report identity drifted")
    require(report["required_checks"] == case["required_checks"], "result report required_checks drifted from manifest")
    require(len(report["required_checks"]) == 9 and 4245 in report["issues"], "required issue coverage drifted")
    require(report["source"]["path"] == "botsampledocs/cases/XLSX-CLOSE-01.xlsx" and report["source"]["sha256"] == SOURCE_SHA and report["source"]["bytes"] == 36199, "report source pin drifted")
    require(report["edit"]["applied"] is True, "edit must be declared applied")
    allowed = [{"kind": "xlsx_value_change", "sheet": "Transactions", "cell": "B7", "delta": 1}]
    require(report["edit"]["allowed_deltas"] == allowed == case["edit"]["allowed_deltas"], "allowed delta drifted")

    for section, output_path, output_sha, expected_count in (
        ("unmodified", "botsampledocs/results/2026-12-17.1/unmodified/XLSX-CLOSE-01.xlsx", SOURCE_SHA, 0),
        ("edited", "botsampledocs/results/2026-12-17.1/edited/XLSX-CLOSE-01.xlsx", EDITED_SHA, 1),
    ):
        entry = report[section]
        require(entry["input_path"] == "botsampledocs/cases/XLSX-CLOSE-01.xlsx" and entry["input_sha256"] == SOURCE_SHA, f"{section} input pin drifted")
        require(entry["output_path"] == output_path and entry["output_sha256"] == output_sha, f"{section} output pin drifted")
        require(entry["output_bytes"] == 36199, f"{section} output byte count drifted")
        compare = entry["semantic_compare"]
        require(compare["status"] == "pass" and compare["expected_delta_count"] == expected_count, f"{section} semantic compare status drifted")
        require(compare["deltas"] == [] and compare["deltas_count"] == 0 and compare.get("result_deltas_count", 0) == 0, f"{section} fabricated semantic deltas")
        if section == "unmodified":
            require(compare["minimal_diff"]["observed"] == [], "unmodified minimal diff must stay empty")
        else:
            require(compare["minimal_diff"]["observed_unexpected_deltas"] == [], "edited unexpected deltas must stay empty")
        render = entry["render_evidence"]
        require(render["status"] == "pass" and "not Microsoft Office" in render["limitations"] and "not a reviewed pixel baseline" in render["limitations"], f"{section} render evidence overclaims")
        require(render["checks"]["pdf_export_succeeded"] is True and render["checks"]["page_count_positive_and_stable"] is True, f"{section} render checks drifted")
        require(render["unmodified"]["pdf_pages"] == 5 and render["edited"]["pdf_pages"] == 5, f"{section} render page count drifted")
        require(entry["native_reopen"]["status"] == "not run", f"{section} must not claim native reopen")
        require(entry["product_path"]["status"] == "not run", f"{section} must not claim product path")
        require(entry["stage_status"] == {"open_verified": "not run", "round_trip_verified": "not run", "protected_read_only": "not run", "failed": False}, f"{section} lifecycle stage claims drifted")

    require(report["offline_checks"] == {
        "structure_verification": "pass",
        "unmodified_semantic_compare": "pass",
        "edited_semantic_compare": "pass",
        "libreoffice_render": "pass",
        "native_desktop_reopen": "not run",
        "product_open_edit_save": "not run",
    }, "result report offline_checks overclaim")
    require(report["known_failures"] == [], "XLSX-CLOSE-01 report known_failures must stay visible/empty as recorded")

    require(case["status"] == "pinned-combined-offline-verified-native-pending", "manifest case status overclaims")
    for key in ("open_verified", "round_trip_verified", "protected_read_only", "native_reopen", "product_open_edit_save"):
        require(case["results"][key] == "not run", f"manifest results.{key} must stay not run")
    require(case["results"]["failed"] is False, "manifest failed flag drifted")
    for key in ("offline_structure_verified", "offline_unmodified_semantic", "offline_edited_semantic", "offline_render_evidence"):
        require(case["results"][key] == "pass", f"manifest offline result {key} drifted")
    require(case["source"]["sha256"] == SOURCE_SHA and case["source"]["bytes"] == 36199, "manifest source pin drifted")
    require(case["controls"]["no_edit"]["sha256"] == SOURCE_SHA and case["controls"]["edited"]["sha256"] == EDITED_SHA, "manifest control pins drifted")
    require(case["native_expected"]["no_edit_save_sha256"] == SOURCE_SHA and case["native_expected"]["edited_save_sha256"] == EDITED_SHA, "native_expected hashes drifted")

    require(matrix_case["input_sha256"] == SOURCE_SHA and matrix_case["unmodified_output_sha256"] == SOURCE_SHA and matrix_case["edited_output_sha256"] == EDITED_SHA, "matrix case hashes drifted")
    stages = matrix_case["stages"]
    require(stages["structure_verification"]["status"] == "PASS" and stages["unmodified_offline_semantic"]["status"] == "PASS", "matrix offline structure/semantic drifted")
    require(stages["edited_offline_semantic"]["status"] == "PASS" and stages["edited_offline_semantic"]["allowed_deltas"] == allowed, "matrix edited delta drifted")
    require(stages["libreoffice_render"]["status"] == "PASS" and stages["libreoffice_render"]["unmodified_pages"] == 5 and stages["libreoffice_render"]["edited_pages"] == 5, "matrix render stage drifted")
    for key in ("open_verified", "round_trip_verified", "protected_read_only", "native_desktop_reopen", "product_open_edit_save"):
        require(stages[key] == "not run", f"matrix stage {key} must stay not run")
    require(stages["failed"] is False, "matrix failed flag drifted")
    require(matrix_case["known_failures"] == [], "matrix case known_failures drifted")
    require(matrix["summary"]["native_desktop_verified"] == 0 and matrix["summary"]["product_route_verified"] == 0, "matrix summary claims native/product verification")
    require(matrix["summary"]["blanket_percentage_override"] is False, "matrix blanket override must stay false")
    unverified = set()
    for entry in matrix["unverified_stages"]:
        if CASE_ID in entry["cases"]:
            unverified.update(entry["stages"])
    for stage in ("open_verified", "round_trip_verified", "protected_read_only", "native_desktop_reopen", "product_open_edit_save"):
        require(stage in unverified, f"XLSX-CLOSE-01 missing unverified stage declaration {stage}")

    failure = next((item for item in matrix["known_failures"] if item["id"] == "LIFECYCLE-XLSX-OPEN-REFUSED-NESTED-ARCHIVE"), None)
    require(failure is not None and failure["case"] == CASE_ID, "XLSX nested-archive known failure missing")
    require(failure["status"] == "fixed-offline-pending-product-reverify" and failure["blocks_certification"] is True, "XLSX known failure status drifted")
    reconciliation = failure["reconciliation"]
    require(reconciliation["product_reverified"] is False and reconciliation["native_reverified"] is False, "XLSX reconciliation overclaims product/native reverify")
    require(reconciliation["offline_fixes"] == ["OFFLINE-XLSX-EMBEDDED-WORKBOOK-IMPORT", "OFFLINE-XLSX-T-STR-CELL-MATCH"], "XLSX offline fixes drifted")
    fixes = {item["id"]: item for item in matrix["offline_fixes"]}
    for fix_id in reconciliation["offline_fixes"]:
        require(fix_id in fixes, f"missing offline fix {fix_id}")
    require(failure["detail"] and failure["evidence"] and reconciliation["note"], "XLSX known failure evidence incomplete")

    log_case = next((item for item in issue_log["cases"] if item["case_id"] == CASE_ID), None)
    require(log_case is not None and log_case["status"] == "pass", "#4169 XLSX log missing")
    require("native Microsoft Office desktop evidence remains pending" in issue_log["note"], "#4169 log must keep native pending note")
    require(log_case["green_control"]["no_edit_control"]["sha256"] == SOURCE_SHA and log_case["green_control"]["no_edit_control"]["expected_deltas"] == 0, "#4169 no-edit control drifted")
    require(log_case["green_control"]["edited_control"]["sha256"] == EDITED_SHA and log_case["green_control"]["edited_control"]["allowed_deltas"] == allowed, "#4169 edited control drifted")
    mutation = log_case["failing_mutation"]
    require(mutation["rejected"] is True and mutation["status"] == "pass" and mutation["expected_category"] == "formula", "#4169 failing mutation must stay rejected")
    require(log_case["renders"] == case["controls"]["renders"], "#4169 render pins drifted from manifest")
