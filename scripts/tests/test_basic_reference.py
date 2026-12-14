#!/usr/bin/env python3
"""Static checks for issues #3567, #3568 and #3569.

- the governance phrases are not executable and are listed as unavailable;
- the two multi-bot phrases are not executable, while `BROADCAST` (with an
  explicit recipient list) and `TRANSFER TO HUMAN` stay available;
- every source path the generated reference prints exists, and the generated
  pages are current.

Run with ``python3 -m unittest discover -s scripts/tests`` (offline).
"""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import basic_parse  # noqa: E402
import gen_basic_reference  # noqa: E402

GROUPS = {
    3567: [
        "AUDIT LOG",
        "CHECK CONSTRAINTS",
        "REQUIRE APPROVAL",
        "SIMULATE IMPACT",
    ],
    3568: ["BROADCAST TO BOTS", "TRANSFER CONVERSATION"],
    3569: ["ON CHANGE"],
}


def normalize(name: str) -> str:
    return " ".join(name.replace("_", " ").upper().split())


class BasicReferenceTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.inv = basic_parse.build_inventory()
        cls.unavailable = {normalize(entry["name"]) for entry in cls.inv["unavailable"]}
        cls.advertised = {normalize(name) for name in cls.inv["advertised"]}
        cls.sources: set[str] = set()
        for entry in cls.inv["keywords"] + cls.inv["directives"]:
            cls.sources.add(entry["source"])
        for entry in cls.inv["functions"]:
            cls.sources.update(entry["sources"])

    def assert_unavailable(self, issue: int, names: list[str]) -> None:
        for name in names:
            key = normalize(name)
            self.assertIn(key, self.unavailable, f"#{issue}: {name} is not listed")
            self.assertNotIn(key, self.advertised, f"#{issue}: {name} is advertised")

    def test_issue_3567_governance_verbs_are_unavailable(self) -> None:
        self.assert_unavailable(3567, GROUPS[3567])

    def test_issue_3568_multi_bot_verbs_are_unavailable(self) -> None:
        self.assert_unavailable(3568, GROUPS[3568])

    def test_issue_3569_on_change_is_unavailable(self) -> None:
        self.assert_unavailable(3569, GROUPS[3569])

    def test_unavailable_names_are_not_runtime_directives(self) -> None:
        # `ON CHANGE` has a Directive enum arm and a row in the conflict table,
        # but `preprocess_basic.rs` never inserts it (#3569). The generated
        # inventory must list only directives the preprocessor consumes.
        directives = {normalize(entry["name"]) for entry in self.inv["directives"]}
        self.assertNotIn("ON CHANGE", directives)
        self.assertNotIn("ON EMAIL FROM", directives)
        for consumed in ("SET SCHEDULE", "ON EVENT", "ON UPDATE OF", "WEBHOOK",
                         "USE WEBSITE"):
            self.assertIn(consumed, directives)

    def test_proven_messaging_forms_stay_available(self) -> None:
        self.assertIn("BROADCAST", self.advertised)
        self.assertIn("TRANSFER TO HUMAN", self.advertised)
        self.assertNotIn("BROADCAST TO BOTS", self.advertised)
        self.assertNotIn("TRANSFER CONVERSATION", self.advertised)

    def test_every_generated_source_path_exists(self) -> None:
        missing = sorted(source for source in self.sources
                         if not (basic_parse.REPO / source).is_file())
        self.assertEqual([], missing, "generated reference points at missing files")

    def test_generated_pages_are_current(self) -> None:
        stale = [
            path.relative_to(basic_parse.REPO).as_posix()
            for path, body in gen_basic_reference.render(self.inv).items()
            if not path.is_file()
            or path.read_text(encoding="utf-8", errors="replace") != body
        ]
        self.assertEqual([], stale, "run python3 scripts/gen_basic_reference.py")


if __name__ == "__main__":
    unittest.main()
