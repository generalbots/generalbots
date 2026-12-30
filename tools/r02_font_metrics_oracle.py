#!/usr/bin/env python3
"""R02 (#4710) pinned font metrics oracle generator/checker.

Pure standard-library TrueType/OpenType reader (no fontTools, no new Rust or
Python dependencies). It reads only the repository's existing redistributable
Liberation Sans fonts under botui/ui/suite/vendor/pdfjs/standard_fonts/ and
writes a deterministic metrics reference JSON under
botserver/crates/botooxml/tests/fixtures/4710/.

botooxml itself never loads or parses these fonts: this JSON is an offline
oracle for fixture tests and future native shaping work.

Usage:
  python3 tools/r02_font_metrics_oracle.py --write
  python3 tools/r02_font_metrics_oracle.py --check
  python3 tools/r02_font_metrics_oracle.py --selftest
"""

from __future__ import annotations

import argparse
import hashlib
import json
import struct
import sys
from pathlib import Path

FONT_DIR = Path("botui/ui/suite/vendor/pdfjs/standard_fonts")
FIXTURE_DIR = Path("botserver/crates/botooxml/tests/fixtures/4710")
REFERENCE_NAME = "metrics_reference.json"
MANIFEST_NAME = "pinned_fonts.txt"
LICENSE_NAME = "LICENSE_LIBERATION"

FONTS = [
    ("regular", "LiberationSans-Regular.ttf"),
    ("bold", "LiberationSans-Bold.ttf"),
    ("italic", "LiberationSans-Italic.ttf"),
    ("bold-italic", "LiberationSans-BoldItalic.ttf"),
]

# Representative strings covering Latin upper/lower, digits, punctuation,
# spaces, ligature candidates and mixed office text.
STRINGS = [
    "General Bots",
    "The quick brown fox jumps over the lazy dog.",
    "ABCDEFGHIJKLMNOPQRSTUVWXYZ",
    "abcdefghijklmnopqrstuvwxyz",
    "0123456789",
    " !\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~",
    "office efficient workflow",
    "R02 #4710 pinned metrics",
]

# Single-character oracle samples for representative groups.
CHAR_GROUPS = {
    "latin_upper": "ABCDEFGHIJKLMNOPQRSTUVWXYZ",
    "latin_lower": "abcdefghijklmnopqrstuvwxyz",
    "digits": "0123456789",
    "punctuation": " !\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~",
}

# Mirrors FontFace::pinned / FontFace::advance_em in
# botserver/crates/botooxml/src/text.rs (gb-pinned-metrics-1). Kept here only
# to quantify the approximation delta against the real font oracle.
APPROX_ASCENT_EM = 0.905
APPROX_DESCENT_EM = 0.212
APPROX_LINE_GAP_EM = 0.083


def approx_advance_em(ch: str, bold: bool, italic: bool) -> float:
    if ch == " ":
        width = 0.278
    elif ch in "ilI1!|.,:;'":
        width = 0.278
    elif ch in "mwMW":
        width = 0.833
    elif ch in "ftrj":
        width = 0.333
    elif "0" <= ch <= "9":
        width = 0.556
    elif "A" <= ch <= "Z":
        width = 0.667
    elif "a" <= ch <= "z":
        width = 0.5
    elif ch.isascii():
        width = 0.389
    elif ord(ch) >= 0x4E00:
        width = 1.0
    elif ord(ch) in range(0x1F300, 0x1FAFF) or ord(ch) in range(0x1F1E6, 0x1F200):
        width = 1.0
    elif 0x0600 <= ord(ch) <= 0x06FF or 0x0590 <= ord(ch) <= 0x05FF:
        width = 0.55
    elif 0x00C0 <= ord(ch) <= 0x024F:
        width = 0.52
    else:
        width = 0.5
    if bold:
        width += 0.03
    if italic and not ch.isspace():
        width *= 1.01
    return round(width, 6)


class TrueType:
    """Minimal big-endian sfnt reader for head/hhea/hmtx/cmap/name/OS2."""

    def __init__(self, data: bytes):
        self.data = data
        if len(data) < 12:
            raise ValueError("font too small")
        scaler, num_tables = struct.unpack_from(">IH", data, 0)
        if scaler not in (0x00010000, 0x74727565):  # 1.0 or 'true'
            raise ValueError(f"unsupported sfnt scaler 0x{scaler:08x}")
        self.tables: dict[str, tuple[int, int]] = {}
        for index in range(num_tables):
            offset = 12 + index * 16
            tag, _checksum, table_offset, length = struct.unpack_from(">4sIII", data, offset)
            self.tables[tag.decode("ascii")] = (table_offset, length)

    def table(self, tag: str) -> bytes:
        if tag not in self.tables:
            raise ValueError(f"missing table {tag}")
        offset, length = self.tables[tag]
        return self.data[offset : offset + length]

    def head(self) -> dict:
        raw = self.table("head")
        magic = struct.unpack_from(">I", raw, 12)[0]
        if magic != 0x5F0F3CF5:
            raise ValueError("bad head magic")
        units_per_em, = struct.unpack_from(">H", raw, 18)
        bbox = struct.unpack_from(">hhhh", raw, 36)
        return {
            "unitsPerEm": units_per_em,
            "bbox": {
                "xMin": bbox[0],
                "yMin": bbox[1],
                "xMax": bbox[2],
                "yMax": bbox[3],
            },
        }

    def hhea(self) -> dict:
        raw = self.table("hhea")
        version, ascender, descender, line_gap, advance_width_max = struct.unpack_from(
            ">IhhhH", raw, 0
        )
        number_of_hmetrics, = struct.unpack_from(">H", raw, 34)
        return {
            "version": f"0x{version:08x}",
            "ascender": ascender,
            "descender": descender,
            "lineGap": line_gap,
            "advanceWidthMax": advance_width_max,
            "numberOfHMetrics": number_of_hmetrics,
        }

    def os2(self) -> dict:
        if "OS/2" not in self.tables:
            return {}
        raw = self.table("OS/2")
        version, = struct.unpack_from(">H", raw, 0)
        avg_char_width, weight, width_class = struct.unpack_from(">hHH", raw, 2)
        fs_selection, = struct.unpack_from(">H", raw, 62)
        result = {
            "version": version,
            "xAvgCharWidth": avg_char_width,
            "usWeightClass": weight,
            "usWidthClass": width_class,
            "fsSelection": f"0x{fs_selection:04x}",
        }
        if version >= 2 and len(raw) >= 96:
            typo_ascender, typo_descender, typo_line_gap = struct.unpack_from(">hhh", raw, 68)
            win_ascent, win_descent = struct.unpack_from(">HH", raw, 74)
            x_height, cap_height = struct.unpack_from(">hh", raw, 86)
            result.update(
                {
                    "sTypoAscender": typo_ascender,
                    "sTypoDescender": typo_descender,
                    "sTypoLineGap": typo_line_gap,
                    "usWinAscent": win_ascent,
                    "usWinDescent": win_descent,
                    "sxHeight": x_height,
                    "sCapHeight": cap_height,
                }
            )
        return result

    def maxp_num_glyphs(self) -> int:
        raw = self.table("maxp")
        return struct.unpack_from(">H", raw, 4)[0]

    def hmtx(self) -> list[int]:
        raw = self.table("hmtx")
        number_of_hmetrics = self.hhea()["numberOfHMetrics"]
        num_glyphs = self.maxp_num_glyphs()
        advances: list[int] = []
        for index in range(number_of_hmetrics):
            advance, _lsb = struct.unpack_from(">Hh", raw, index * 4)
            advances.append(advance)
        if number_of_hmetrics:
            advances.extend([advances[-1]] * (num_glyphs - number_of_hmetrics))
        return advances[:num_glyphs]

    def cmap(self) -> dict[int, int]:
        raw = self.table("cmap")
        _version, num_tables = struct.unpack_from(">HH", raw, 0)
        candidates: list[tuple[int, int, int]] = []
        for index in range(num_tables):
            platform_id, encoding_id, offset = struct.unpack_from(">HHI", raw, 4 + index * 8)
            fmt, = struct.unpack_from(">H", raw, offset)
            priority = 0
            if platform_id == 3 and encoding_id == 10 and fmt == 12:
                priority = 5
            elif platform_id == 0 and fmt == 12:
                priority = 4
            elif platform_id == 3 and encoding_id == 1 and fmt == 4:
                priority = 3
            elif platform_id == 0 and fmt == 4:
                priority = 2
            if priority:
                candidates.append((priority, offset, fmt))
        if not candidates:
            raise ValueError("no supported cmap subtable")
        _priority, offset, fmt = max(candidates)
        if fmt == 4:
            return self._cmap_format4(raw, offset)
        return self._cmap_format12(raw, offset)

    @staticmethod
    def _cmap_format4(raw: bytes, offset: int) -> dict[int, int]:
        seg_count_x2, = struct.unpack_from(">H", raw, offset + 6)
        seg_count = seg_count_x2 // 2
        end_codes_offset = offset + 14
        start_codes_offset = end_codes_offset + seg_count_x2 + 2
        id_deltas_offset = start_codes_offset + seg_count_x2
        id_range_offsets_offset = id_deltas_offset + seg_count_x2
        mapping: dict[int, int] = {}
        for segment in range(seg_count):
            end_code, = struct.unpack_from(">H", raw, end_codes_offset + segment * 2)
            start_code, = struct.unpack_from(">H", raw, start_codes_offset + segment * 2)
            id_delta, = struct.unpack_from(">h", raw, id_deltas_offset + segment * 2)
            range_offset, = struct.unpack_from(">H", raw, id_range_offsets_offset + segment * 2)
            if start_code == 0xFFFF and end_code == 0xFFFF:
                continue
            for code in range(start_code, end_code + 1):
                if range_offset == 0:
                    glyph = (code + id_delta) & 0xFFFF
                else:
                    glyph_offset = (
                        id_range_offsets_offset + segment * 2 + range_offset + (code - start_code) * 2
                    )
                    glyph, = struct.unpack_from(">H", raw, glyph_offset)
                    if glyph:
                        glyph = (glyph + id_delta) & 0xFFFF
                if glyph:
                    mapping[code] = glyph
        return mapping

    @staticmethod
    def _cmap_format12(raw: bytes, offset: int) -> dict[int, int]:
        num_groups, = struct.unpack_from(">I", raw, offset + 12)
        mapping: dict[int, int] = {}
        for group in range(num_groups):
            start_char, end_char, start_glyph = struct.unpack_from(">III", raw, offset + 16 + group * 12)
            for code in range(start_char, end_char + 1):
                mapping[code] = start_glyph + (code - start_char)
        return mapping

    def names(self) -> dict[str, str]:
        if "name" not in self.tables:
            return {}
        raw = self.table("name")
        _format, count, string_offset = struct.unpack_from(">HHH", raw, 0)
        wanted = {0: "copyright", 1: "family", 2: "subfamily", 5: "version"}
        found: dict[str, str] = {}
        for index in range(count):
            platform_id, encoding_id, _language_id, name_id, length, offset = struct.unpack_from(
                ">HHHHHH", raw, 6 + index * 12
            )
            if name_id not in wanted or wanted[name_id] in found:
                continue
            chunk = raw[string_offset + offset : string_offset + offset + length]
            if platform_id == 3 or (platform_id == 0 and encoding_id in (3, 4)):
                found[wanted[name_id]] = chunk.decode("utf-16-be", errors="replace")
            elif platform_id == 1 and encoding_id == 0:
                found[wanted[name_id]] = chunk.decode("mac-roman", errors="replace")
        return found


def font_metrics(data: bytes, style: str) -> dict:
    font = TrueType(data)
    head = font.head()
    hhea = font.hhea()
    advances = font.hmtx()
    cmap = font.cmap()
    units = head["unitsPerEm"]

    def advance_em(ch: str) -> float | None:
        glyph = cmap.get(ord(ch))
        if glyph is None or glyph >= len(advances):
            return None
        return round(advances[glyph] / units, 6)

    chars: dict[str, dict] = {}
    cmap_samples: dict[str, dict] = {}
    for group, samples in CHAR_GROUPS.items():
        for ch in samples:
            key = f"U+{ord(ch):04X}"
            glyph = cmap.get(ord(ch))
            entry = {
                "char": ch,
                "codepoint": ord(ch),
                "glyphId": glyph,
                "advanceUnits": advances[glyph] if glyph is not None and glyph < len(advances) else None,
                "advanceEm": advance_em(ch),
            }
            chars.setdefault(group, {})[key] = entry
            cmap_samples[key] = {
                "char": ch,
                "glyphId": glyph,
            }

    strings = {}
    for text in STRINGS:
        total_units = 0
        missing = []
        per_char = {}
        for ch in text:
            glyph = cmap.get(ord(ch))
            if glyph is None or glyph >= len(advances):
                missing.append(f"U+{ord(ch):04X}")
                continue
            width = advances[glyph]
            total_units += width
            per_char[f"U+{ord(ch):04X}"] = width
        strings[text] = {
            "totalAdvanceUnits": total_units,
            "totalAdvanceEm": round(total_units / units, 6),
            "missing": missing,
            "glyphSequence": [
                {
                    "char": ch,
                    "codepoint": ord(ch),
                    "glyphId": cmap.get(ord(ch)),
                    "advanceUnits": advances[cmap[ord(ch)]]
                    if ord(ch) in cmap and cmap[ord(ch)] < len(advances)
                    else None,
                }
                for ch in text
            ],
        }

    bold = style in ("bold", "bold-italic")
    italic = style in ("italic", "bold-italic")
    oracle_advance = {
        ch: advance_em(ch)
        for ch in " A1aZz0.,!?-MmWwftrj"
    }
    approximation = {
        "ascentEm": APPROX_ASCENT_EM,
        "descentEm": APPROX_DESCENT_EM,
        "lineGapEm": APPROX_LINE_GAP_EM,
        "lineHeightEm": round(APPROX_ASCENT_EM + APPROX_DESCENT_EM + APPROX_LINE_GAP_EM, 6),
        "samples": {
            f"U+{ord(ch):04X}": {
                "char": ch,
                "approxAdvanceEm": approx_advance_em(ch, bold, italic),
                "oracleAdvanceEm": oracle_advance[ch],
                "deltaEm": (
                    round(approx_advance_em(ch, bold, italic) - oracle_advance[ch], 6)
                    if oracle_advance[ch] is not None
                    else None
                ),
            }
            for ch in oracle_advance
        },
    }

    return {
        "style": style,
        "names": font.names(),
        "head": head,
        "hhea": hhea,
        "os2": font.os2(),
        "metricsEm": {
            "ascent": round(hhea["ascender"] / units, 6),
            "descent": round(-hhea["descender"] / units, 6),
            "lineGap": round(hhea["lineGap"] / units, 6),
            "lineHeight": round(
                (hhea["ascender"] - hhea["descender"] + hhea["lineGap"]) / units, 6
            ),
            "spaceAdvance": advance_em(" "),
        },
        "glyphCount": len(advances),
        "cmapSize": len(cmap),
        "cmapSamples": {k: v for k, v in sorted(cmap_samples.items(), key=lambda kv: kv[0])},
        "characters": {
            group: {k: v for k, v in sorted(entries.items(), key=lambda kv: kv[0])}
            for group, entries in chars.items()
        },
        "strings": strings,
        "approximationOracleDelta": approximation,
    }


def build_reference(root: Path) -> dict:
    font_dir = root / FONT_DIR
    fixture_dir = root / FIXTURE_DIR
    license_path = font_dir / LICENSE_NAME
    license_bytes = license_path.read_bytes()

    manifest_lines = []
    faces: dict[str, dict] = {}
    for style, filename in FONTS:
        path = font_dir / filename
        data = path.read_bytes()
        digest = hashlib.sha256(data).hexdigest()
        rel = (FONT_DIR / filename).as_posix()
        manifest_lines.append(
            f"font_role=response-document-standard family=Liberation Sans path={rel} "
            f"sha256={digest} bytes={len(data)} style={style} loaded_by_botooxml=false"
        )
        faces[style] = {
            "path": rel,
            "sha256": digest,
            "bytes": len(data),
            "loadedByBotooxml": False,
            "metrics": font_metrics(data, style),
        }

    provenance = {
        "issue": 4710,
        "requirement": "R02",
        "metricsVersion": "gb-pinned-metrics-1",
        "generator": "tools/r02_font_metrics_oracle.py",
        "generatorAlgorithm": "stdlib-sfnt-head-hhea-hmtx-cmap-format4-format12-name-os2",
        "parserDependencies": [],
        "fontFamily": "Liberation Sans",
        "fontSource": "botui/ui/suite/vendor/pdfjs/standard_fonts (existing repository PDF.js standard fonts)",
        "license": {
            "name": "GNU GPL v2 with Liberation font embedding exception (Liberation Font Software)",
            "file": (FONT_DIR / LICENSE_NAME).as_posix(),
            "sha256": hashlib.sha256(license_bytes).hexdigest(),
            "bytes": len(license_bytes),
        },
        "realFontShaping": "blocked-single-dependency-wasm-contract",
        "botooxmlLoadsFontBinaries": False,
        "note": (
            "Reference metrics are generated offline from the pinned TTF files and "
            "committed as JSON; botooxml only reads the JSON fixture in tests and "
            "continues to shape with the deterministic gb-pinned-metrics-1 approximation."
        ),
    }

    return {
        "schema": "r02-pinned-font-metrics-reference-v1",
        "provenance": provenance,
        "faces": faces,
        "manifestLines": manifest_lines,
    }


def render(reference: dict) -> str:
    return json.dumps(reference, ensure_ascii=False, indent=2, sort_keys=True) + "\n"


def cmd_write(root: Path) -> int:
    reference = build_reference(root)
    fixture_dir = root / FIXTURE_DIR
    fixture_dir.mkdir(parents=True, exist_ok=True)
    (fixture_dir / REFERENCE_NAME).write_text(render(reference), encoding="utf-8")
    (fixture_dir / "provenance.txt").write_text(render_provenance(reference), encoding="utf-8")
    print(f"wrote {FIXTURE_DIR / REFERENCE_NAME} and provenance.txt")
    return 0


def render_provenance(reference: dict) -> str:
    provenance = reference["provenance"]
    lines = [
        "# R02 (#4710) pinned font metrics provenance",
        "# Generated offline by tools/r02_font_metrics_oracle.py using only the",
        "# Python standard library (no fontTools). botooxml reads only the committed",
        "# JSON fixture; it does not load, decode or parse the font binaries.",
        f"schema={reference['schema']}",
        f"metrics_version={provenance['metricsVersion']}",
        f"generator={provenance['generator']}",
        f"parser_algorithm={provenance['generatorAlgorithm']}",
        f"parser_dependencies={','.join(provenance['parserDependencies']) or 'none'}",
        f"font_family={provenance['fontFamily']}",
        f"font_source={provenance['fontSource']}",
        f"license_name={provenance['license']['name']}",
        f"license_file={provenance['license']['file']}",
        f"license_sha256={provenance['license']['sha256']}",
        f"license_bytes={provenance['license']['bytes']}",
        f"real_font_shaping={provenance['realFontShaping']}",
        f"botooxml_loads_font_binaries={'true' if provenance['botooxmlLoadsFontBinaries'] else 'false'}",
    ]
    for style, face in reference["faces"].items():
        lines.append(
            f"font style={style} path={face['path']} sha256={face['sha256']} "
            f"bytes={face['bytes']}"
        )
    return "\n".join(lines) + "\n"


def cmd_check(root: Path) -> int:
    reference = build_reference(root)
    expected = render(reference)
    path = root / FIXTURE_DIR / REFERENCE_NAME
    if not path.is_file():
        print(f"FAIL: missing {path}", file=sys.stderr)
        return 1
    actual = path.read_text(encoding="utf-8")
    if actual != expected:
        print(
            f"FAIL: {FIXTURE_DIR / REFERENCE_NAME} does not match regenerated oracle; "
            "run tools/r02_font_metrics_oracle.py --write",
            file=sys.stderr,
        )
        return 1
    prov_path = root / FIXTURE_DIR / "provenance.txt"
    if not prov_path.is_file() or prov_path.read_text(encoding="utf-8") != render_provenance(reference):
        print("FAIL: provenance.txt does not match regenerated oracle", file=sys.stderr)
        return 1
    print("OK: metrics_reference.json and provenance.txt match pinned fonts")
    return 0


def cmd_selftest(root: Path) -> int:
    reference = build_reference(root)
    regular = reference["faces"]["regular"]["metrics"]
    bold = reference["faces"]["bold"]["metrics"]
    units = regular["head"]["unitsPerEm"]
    if units != 2048:
        print(f"FAIL: expected Liberation Sans unitsPerEm 2048, got {units}", file=sys.stderr)
        return 1
    for style, face in reference["faces"].items():
        metrics = face["metrics"]
        if metrics["metricsEm"]["spaceAdvance"] is None:
            print(f"FAIL: {style} missing space glyph", file=sys.stderr)
            return 1
        for text, entry in metrics["strings"].items():
            if entry["missing"]:
                print(f"FAIL: {style} string {text!r} missing {entry['missing']}", file=sys.stderr)
                return 1
    if bold["characters"]["latin_upper"]["U+0041"]["advanceUnits"] == regular["characters"]["latin_upper"]["U+0041"]["advanceUnits"]:
        print("FAIL: expected bold A advance to differ from regular", file=sys.stderr)
        return 1
    delta = regular["approximationOracleDelta"]
    exact = sum(
        1
        for sample in delta["samples"].values()
        if sample["oracleAdvanceEm"] is not None and abs(sample["deltaEm"] or 0.0) < 0.0005
    )
    total = len(delta["samples"])
    if exact == total:
        print("FAIL: approximation unexpectedly matched every oracle sample", file=sys.stderr)
        return 1
    print(f"OK: selftest verified 4 faces, {total - exact}/{total} oracle samples differ as expected")
    return 0


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    group = parser.add_mutually_exclusive_group(required=True)
    group.add_argument("--write", action="store_true")
    group.add_argument("--check", action="store_true")
    group.add_argument("--selftest", action="store_true")
    args = parser.parse_args(argv)
    root = Path(__file__).resolve().parent.parent
    if args.write:
        return cmd_write(root)
    if args.check:
        return cmd_check(root)
    return cmd_selftest(root)


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
