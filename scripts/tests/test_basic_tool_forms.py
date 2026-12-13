#!/usr/bin/env python3
"""ADD TOOL / USE TOOL reconciliation (issue #3559).

`ADD TOOL` was a pre-release spelling of `USE TOOL`; only `USE TOOL` has a
registration (`botbasic_ai::keywords::use_tool`). This test keeps the two
surfaces from drifting apart again:

- no shipped template contains an executable `ADD TOOL` statement;
- the compiler rejects the retired spelling with an actionable diagnostic
  *before* the multiword rewrite table runs, so it can never be silently
  aliased or associate a tool twice;
- `USE TOOL` stays advertised, handled and rewritable;
- isolated fixtures prove the statement scanner distinguishes the two.

Run directly (``python3 scripts/tests/test_basic_tool_forms.py``) or with
``python3 -m unittest discover -s scripts/tests``. Offline, standard library.
"""

from __future__ import annotations

import re
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import basic_parse  # noqa: E402
from basic_statements import template_usage  # noqa: E402
from check_basic_surface import handler_names  # noqa: E402

COMPILER_SRC = basic_parse.CRATES / "botbasic_compiler" / "src"
PREPROCESS = COMPILER_SRC / "preprocess_basic.rs"
UNSUPPORTED = basic_parse.UNSUPPORTED
USE_TOOL_SRC = basic_parse.CRATES / "botbasic_ai" / "src" / "keywords" / "use_tool.rs"
FIXTURES = Path(__file__).resolve().parent / "fixtures" / "basic"


def normalize(name: str) -> str:
    return " ".join(name.replace("_", " ").upper().split())


class BasicToolFormsTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.inv = basic_parse.build_inventory()
        cls.unavailable = {
            normalize(entry["name"]): entry for entry in cls.inv["unavailable"]
        }
        cls.advertised = {normalize(name) for name in cls.inv["advertised"]}
        cls.handlers = handler_names(cls.inv)

    def test_add_tool_is_unavailable_not_advertised(self) -> None:
        self.assertIn("ADD TOOL", self.unavailable)
        self.assertNotIn("ADD TOOL", self.advertised)
        alternative = self.unavailable["ADD TOOL"]["alternative"]
        self.assertIn("USE TOOL", alternative)
        self.assertIn("never had a registration", alternative)

    def test_use_tool_stays_advertised_and_handled(self) -> None:
        self.assertIn("USE TOOL", self.advertised)
        self.assertIn("USE TOOL", self.handlers)

    def test_no_shipped_template_uses_the_retired_statement(self) -> None:
        retired = template_usage(basic_parse.TEMPLATES, {"ADD TOOL"})
        self.assertEqual({}, retired, "a template still emits ADD TOOL")
        registered = template_usage(basic_parse.TEMPLATES, {"USE TOOL"})
        self.assertGreaterEqual(
            registered.get("USE TOOL", 0),
            20,
            "the migrated start.bas files must keep USE TOOL",
        )

    def test_compiler_rejects_add_tool_before_the_rewriter(self) -> None:
        text = UNSUPPORTED.read_text(encoding="utf-8", errors="replace")
        table = re.search(r"UNAVAILABLE_STATEMENTS[^=]*=\s*&\[(.*?)\n\];", text, re.S)
        self.assertIsNotNone(table, "cannot read UNAVAILABLE_STATEMENTS")
        body = table.group(1) if table else ""
        self.assertRegex(body, r'"ADD TOOL"\s*,')
        self.assertIn("USE TOOL", body.split('"ADD TOOL"', 1)[1])

        preprocess = PREPROCESS.read_text(encoding="utf-8", errors="replace")
        diagnose_at = preprocess.find("unsupported_syntax::diagnose(source)")
        rewrite_at = preprocess.find("convert_multiword_keywords")
        self.assertGreaterEqual(diagnose_at, 0, "diagnose is not wired into preprocessing")
        self.assertGreaterEqual(rewrite_at, 0, "rewrite stage is missing")
        self.assertLess(
            diagnose_at,
            rewrite_at,
            "ADD TOOL must be rejected before the rewrite table can alias it",
        )

    def test_rewriter_keeps_use_tool_and_never_add_tool(self) -> None:
        text = basic_parse.ALIASES.read_text(encoding="utf-8", errors="replace")
        self.assertIn(r'r#"USE\s+TOOL"#', text)
        self.assertNotIn(
            r'r#"ADD\s+TOOL"#',
            text,
            "ADD TOOL must not be silently rewritten; it is a retirement diagnostic",
        )

    def test_missing_tool_fixtures_record_both_behaviours(self) -> None:
        # The retired spelling is detected by the scanner and by the compiler...
        self.assertEqual(
            1, template_usage(FIXTURES, {"ADD TOOL"}).get("ADD TOOL", 0)
        )
        # ...and the registered spelling naming an absent tool is still a
        # valid statement. Runtime (not the compiler) reports the missing
        # manifest, so a fixture cannot turn into a compile-time false alarm.
        self.assertEqual(
            1, template_usage(FIXTURES, {"USE TOOL"}).get("USE TOOL", 0)
        )
        source = USE_TOOL_SRC.read_text(encoding="utf-8", errors="replace")
        self.assertIn("is not available. .mcp.json file not found.", source)


if __name__ == "__main__":
    unittest.main()
