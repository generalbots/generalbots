#!/usr/bin/env python3
"""Static coverage for the BASIC availability split (issues #3563–#3566).

The catalog (`get_all_keywords()`) is the closed set the model may emit; a name
without a registration belongs in `get_unavailable_keywords()` instead. These
tests read the real sources, so they fail when a phantom verb is advertised
again or a removed verb becomes executable without moving back to the catalog.

Run directly (``python3 scripts/tests/test_basic_unavailable.py``) or with
``python3 -m unittest discover -s scripts/tests``. Offline, standard library.
"""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import basic_parse  # noqa: E402

GROUPS = {
    3563: [
        "SECURITY TOOL STATUS",
        "SECURITY RUN SCAN",
        "SECURITY GET REPORT",
        "SECURITY UPDATE DEFINITIONS",
        "SECURITY START SERVICE",
        "SECURITY STOP SERVICE",
        "SECURITY INSTALL TOOL",
        "SECURITY HARDENING SCORE",
    ],
    3564: ["BOT REFLECTION", "USER FACTS"],
    3565: ["USE MCP", "MCP LIST TOOLS", "MCP INVOKE"],
    3566: ["AUTO TASK", "PLAN START", "PLAN END", "OPTION A OR B", "DECIDE"],
}


def normalize(name: str) -> str:
    return " ".join(name.replace("_", " ").upper().split())


class BasicAvailabilityTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.inv = basic_parse.build_inventory()
        cls.unavailable = {
            normalize(entry["name"]): entry for entry in cls.inv["unavailable"]
        }
        cls.advertised = {normalize(name) for name in cls.inv["advertised"]}

    def test_removed_verbs_are_listed_as_unavailable(self) -> None:
        for issue, names in GROUPS.items():
            for name in names:
                self.assertIn(
                    normalize(name),
                    self.unavailable,
                    f"#{issue}: {name} is neither advertised nor listed as unavailable",
                )

    def test_removed_verbs_are_not_advertised(self) -> None:
        for issue, names in GROUPS.items():
            for name in names:
                self.assertNotIn(
                    normalize(name),
                    self.advertised,
                    f"#{issue}: {name} is advertised but has no registration",
                )

    def test_every_unavailable_verb_names_an_alternative(self) -> None:
        for name, entry in self.unavailable.items():
            self.assertTrue(
                entry["alternative"].strip(),
                f"{name} was removed without naming the registered surface to use",
            )

    def test_unavailable_list_is_shrink_only(self) -> None:
        self.assertEqual(
            [],
            self.inv["reactivated"],
            "a verb is registered again; move it back into get_all_keywords() "
            "and delete the get_unavailable_keywords() entry",
        )
        self.assertEqual(
            [],
            self.inv["advertised_unavailable"],
            "a name cannot be both advertised and unavailable",
        )


if __name__ == "__main__":
    unittest.main()
