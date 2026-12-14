#!/usr/bin/env python3
"""Regression pins for the suite HTML guard (#3615/#3617/#3618/#3620).

The guard itself is the executable contract. These tests keep the corruptions
it was written to catch from silently returning: truncated admin fragments,
dangling htmx targets and the empty-element artifacts found in the audit.

Run directly (``python3 scripts/tests/test_suite_html_guard.py``) or with
``python3 -m unittest discover -s scripts/tests``. Offline, standard library.
"""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import suite_html_guard as guard  # noqa: E402


class SuiteHtmlGuardTest(unittest.TestCase):
    def test_every_scanned_file_is_clean(self) -> None:
        files = []
        for root in guard.SCAN_ROOTS:
            if root.is_dir():
                files.extend(sorted(root.rglob("*.html")))
        findings = []
        for path in sorted(set(files)):
            findings.extend(guard.check_file(path))
        self.assertEqual([], findings)

    def test_baseline_is_empty(self) -> None:
        self.assertEqual(set(), guard.load_baseline())

    def test_truncated_admin_pages_close(self) -> None:
        for name in (
            "accounts.html",
            "admin-dashboard.html",
            "contacts.html",
            "onboarding.html",
            "operations-dashboard.html",
            "organization-switcher.html",
        ):
            path = guard.ROOT / "botui" / "ui" / "suite" / "admin" / name
            self.assertEqual([], guard.check_file(path), name)

    def test_hx_targets_resolve(self) -> None:
        for relative in (
            "botui/ui/suite/admin/contacts.html",
            "botui/ui/suite/admin/groups.html",
            "botui/ui/suite/billing/billing.html",
            "botui/ui/suite/billing/partials/payment-form.html",
            "botui/ui/suite/calendar/calendar.html",
            "botui/ui/suite/dashboards/partials/00_header.html",
            "botui/ui/suite/partials/sessions.html",
        ):
            path = guard.ROOT / relative
            self.assertEqual([], guard.check_file(path), relative)

    def test_empty_structural_artifact_is_detected(self) -> None:
        for text in ("<h1></h1>Title</h1>", "<label></label>Group Name"):
            self.assertIsNotNone(guard.EMPTY_THEN_TEXT.search(text), text)
        # Empty style hooks (icons, dots, spinners) are legitimate.
        self.assertIsNone(
            guard.EMPTY_THEN_TEXT.search('<span class="dot"></span>Label')
        )

    def test_stray_and_discarded_closers_are_detected(self) -> None:
        stray = guard.Scan(guard.ROOT / "fixture.html")
        stray.feed("<th></th></th>")
        stray.close()
        stray.finish()
        self.assertEqual([("th", 1)], stray.strays)

        discarded = guard.Scan(guard.ROOT / "fixture.html")
        discarded.feed("<svg><g></svg>")
        discarded.close()
        discarded.finish()
        self.assertEqual(
            [("svg", 1, [("g", 1)])],
            discarded.discarded,
        )

    def test_partial_targets_the_parent_layout(self) -> None:
        ids = guard.sibling_ids(
            guard.ROOT / "botui" / "ui" / "suite" / "billing" / "partials" / "payment-form.html"
        )
        self.assertIn("payments-table-body", ids)


if __name__ == "__main__":
    unittest.main()
