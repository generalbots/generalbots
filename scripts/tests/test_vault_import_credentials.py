#!/usr/bin/env python3
"""Pure-Python tests for the Vault metadata importer (#3321).

Run with::

    python3 -m unittest scripts.tests.test_vault_import_credentials -v

No network, PostgreSQL or Vault is used. The committed fixture is synthetic
and intentionally contains no secret value.
"""

from __future__ import annotations

import json
import sys
import unittest
from pathlib import Path
from unittest import mock

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))

from vault import import_credentials as imp  # noqa: E402

FIXTURE = SCRIPTS / "vault" / "fixtures" / "sample_credentials.jsonl"


class ImportCredentialMetadataTests(unittest.TestCase):
    def test_fixture_parses_and_has_twenty_items(self) -> None:
        items = imp.parse_jsonl(FIXTURE)
        self.assertEqual(len(items), 20)
        self.assertTrue(all(item["name"] for item in items))
        self.assertEqual({item["status"] for item in items}, {"active", "archived", "expired"})

    def test_payload_contains_no_secret_fields(self) -> None:
        payload = imp.build_payload(imp.parse_jsonl(FIXTURE))
        self.assertEqual(len(payload["items"]), 20)
        serialized = json.dumps(payload)
        for forbidden in ("password", "api_key", "secret", "secret_value"):
            self.assertNotIn(f'"{forbidden}"', serialized)

    def test_payload_is_idempotent(self) -> None:
        items = imp.parse_jsonl(FIXTURE)
        self.assertEqual(imp.build_payload(items), imp.build_payload(items))

    def test_status_mapping_preserves_known_states(self) -> None:
        self.assertEqual(imp.normalize_status("Active"), "active")
        self.assertEqual(imp.normalize_status(" archived "), "archived")
        self.assertEqual(imp.normalize_status("expired"), "expired")
        self.assertEqual(imp.normalize_status("deleted"), "active")
        self.assertEqual(imp.normalize_status(None), "active")

    def test_sanitize_strips_secret_fields_and_blank_names(self) -> None:
        row = {
            "name": "Example",
            "category": "llm",
            "status": "ARCHIVED",
            "password": "synthetic",
            "api_key": "synthetic",
            "secret": {"password": "synthetic"},
            "metadata": {"provider": "example"},
        }
        clean = imp.sanitize_item(row)
        self.assertIsNotNone(clean)
        assert clean is not None
        self.assertEqual(clean["status"], "archived")
        self.assertNotIn("password", clean)
        self.assertNotIn("api_key", clean)
        self.assertNotIn("secret", clean)
        self.assertEqual(clean["metadata"], {"provider": "example"})
        self.assertIsNone(imp.sanitize_item({"name": "  "}))

    def test_nested_metadata_secrets_are_stripped(self) -> None:
        row = {
            "name": "Example",
            "metadata": {
                "provider": "example",
                "auth": {"password": "synthetic", "token": "synthetic"},
            },
        }
        clean = imp.sanitize_item(row)
        self.assertIsNotNone(clean)
        assert clean is not None
        self.assertEqual(clean["metadata"], {"provider": "example", "auth": {}})

    def test_dry_run_never_calls_the_endpoint(self) -> None:
        with mock.patch.object(imp, "post_batch") as post:
            result = imp.run(imp.parse_jsonl(FIXTURE), apply=False)
        post.assert_not_called()
        self.assertFalse(result["applied"])
        self.assertEqual(result["planned"], 20)

    def test_apply_sends_idempotent_batches(self) -> None:
        calls: list[dict] = []

        def fake_post(_endpoint: str, payload: dict, _cookie: str, _csrf: str, _timeout: float) -> dict:
            calls.append(payload)
            return {"inserted": len(payload["items"]), "updated": 0, "skipped": 0}

        with mock.patch.object(imp, "post_batch", side_effect=fake_post):
            result = imp.run(imp.parse_jsonl(FIXTURE), apply=True, batch_size=7)

        self.assertTrue(result["applied"])
        self.assertEqual(result["inserted"], 20)
        self.assertEqual([len(call["items"]) for call in calls], [7, 7, 6])
        self.assertTrue(all(
            item.get("status", "active") in imp.ALLOWED_STATUSES
            for call in calls for item in call["items"]
        ))

    def test_invalid_json_line_is_reported(self) -> None:
        with self.assertRaises(ValueError):
            imp.parse_jsonl_text('{"name": "Example"}\nnot-json\n')

    def test_batches_reject_invalid_size(self) -> None:
        with self.assertRaises(ValueError):
            imp.batches([{"name": "Example"}], 0)


if __name__ == "__main__":
    unittest.main()
