"""Offline fixture coverage for scoped rollback publication preparation."""

from datetime import datetime, timedelta, timezone
import sys
from pathlib import Path
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from publish_rollback_ledgers import PublicationError, prepare_versions


class PrepareVersionsTests(unittest.TestCase):
    def fixture(self):
        cutover = datetime.now(timezone.utc) - timedelta(seconds=10)
        before = (cutover - timedelta(seconds=2)).isoformat()
        after = (cutover + timedelta(seconds=2)).isoformat()
        job = {
            "job_id": "job", "org_id": "organization", "branch_id": "branch",
            "cutover_revision": "approved-revision", "cutover_at": cutover.isoformat(),
            "baseline_id": "before", "observation_id": "after", "surfaces": ["contacts"],
        }
        frames = {
            "headers": [
                {"capture_id": capture, "surface": "contacts", "captured_at": stamp,
                 "expected_rows": 2, "complete": True}
                for capture, stamp in (("before", before), ("after", after))
            ],
            "records": [
                {"capture_id": capture, "surface": "contacts",
                 "record_key": record * 64, "digest": version * 64}
                for capture, record, version in (
                    ("before", "1", "a"), ("before", "2", "b"),
                    ("after", "2", "c"), ("after", "3", "d"),
                )
            ],
        }
        return job, frames

    def test_versions_preserve_deleted_and_added_keys(self):
        job, export = self.fixture()
        payload, _ = prepare_versions(job, export)
        self.assertEqual(payload["surfaces"], [{"surface": "contacts", "expected_rows": 3}])
        self.assertEqual(
            [(row["baseline_digest"], row["current_digest"]) for row in payload["versions"]],
            [("a" * 64, None), ("b" * 64, "c" * 64), (None, "d" * 64)],
        )

    def test_incomplete_or_duplicate_export_cannot_be_published(self):
        for change in ("missing row", "duplicate row", "incomplete surface"):
            with self.subTest(change=change):
                job, export = self.fixture()
                if change == "missing row":
                    export["records"].pop()
                elif change == "duplicate row":
                    export["records"][-1] = export["records"][-2].copy()
                else:
                    export["headers"][1]["complete"] = False
                with self.assertRaises(PublicationError):
                    prepare_versions(job, export)

    def test_capture_from_another_surface_is_rejected(self):
        job, export = self.fixture()
        export["records"][0]["surface"] = "mail"
        with self.assertRaises(PublicationError):
            prepare_versions(job, export)


if __name__ == "__main__":
    unittest.main()
