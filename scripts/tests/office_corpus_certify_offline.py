#!/usr/bin/env python3
"""Offline regression for scripts/office_corpus_certify.py (#4245).

No server, browser, cargo or live API is used. Verifies the deterministic
dry-run plan schema, sample fixture plan, status honesty (no fake pass, no
blanket certification), live-observation validation/allowances/hashes and
all outcome enums including protected_read_only and failed.

Run: python3 scripts/tests/office_corpus_certify_offline.py
"""

from __future__ import annotations

import copy
import json
import os
import pathlib
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[2]
SCRIPT = ROOT / "scripts" / "office_corpus_certify.py"
FIXTURE = ROOT / "scripts" / "tests" / "fixtures" / "office_corpus_certify"
SAMPLE_MANIFEST = FIXTURE / "manifest.json"
SAMPLE_MATRIX = FIXTURE / "matrix.json"
SAMPLE_OBS = FIXTURE / "observations_sample.json"
STAGES = ["open", "noedit_save", "edit_save", "restart_reopen", "export"]
OUTCOMES = [
    "open_verified",
    "round_trip_verified",
    "protected_read_only",
    "failed",
    "not_run",
]
TMP_BASE = pathlib.Path.home() / ".cache" / "vibe" / "tmp"
BANNED_KEYS = {
    "password",
    "secret",
    "cookie",
    "cookies",
    "authorization",
    "api_key",
    "vault_token",
    "csrf_token",
    "access_token",
    "refresh_token",
}


def run(args, expected=None):
    result = subprocess.run(
        [sys.executable, str(SCRIPT), *args],
        cwd=str(ROOT),
        capture_output=True,
        text=True,
        check=False,
    )
    if expected is not None and result.returncode != expected:
        raise AssertionError(
            f"exit {result.returncode} != {expected} for {args}\n"
            f"stdout={result.stdout[:1200]}\nstderr={result.stderr[:1200]}"
        )
    try:
        report = json.loads(result.stdout)
    except json.JSONDecodeError as error:
        raise AssertionError(
            f"non-JSON stdout for {args}: {error}\n"
            f"status={result.returncode}\nstdout={result.stdout[:1200]}\n"
            f"stderr={result.stderr[:1200]}"
        )
    return result, report


def run_sample(args, expected=None):
    return run(
        [
            "--manifest",
            str(SAMPLE_MANIFEST),
            "--matrix",
            str(SAMPLE_MATRIX),
            *args,
        ],
        expected,
    )


def write_json(path, value):
    path.write_text(json.dumps(value, indent=2) + "\n", encoding="utf-8")


def read_json(path):
    return json.loads(path.read_text(encoding="utf-8"))


def check_plan_document(plan, manifest):
    assert plan["schema_version"] == 1
    assert plan["tool"] == "office-corpus-certify"
    assert plan["kind"] == "product-lifecycle-plan"
    assert plan["mode"] == "dry-run-plan"
    assert plan["deterministic"] is True
    assert plan["ok"] is True
    assert plan["issue"] == 4245
    assert plan["corpus"] == "botsampledocs"
    assert plan["revision"] == manifest["revision"]
    assert plan["plan_only"] is True
    assert plan["live_product_observations"] is False
    assert plan["no_fake_pass"] is True
    assert plan["secrets_embedded"] is False
    assert plan["lifecycle_stages"] == STAGES
    assert plan["outcome_enums"] == OUTCOMES
    assert plan["stage_status_enums"] == [
        "verified",
        "failed",
        "blocked_read_only",
        "not_run",
        "not_applicable",
    ]
    cert = plan["certification"]
    assert cert["per_case_only"] is True
    assert cert["blanket_format_or_percentage_certification"] is False
    assert cert["desktop_office_certified"] is False
    assert cert["native_desktop_reopen"] == "not_run"
    assert cert["claim_scope"] == "plan-only-no-live-execution"
    assert "not run" in cert["statement"].lower()
    assert plan["errors"] == []

    manifest_by_id = {case["id"]: case for case in manifest["cases"]}
    assert [c["id"] for c in plan["cases"]] == [c["id"] for c in manifest["cases"]]
    assert plan["summary"]["cases_total"] == len(plan["cases"])
    assert plan["summary"]["stages_verified"] == 0
    assert plan["summary"]["stages_failed"] == 0
    assert plan["summary"]["blanket_certification"] is False
    assert plan["summary"]["desktop_office_certified"] is False
    assert plan["summary"]["outcomes"]["not_run"] == len(plan["cases"])
    for name in OUTCOMES:
        assert name in plan["summary"]["outcomes"]
        if name != "not_run":
            assert plan["summary"]["outcomes"][name] == 0

    expected_not_applicable = 0
    for case in plan["cases"]:
        assert case["outcome"] == "not_run"
        assert case["certification"]["blanket_certification"] is False
        assert case["certification"]["desktop_office_certified"] is False
        assert case["certification"]["product_round_trip_verified"] is False
        assert case["source"]["immutable"] is True
        assert case["source"]["sha256"] == manifest_by_id[case["id"]]["source"]["sha256"]
        assert case["hashes"]["pristine_sha256"] == case["source"]["sha256"]
        assert case["hashes"]["open_sha256"] is None
        assert case["hashes"]["pristine_unchanged"] is None
        assert case["diff"]["noedit_allowed_deltas"] == []
        assert case["diff"]["noedit_observed_deltas"] is None
        assert case["diff"]["noedit_allowance_ok"] is None
        assert case["diff"]["edit_allowed_deltas"] == (
            manifest_by_id[case["id"]]["edit"]["allowed_deltas"]
        )
        assert [stage["name"] for stage in case["stages"]] == STAGES
        for stage in case["stages"]:
            assert stage["status"] in ("not_run", "not_applicable")
            assert stage["status"] != "failed"
            contract = stage["contract"]
            assert contract["case_id"] == case["id"]
            assert "browser_cdp" in contract and "acceptance" in contract
            assert "api_requests" in contract
            assert "evidence_required" in contract
            evidence = stage["evidence"]
            assert "allowed_deltas" in evidence
            assert "allowance_ok" in evidence
            assert "observed_deltas" in evidence
            assert "pristine_unchanged" in evidence
            if stage["name"] == "edit_save" and not manifest_by_id[case["id"]]["edit"]["applied"]:
                assert stage["status"] == "not_applicable"
                assert stage["applicable"] is False
                expected_not_applicable += 1
            else:
                assert stage["status"] == "not_run"
                assert stage["applicable"] is True
        # No verification claim may leak into the dry-run plan.
        assert '"status": "verified"' not in json.dumps(case["stages"])
    assert plan["summary"]["stages_not_applicable"] == expected_not_applicable

    encoded = json.dumps(plan)
    assert "Bearer " not in encoded
    assert "password" not in encoded.lower()
    assert "vault_token" not in encoded.lower()
    assert str(ROOT) not in encoded, "plan must not embed absolute workspace paths"

    def walk_keys(value):
        if isinstance(value, dict):
            for key, child in value.items():
                assert key.lower() not in BANNED_KEYS, f"banned secret-like key {key}"
                walk_keys(child)
        elif isinstance(value, list):
            for child in value:
                walk_keys(child)

    walk_keys(plan)


def full_verified_observations(plan):
    cases = []
    for case in plan["cases"]:
        source_sha = case["source"]["sha256"]
        allowed = (
            list(case["edit"]["allowed_deltas"]) if case["edit"]["applied"] else []
        )
        edited_ref = case["reference"].get("edited_output_sha256")
        edited_sha = (
            edited_ref
            if isinstance(edited_ref, str) and len(edited_ref) == 64
            else source_sha
        )
        stages = {}
        for stage in case["stages"]:
            name = stage["name"]
            if name == "edit_save" and not case["edit"]["applied"]:
                stages[name] = {"status": "not_applicable"}
                continue
            if name in ("open", "noedit_save"):
                inp, out, deltas = source_sha, source_sha, []
            elif name == "edit_save":
                inp, out, deltas = source_sha, edited_sha, allowed
            else:
                inp, out, deltas = edited_sha, edited_sha, allowed
            evidence = {
                "http_status": 200,
                "input_sha256": inp,
                "output_sha256": out,
                "observed_deltas": deltas,
                "allowance_ok": True,
                "pristine_unchanged": True,
            }
            if name == "open":
                evidence["product_id"] = "product-" + case["id"].lower()
            if name == "restart_reopen":
                evidence["persisted_matches_edit"] = True
            if name == "export":
                evidence["format"] = case["format"]
                evidence["degraded"] = False
                evidence["refused"] = False
            stages[name] = {"status": "verified", "evidence": evidence}
        cases.append(
            {
                "id": case["id"],
                "pristine_after_sha256": source_sha,
                "stages": stages,
            }
        )
    return {
        "schema_version": 1,
        "kind": "product-lifecycle-observations",
        "issue": 4245,
        "corpus": "botsampledocs",
        "revision": plan["revision"],
        "driver": {"kind": "offline-contract-test", "build_commit": "0" * 40},
        "cases": cases,
    }


def main():
    TMP_BASE.mkdir(parents=True, exist_ok=True)
    tmp = pathlib.Path(
        tempfile.mkdtemp(prefix="office-certify-", dir=str(TMP_BASE))
    )
    try:
        # 1. Sample fixture plan: schema, statuses, allowances, determinism.
        sample_manifest = read_json(SAMPLE_MANIFEST)
        _, sample_plan = run_sample([], expected=0)
        check_plan_document(sample_plan, sample_manifest)
        assert len(sample_plan["cases"]) == 4
        assert sample_plan["summary"]["stages_not_applicable"] == 1
        assert sample_plan["summary"]["combined_cases_total"] == 3
        assert sample_plan["summary"]["starter_controls_total"] == 1
        _, sample_plan_again = run_sample(["--dry-run"], expected=0)
        assert sample_plan == sample_plan_again, "sample fixture plan must be deterministic"

        # 2. Real botsampledocs plan maps every manifest case and keeps all not_run.
        manifest = read_json(ROOT / "botsampledocs" / "manifest.json")
        matrix = read_json(ROOT / "botsampledocs" / "matrix.json")
        _, real_plan = run([], expected=0)
        check_plan_document(real_plan, manifest)
        assert len(real_plan["cases"]) == len(manifest["cases"])
        matrix_by_id = {row["id"]: row for row in matrix["cases"]}
        for case in real_plan["cases"]:
            row = matrix_by_id[case["id"]]
            assert case["reference"]["result_report"] == row["result_report"]
            assert case["reference"]["input_sha256"] == row["input_sha256"]
            assert case["reference"]["unmodified_output_sha256"] == row["unmodified_output_sha256"]
            assert case["reference"]["edited_output_sha256"] == row["edited_output_sha256"]
        _, real_plan_again = run(["--dry-run"], expected=0)
        assert real_plan == real_plan_again, "real corpus plan must be deterministic"

        # 3. --out writes exactly the emitted JSON.
        out_path = tmp / "plan.json"
        _, out_plan = run_sample(["--out", str(out_path)], expected=0)
        assert read_json(out_path) == out_plan

        # 4. Sample observations exercise all honest outcome enums.
        _, sample_report = run_sample(
            ["--observations", str(SAMPLE_OBS)], expected=0
        )
        assert sample_report["ok"] is True
        assert sample_report["errors"] == []
        assert sample_report["kind"] == "product-lifecycle-certification-report"
        assert sample_report["mode"] == "observed"
        assert sample_report["live_product_observations"] is True
        outcomes = {case["id"]: case["outcome"] for case in sample_report["cases"]}
        assert outcomes == {
            "SAMPLE-DOCX-AGREEMENT": "round_trip_verified",
            "SAMPLE-XLSX-CLOSE": "protected_read_only",
            "SAMPLE-PPTX-BOARD": "failed",
            "SAMPLE-DOCX-STARTER": "not_run",
        }
        assert sample_report["summary"]["outcomes"] == {
            "open_verified": 0,
            "round_trip_verified": 1,
            "protected_read_only": 1,
            "failed": 1,
            "not_run": 1,
        }
        assert sample_report["certification"]["blanket_format_or_percentage_certification"] is False
        assert sample_report["certification"]["desktop_office_certified"] is False
        by_id = {case["id"]: case for case in sample_report["cases"]}
        assert by_id["SAMPLE-XLSX-CLOSE"]["certification"]["product_round_trip_verified"] is False
        assert by_id["SAMPLE-XLSX-CLOSE"]["hashes"]["pristine_unchanged"] is True
        assert by_id["SAMPLE-PPTX-BOARD"]["certification"]["product_round_trip_verified"] is False
        assert by_id["SAMPLE-DOCX-AGREEMENT"]["stages"][2]["evidence"]["allowance_ok"] is True
        # --require-all-round-trip rejects partial sample outcomes with exit 3.
        _, gate_report = run_sample(
            ["--observations", str(SAMPLE_OBS), "--require-all-round-trip"],
            expected=3,
        )
        assert gate_report["ok"] is True

        # 5. Full synthetic live observations for the real corpus pass only
        # per-case; blanket/desktop certification stays false.
        full_obs = full_verified_observations(real_plan)
        full_path = tmp / "full_observations.json"
        write_json(full_path, full_obs)
        _, full_report = run(["--observations", str(full_path)], expected=0)
        assert full_report["ok"] is True
        assert full_report["summary"]["outcomes"]["round_trip_verified"] == len(
            full_report["cases"]
        )
        assert full_report["summary"]["stages_verified"] > 0
        assert full_report["certification"]["blanket_format_or_percentage_certification"] is False
        assert full_report["certification"]["desktop_office_certified"] is False
        assert full_report["certification"]["native_desktop_reopen"] == "not_run"
        for case in full_report["cases"]:
            assert case["outcome"] == "round_trip_verified"
            assert case["certification"]["blanket_certification"] is False
            assert case["certification"]["desktop_office_certified"] is False
        run(
            ["--observations", str(full_path), "--require-all-round-trip"],
            expected=0,
        )

        # 6. Tamper/status-honesty cases must fail closed or stay honest.
        base = read_json(SAMPLE_OBS)

        def tampered(name, mutate, expected_exit=1):
            doc = copy.deepcopy(base)
            mutate(doc)
            path = tmp / (name + ".json")
            write_json(path, doc)
            result, report = run_sample(
                ["--observations", str(path)], expected=expected_exit
            )
            return result, report

        # 6a. Fake verified stage with missing evidence.
        def fake_open(doc):
            del doc["cases"][0]["stages"]["open"]["evidence"]["output_sha256"]

        _, report = tampered("missing_evidence", fake_open)
        assert report["ok"] is False
        assert report["cases"][0]["outcome"] == "failed"
        assert any("missing evidence" in line for line in report["errors"])
        assert report["summary"]["outcomes"]["round_trip_verified"] == 0

        # 6b. No-edit save with a semantic delta must not pass.
        def noedit_delta(doc):
            doc["cases"][0]["stages"]["noedit_save"]["evidence"]["observed_deltas"] = [
                {
                    "kind": "text_token_replacement",
                    "part": "word/document.xml",
                    "from": "A",
                    "to": "B",
                    "count": 1,
                }
            ]

        _, report = tampered("noedit_delta", noedit_delta)
        assert report["ok"] is False
        assert report["cases"][0]["outcome"] == "failed"
        assert any("observed_deltas exceed manifest" in line for line in report["errors"])

        # 6c. Edit delta outside the manifest allowance must fail.
        def bad_edit(doc):
            doc["cases"][0]["stages"]["edit_save"]["evidence"]["observed_deltas"][0][
                "to"
            ] = "TERM-99"

        _, report = tampered("bad_edit_delta", bad_edit)
        assert report["ok"] is False
        assert report["cases"][0]["outcome"] == "failed"
        assert any("observed_deltas exceed manifest" in line for line in report["errors"])

        # 6d. Pristine source mutation fails the case.
        def mutate_pristine(doc):
            doc["cases"][0]["pristine_after_sha256"] = "d" * 64

        _, report = tampered("pristine_mutated", mutate_pristine)
        assert report["ok"] is False
        assert report["cases"][0]["outcome"] == "failed"
        assert report["cases"][0]["hashes"]["pristine_unchanged"] is False

        # 6e. Missing export stage is open_verified, never round_trip_verified.
        def drop_export(doc):
            del doc["cases"][0]["stages"]["export"]

        _, report = tampered("missing_export", drop_export, expected_exit=0)
        assert report["ok"] is True
        assert report["cases"][0]["outcome"] == "open_verified"
        assert report["cases"][0]["certification"]["product_round_trip_verified"] is False

        # 6f. Unknown evidence key carrying a secret is rejected and not echoed.
        def secret_evidence(doc):
            doc["cases"][0]["stages"]["open"]["evidence"][
                "authorization"
            ] = "Bearer supersecret-value-123"

        result, report = tampered("secret_evidence", secret_evidence)
        assert report["ok"] is False
        assert any("unknown evidence keys" in line for line in report["errors"])
        assert "supersecret-value-123" not in json.dumps(report)

        # 6g. Blanket certification injection is rejected.
        def blanket_injection(doc):
            doc["certification"] = {
                "per_case_only": False,
                "blanket_format_or_percentage_certification": True,
            }

        _, report = tampered("blanket_injection", blanket_injection)
        assert report["ok"] is False
        assert any("unknown top-level keys" in line for line in report["errors"])
        assert report["certification"]["blanket_format_or_percentage_certification"] is False

        # 6h. Revision mismatch and unknown case id fail closed.
        def wrong_revision(doc):
            doc["revision"] = "2099-99-99.9"

        _, report = tampered("wrong_revision", wrong_revision)
        assert report["ok"] is False
        assert any("revision must match" in line for line in report["errors"])

        def unknown_case(doc):
            doc["cases"].append(
                {"id": "SAMPLE-UNKNOWN", "pristine_after_sha256": "e" * 64, "stages": {}}
            )

        _, report = tampered("unknown_case", unknown_case)
        assert report["ok"] is False
        assert any("unknown case id SAMPLE-UNKNOWN" in line for line in report["errors"])

        # 6i. Broken blocked_read_only evidence cannot become protected_read_only.
        def bad_blocked(doc):
            del doc["cases"][1]["stages"]["noedit_save"]["evidence"][
                "original_preserved"
            ]

        _, report = tampered("bad_blocked", bad_blocked)
        assert report["ok"] is False
        assert report["cases"][1]["outcome"] == "failed"

        # 6j. Failed stage needs a failure kind; degraded export cannot pass.
        def failed_no_kind(doc):
            doc["cases"][2]["stages"]["edit_save"]["evidence"] = {"http_status": 500}

        _, report = tampered("failed_no_kind", failed_no_kind)
        assert report["ok"] is False
        assert report["cases"][2]["outcome"] == "failed"

        def degraded_export(doc):
            doc["cases"][0]["stages"]["export"]["evidence"]["degraded"] = True

        _, report = tampered("degraded_export", degraded_export)
        assert report["ok"] is False
        assert report["cases"][0]["outcome"] == "failed"

        # 6k. Non-applicable starter edit stage cannot claim verification.
        def starter_edit_verified(doc):
            doc["cases"].append(
                {
                    "id": "SAMPLE-DOCX-STARTER",
                    "pristine_after_sha256": "6e407c5b8c351b56435e14a76d75cb247f82a9ab00ced086143df5e5cf9df328",
                    "stages": {
                        "edit_save": {
                            "status": "verified",
                            "evidence": {
                                "http_status": 200,
                                "input_sha256": "6e407c5b8c351b56435e14a76d75cb247f82a9ab00ced086143df5e5cf9df328",
                                "output_sha256": "6e407c5b8c351b56435e14a76d75cb247f82a9ab00ced086143df5e5cf9df328",
                                "observed_deltas": [],
                                "allowance_ok": True,
                                "pristine_unchanged": True,
                            },
                        }
                    },
                }
            )

        _, report = tampered("starter_edit_verified", starter_edit_verified)
        assert report["ok"] is False
        starter = next(c for c in report["cases"] if c["id"] == "SAMPLE-DOCX-STARTER")
        assert starter["outcome"] == "failed"

        print(
            "PASS office_corpus_certify_offline "
            "(sample plan + real plan + observations + 14 honesty/tamper cases)"
        )
    finally:
        if tmp.exists():
            for entry in sorted(tmp.rglob("*"), reverse=True):
                if entry.is_file():
                    entry.unlink()
                elif entry.is_dir():
                    entry.rmdir()
            tmp.rmdir()


if __name__ == "__main__":
    main()
