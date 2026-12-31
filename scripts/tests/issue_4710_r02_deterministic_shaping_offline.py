#!/usr/bin/env python3
"""R02 (#4710) deterministic shaping/wrapping static contract checks.

Runs without cargo/rustc/node. Verifies that the pure-Rust approximation keeps
the single-dependency WASM contract, stays within the 450-line source limit,
keeps the improved grapheme/bidi/CJK/warning paths in source, and documents
them in the R02 notes and botbook page.

Run: python3 scripts/tests/issue_4710_r02_deterministic_shaping_offline.py
"""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CRATE = ROOT / "botserver/crates/botooxml"
SRC = CRATE / "src"
R02_SOURCES = [
    SRC / "text.rs",
    SRC / "text_shape.rs",
    SRC / "text_graphemes.rs",
    SRC / "text_bidi.rs",
    SRC / "text_deterministic_tests.rs",
    SRC / "pagination_layout.rs",
    SRC / "pagination_shaping_wrapping_tests.rs",
    SRC / "pagination.rs",
]
DOCS = [
    ROOT / "botserver/crates/botooxml/R02_FONT_EVALUATION.md",
    ROOT / "botbook/src/07-user-interface/apps/office-text-shaping.md",
    CRATE / "tests/fixtures/4710/README.md",
]


def read(path: Path) -> str:
    return path.read_text(encoding="utf-8")


class R02DeterministicShapingStaticTests(unittest.TestCase):
    def test_wasm_single_dependency_contract_unchanged(self):
        manifest = read(CRATE / "Cargo.toml")
        deps = manifest.split("[dependencies]", 1)[1].split("[", 1)[0]
        names = [
            line.split("=", 1)[0].strip()
            for line in deps.splitlines()
            if "=" in line and not line.strip().startswith("#")
        ]
        self.assertEqual(names, ["flate2"])
        lock = read(ROOT / "Cargo.lock")
        block = lock.split('name = "botooxml"', 1)[1].split("[[package]]", 1)[0]
        deps_block = block.split("dependencies = [", 1)[1].split("]", 1)[0]
        locked = [line.strip().strip('",') for line in deps_block.splitlines() if line.strip()]
        self.assertEqual(locked, ["flate2"])

    def test_pure_rust_sources_avoid_unicode_crate_imports(self):
        for path in R02_SOURCES:
            text = read(path)
            self.assertNotIn("use unicode_", text, path)
            self.assertNotIn("extern crate", text, path)
            self.assertNotIn("unsafe", text, path)

    def test_r02_sources_stay_within_line_limit(self):
        for path in R02_SOURCES:
            lines = len(read(path).splitlines())
            self.assertLessEqual(lines, 450, f"{path.relative_to(ROOT)} has {lines} lines")

    def test_shaping_and_wrapping_cases_exist_in_source(self):
        graphemes = read(SRC / "text_graphemes.rs")
        for token in [
            "cluster_is_emoji_presentation",
            "is_decimal_digit",
            "is_number_joiner",
            "is_cjk_forbidden_line_start",
            "is_cjk_forbidden_line_end",
            "hangul_joins",
        ]:
            self.assertIn(token, graphemes, token)
        bidi = read(SRC / "text_bidi.rs")
        for token in [
            "numeric_run_flags",
            "visual_order",
            "needs_directional_warning",
        ]:
            self.assertIn(token, bidi, token)
        shape = read(SRC / "text_shape.rs")
        for token in [
            "emoji are atomic pinned full-width clusters",
            "CJK glyph selection, punctuation and ideographic line breaking",
            "combining-mark glyph ids and attachment offsets",
            "DirectionalApproximation",
        ]:
            self.assertIn(token, shape, token)
        layout = read(SRC / "pagination_layout.rs")
        self.assertIn("shaped.is_cluster_boundary(offset)", layout)

    def test_r02_tests_cover_new_behaviours(self):
        tests = read(SRC / "text_deterministic_tests.rs")
        for token in [
            "emoji_keycap_skin_tone_and_zwj_combining_sequences_are_atomic",
            "rtl_mixed_numbers_and_arabic_indic_digits_form_contiguous_ltr_runs",
            "cjk_punctuation_and_combining_clusters_break_only_at_safe_boundaries",
            "directional_warning_covers_bidi_controls_and_rtl_mirroring",
        ]:
            self.assertIn(token, tests, token)
        wrapping = read(SRC / "pagination_shaping_wrapping_tests.rs")
        self.assertIn("wrapping_keeps_emoji_combining_and_ligature_clusters_atomic", wrapping)
        self.assertIn("wrapping_cjk_punctuation_and_rtl_mixed_numbers_stays_logical", wrapping)

    def test_docs_describe_deterministic_approximation_scope(self):
        for path in DOCS:
            text = read(path)
            for token in [
                "gb-pinned-metrics-1",
                "flate2",
                "python3 tools/r02_font_metrics_oracle.py --check",
                "python3 tools/r02_font_metrics_oracle.py --selftest",
            ]:
                self.assertIn(token, text, f"{path.relative_to(ROOT)} missing {token}")
        docs = read(ROOT / "botbook/src/07-user-interface/apps/office-text-shaping.md")
        for token in [
            "Arabic-Indic",
            "keycap",
            "punctuation",
            "combining",
        ]:
            self.assertIn(token, docs, token)


if __name__ == "__main__":
    unittest.main(verbosity=2)
