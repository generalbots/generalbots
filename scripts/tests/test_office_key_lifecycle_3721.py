#!/usr/bin/env python3
"""Offline tests for the #3721 key-lifecycle verifier.

Run with::

    python3 -m unittest scripts.tests.test_office_key_lifecycle_3721 -v

The tests execute the real drill (AES-256-GCM, scrypt recovery envelopes) and
then mutate synthetic transcripts to prove every fail-closed branch: missing
evidence, stale evidence, a broken journal, a failed check, a leaked key field,
a missing control record, and a control record that does not bind the drill.
No browser, cargo, network or production secret is used.
"""

from __future__ import annotations

import contextlib
import copy
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))

import office_key_lifecycle_3721 as kl  # noqa: E402

CLEAN = {"revision": "abc1234", "dirty": False}


def seed_source(root: Path) -> None:
    for relative, markers in kl.SOURCE_MARKERS.items():
        path = root / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text("\n".join(markers) + "\n", encoding="utf-8")


def temp_repo() -> tempfile.TemporaryDirectory:
    folder = tempfile.TemporaryDirectory()
    seed_source(Path(folder.name))
    return folder


def control_record(evidence: dict) -> dict:
    return {
        "schema": "control-evidence-v1",
        "issue": 3721,
        "control": "protected Office artifact key lifecycle",
        "build": copy.deepcopy(CLEAN),
        "owner": "security-lead",
        "status": "pass",
        "method": "scripts/office_key_lifecycle_3721.py --run --write-evidence",
        "evidence_ref": "private:security/3721/key-lifecycle",
        "reviewed_at": "2026-12-15T00:00:00Z",
        "drill_digest": evidence["journal"]["head"],
    }


@unittest.skipUnless(kl.AESGCM, "the cryptography package is not installed")
class DrillTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.drill = kl.run_drill(CLEAN)

    def test_every_required_check_passes(self) -> None:
        statuses = {item["id"]: item["status"] for item in self.drill.checks}
        self.assertEqual(set(statuses), set(kl.REQUIRED_CHECKS))
        self.assertTrue(all(status == kl.PASS for status in statuses.values()))
        self.assertEqual(self.drill.evidence["status"], kl.PASS)

    def test_required_operations_are_present(self) -> None:
        operations = {entry["op"] for entry in self.drill.evidence["operations"]}
        self.assertTrue(set(kl.REQUIRED_OPS).issubset(operations))
        refusals = [
            entry
            for entry in self.drill.evidence["operations"]
            if entry["op"] == "retire" and entry["result"] == "refused"
        ]
        self.assertGreaterEqual(len(refusals), 2)

    def test_journal_chain_verifies(self) -> None:
        journal = self.drill.evidence["journal"]
        self.assertTrue(journal["verified"])
        self.assertEqual(journal["entries"], len(self.drill.evidence["operations"]))
        self.assertEqual(kl.Journal("2026-12-15T00:00:00Z").verify(self.drill.evidence["operations"]), [])

    def test_evidence_covers_all_office_artifact_types(self) -> None:
        artifacts = self.drill.evidence["artifacts"]
        self.assertTrue({"docx", "xlsx", "pptx"}.issubset({item["kind"] for item in artifacts}))
        for item in artifacts:
            self.assertRegex(item["plaintext_sha256"], r"^[0-9a-f]{64}$")
            self.assertRegex(item["ciphertext_sha256"], r"^[0-9a-f]{64}$")
            self.assertGreater(item["bytes_ciphertext"], 0)

    def test_evidence_has_retired_key_tombstones(self) -> None:
        retired = [row for row in self.drill.evidence["keys"] if row.get("state") == "retired"]
        self.assertTrue(any(row["purpose"] == "kek" for row in retired))
        self.assertTrue(any(row["purpose"] == "dek" for row in retired))
        self.assertTrue(all(row["material_destroyed"] for row in retired))

    def test_evidence_contains_no_key_material(self) -> None:
        serialized = json.dumps(self.drill.evidence, sort_keys=True)
        for material in self.drill.secret_material:
            self.assertNotIn(material.hex(), serialized)
            self.assertNotIn(kl.b64(material), serialized)
        forbidden = {"material", "key_data", "plaintext", "passphrase", "recovery_secret"}
        self.assertFalse(forbidden & kl._all_keys(self.drill.evidence))

    def test_each_run_uses_fresh_key_material(self) -> None:
        second = kl.run_drill(CLEAN)
        self.assertNotEqual(second.evidence["run_id"], self.drill.evidence["run_id"])
        self.assertNotEqual(second.evidence["journal"]["head"], self.drill.evidence["journal"]["head"])
        self.assertNotEqual(set(second.secret_material), set(self.drill.secret_material))


@unittest.skipUnless(kl.AESGCM, "the cryptography package is not installed")
class VaultFailureTests(unittest.TestCase):
    def setUp(self) -> None:
        self.vault = kl.Vault("2026-12-15T00:00:00Z")
        self.kek = self.vault.generate("kek", primary=True)
        self.dek = self.vault.generate("dek", primary=True)
        self.vault.wrap_dek(self.dek.id, self.kek.id)

    def test_unknown_purpose_is_rejected(self) -> None:
        with self.assertRaises(kl.LifecycleError) as raised:
            self.vault.generate("signing")
        self.assertEqual(raised.exception.code, "invalid_purpose")

    def test_unknown_artifact_is_rejected(self) -> None:
        with self.assertRaises(kl.LifecycleError) as raised:
            self.vault.open_artifact("missing")
        self.assertEqual(raised.exception.code, "unknown_artifact")

    def test_unknown_key_is_rejected(self) -> None:
        with self.assertRaises(kl.LifecycleError) as raised:
            self.vault.protect_artifact("doc-1", "docx", b"body", "missing-key")
        self.assertEqual(raised.exception.code, "unknown_key")

    def test_expired_key_allows_reads_but_refuses_writes(self) -> None:
        self.vault.protect_artifact("doc-1", "docx", b"body", self.dek.id)
        self.dek.expires_at = "2026-12-14T00:00:00Z"
        self.assertEqual(self.vault.open_artifact("doc-1"), b"body")
        with self.assertRaises(kl.LifecycleError) as raised:
            self.vault.protect_artifact("doc-2", "docx", b"body", self.dek.id)
        self.assertEqual(raised.exception.code, "expired_key")

    def test_destroyed_material_is_unusable(self) -> None:
        self.dek.material = bytearray(b"\x00" * 16)
        with self.assertRaises(kl.LifecycleError) as raised:
            self.vault.protect_artifact("doc-1", "docx", b"body", self.dek.id)
        self.assertEqual(raised.exception.code, "key_material_destroyed")

    def test_restore_has_no_unwrapped_keys(self) -> None:
        self.vault.protect_artifact("doc-1", "docx", b"body", self.dek.id)
        restored = kl.Vault.restore(self.vault.persisted_state())
        self.assertEqual(restored.keys, {})
        with self.assertRaises(kl.LifecycleError) as raised:
            restored.open_artifact("doc-1")
        self.assertEqual(raised.exception.code, "unknown_key")

    def test_retire_unknown_key_and_double_retire(self) -> None:
        with self.assertRaises(kl.LifecycleError) as raised:
            self.vault.retire("missing")
        self.assertEqual(raised.exception.code, "unknown_key")
        spare = self.vault.generate("dek")
        self.vault.retire(spare.id)
        with self.assertRaises(kl.LifecycleError) as raised:
            self.vault.retire(spare.id)
        self.assertEqual(raised.exception.code, "already_retired")

    def test_primary_key_cannot_retire(self) -> None:
        with self.assertRaises(kl.LifecycleError) as raised:
            self.vault.retire(self.dek.id)
        self.assertEqual(raised.exception.code, "primary_key")

    def test_referenced_kek_cannot_retire(self) -> None:
        self.vault.generate("kek", primary=True)
        with self.assertRaises(kl.LifecycleError) as raised:
            self.vault.retire(self.kek.id)
        self.assertEqual(raised.exception.code, "referenced_by_wrapping")

    def test_envelope_can_retire_once(self) -> None:
        envelope = self.vault.seal_recovery(self.kek.id, b"passphrase", "test")
        self.vault.retire_envelope(envelope.envelope_id)
        with self.assertRaises(kl.LifecycleError) as raised:
            self.vault.retire_envelope(envelope.envelope_id)
        self.assertEqual(raised.exception.code, "already_retired")

    def test_journal_detects_edit_drop_and_reorder(self) -> None:
        self.vault.protect_artifact("doc-1", "docx", b"body", self.dek.id)
        entries = copy.deepcopy(self.vault.journal.entries)

        edited = copy.deepcopy(entries)
        edited[1]["detail"]["purpose"] = "kek"
        self.assertTrue(kl.Journal("2026-12-15T00:00:00Z").verify(edited))

        dropped = copy.deepcopy(entries)
        del dropped[1]
        self.assertTrue(kl.Journal("2026-12-15T00:00:00Z").verify(dropped))

        reordered = copy.deepcopy(entries)
        reordered[1], reordered[2] = reordered[2], reordered[1]
        self.assertTrue(kl.Journal("2026-12-15T00:00:00Z").verify(reordered))


class EvidenceValidationTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        if not kl.AESGCM:
            raise unittest.SkipTest("the cryptography package is not installed")
        cls.drill = kl.run_drill(CLEAN)
        cls.evidence = copy.deepcopy(cls.drill.evidence)

    def test_complete_record_passes(self) -> None:
        status, detail = kl.validate_evidence(self.evidence, CLEAN, self.drill)
        self.assertEqual(status, kl.PASS, detail)

    def test_wrong_schema_is_gap(self) -> None:
        data = copy.deepcopy(self.evidence)
        data["schema"] = "something-else"
        status, detail = kl.validate_evidence(data, CLEAN)
        self.assertEqual(status, kl.GAP)
        self.assertIn("schema must be", detail)

    def test_non_pass_status_is_fail(self) -> None:
        data = copy.deepcopy(self.evidence)
        data["status"] = "fail"
        status, detail = kl.validate_evidence(data, CLEAN)
        self.assertEqual(status, kl.FAIL)
        self.assertIn("not 'pass'", detail)

    def test_missing_journal_is_gap(self) -> None:
        data = copy.deepcopy(self.evidence)
        del data["journal"]
        status, detail = kl.validate_evidence(data, CLEAN)
        self.assertEqual(status, kl.GAP)
        self.assertIn("journal", detail)

    def test_build_mismatch_is_gap(self) -> None:
        status, detail = kl.validate_evidence(self.evidence, {"revision": "deadbee", "dirty": False})
        self.assertEqual(status, kl.GAP)
        self.assertIn("!= evaluated build", detail)

    def test_dirty_record_is_gap(self) -> None:
        data = copy.deepcopy(self.evidence)
        data["build"]["dirty"] = True
        status, detail = kl.validate_evidence(data, CLEAN)
        self.assertEqual(status, kl.GAP)
        self.assertIn("dirty", detail)

    def test_missing_check_is_gap(self) -> None:
        data = copy.deepcopy(self.evidence)
        del data["checks"][0]
        status, detail = kl.validate_evidence(data, CLEAN)
        self.assertEqual(status, kl.GAP)
        self.assertIn("checks missing", detail)

    def test_failed_check_is_fail(self) -> None:
        data = copy.deepcopy(self.evidence)
        data["checks"][0]["status"] = kl.FAIL
        status, detail = kl.validate_evidence(data, CLEAN)
        self.assertEqual(status, kl.FAIL)
        self.assertIn("is 'FAIL'", detail)

    def test_stale_run_is_gap(self) -> None:
        status, detail = kl.validate_evidence(self.evidence, CLEAN, kl.run_drill(CLEAN))
        self.assertEqual(status, kl.GAP)
        self.assertIn("another drill run", detail)

    def test_edited_operation_breaks_the_chain(self) -> None:
        data = copy.deepcopy(self.evidence)
        data["operations"][2]["detail"]["artifact_id"] = "tampered"
        status, detail = kl.validate_evidence(data, CLEAN)
        self.assertEqual(status, kl.GAP)
        self.assertIn("digest does not match", detail)

    def test_dropped_operation_is_gap(self) -> None:
        data = copy.deepcopy(self.evidence)
        del data["operations"][3]
        status, detail = kl.validate_evidence(data, CLEAN)
        self.assertEqual(status, kl.GAP)
        self.assertIn("journal", detail)

    def test_secret_field_is_gap(self) -> None:
        data = copy.deepcopy(self.evidence)
        data["keys"][0]["material"] = "synthetic-leak"
        status, detail = kl.validate_evidence(data, CLEAN)
        self.assertEqual(status, kl.GAP)
        self.assertIn("'material'", detail)

    def test_public_evidence_ref_is_gap(self) -> None:
        data = copy.deepcopy(self.evidence)
        data["evidence_ref"] = "https://example.invalid/evidence"
        status, detail = kl.validate_evidence(data, CLEAN)
        self.assertEqual(status, kl.GAP)
        self.assertIn("evidence_ref", detail)

    def test_non_object_is_gap(self) -> None:
        status, detail = kl.validate_evidence(["not", "an", "object"], CLEAN)
        self.assertEqual(status, kl.GAP)
        self.assertIn("JSON object", detail)


class ControlValidationTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        if not kl.AESGCM:
            raise unittest.SkipTest("the cryptography package is not installed")
        cls.evidence = kl.run_drill(CLEAN).evidence
        cls.control = control_record(cls.evidence)

    def test_valid_control_passes(self) -> None:
        status, detail = kl.validate_control(self.control, CLEAN, self.evidence)
        self.assertEqual(status, kl.PASS, detail)

    def test_missing_digest_is_gap(self) -> None:
        control = copy.deepcopy(self.control)
        del control["drill_digest"]
        status, detail = kl.validate_control(control, CLEAN, self.evidence)
        self.assertEqual(status, kl.GAP)
        self.assertIn("drill_digest", detail)

    def test_digest_mismatch_is_fail(self) -> None:
        control = copy.deepcopy(self.control)
        control["drill_digest"] = "b" * 64
        status, detail = kl.validate_control(control, CLEAN, self.evidence)
        self.assertEqual(status, kl.FAIL)
        self.assertIn("does not match", detail)

    def test_digest_without_evidence_is_gap(self) -> None:
        status, detail = kl.validate_control(self.control, CLEAN, None)
        self.assertEqual(status, kl.GAP)
        self.assertIn("without a machine transcript", detail)

    def test_public_ref_is_gap(self) -> None:
        control = copy.deepcopy(self.control)
        control["evidence_ref"] = "https://example.invalid/evidence"
        status, detail = kl.validate_control(control, CLEAN, self.evidence)
        self.assertEqual(status, kl.GAP)
        self.assertIn("private:", detail)

    def test_status_not_pass_is_gap(self) -> None:
        control = copy.deepcopy(self.control)
        control["status"] = "limited"
        status, detail = kl.validate_control(control, CLEAN, self.evidence)
        self.assertEqual(status, kl.GAP)
        self.assertIn("status must be pass", detail)

    def test_method_must_name_the_verifier(self) -> None:
        control = copy.deepcopy(self.control)
        control["method"] = "manual review"
        status, detail = kl.validate_control(control, CLEAN, self.evidence)
        self.assertEqual(status, kl.GAP)
        self.assertIn("office_key_lifecycle_3721", detail)

    def test_build_mismatch_is_gap(self) -> None:
        status, detail = kl.validate_control(self.control, {"revision": "deadbee", "dirty": False}, self.evidence)
        self.assertEqual(status, kl.GAP)
        self.assertIn("control build", detail)

    def test_dirty_control_is_gap(self) -> None:
        control = copy.deepcopy(self.control)
        control["build"]["dirty"] = True
        status, detail = kl.validate_control(control, CLEAN, self.evidence)
        self.assertEqual(status, kl.GAP)
        self.assertIn("dirty", detail)


if __name__ == "__main__":
    unittest.main()
