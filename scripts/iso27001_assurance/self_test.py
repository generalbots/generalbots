"""Self-test for the ISO 27001 assurance gate."""

from __future__ import annotations

import copy
import json
import tempfile
from datetime import date
from pathlib import Path

from .index_rules import CLAIM_AREAS
from .publication_rules import COMPLIANCE, EDITIONS, PRODUCTION, SOC2

DEFAULT_INDEX = Path("security/assurance/evidence-index.example.json")


def _entry(area: str, operating: bool = False, period: dict | None = None) -> dict:
    if period is None:
        period = (
            {"start": "2026-10-01", "end": "2026-12-31"}
            if operating
            else {"start": "2026-07-01", "end": "2026-09-30"}
        )
    return {
        "id": f"{area}-2026Q3",
        "scope": "repository:test",
        "claim_area": area,
        "control": f"{area} control",
        "period": dict(period),
        "owner_role": "Security lead",
        "test_method": "automated_test",
        "revision": "abcdef123",
        "result": "pass",
        "next_review": "2027-01-15",
        "restricted_artifact_ref": f"restricted://assurance/{area}",
        "states": {
            "documented": True,
            "implemented": True,
            "independently_tested": True,
            "operating_over_time": operating,
            "expired": False,
            "unverified": not operating,
        },
        "claims": {
            "code_reference": "botserver/src/lib.rs",
            "ci_result": "unit-tests pass",
            "approved_process": "policy",
            "operating_record": {
                "state": "operating_over_time" if operating else "unverified",
                "reference": f"restricted://assurance/{area}",
                "period": dict(period),
            },
        },
    }


def _documents(compliance_extra: str = "") -> dict:
    compliance = f"""# Compliance
### Assurance states
Documented Implemented Independently tested Operating over time Expired Unverified
An expired artifact or a skipped test never satisfies operating evidence.
## Sampled claims (redacted)
| Claim | code reference | CI result | approved process | operating record |
| Access control | a | b | c | d |
| Release signing | a | b | c | d |
| Backups | a | b | c | d |
| Monitoring | a | b | c | d |
## Redacted assurance summary
Owner role: Security lead. Review period: 2026-07-01..2026-09-30. Next review: 2027-01-15.
restricted://assurance/AC not an ISO 27001 certification, not a SOC 2 examination result, not production readiness.
**Last Updated**: 2026-12-13
**Next Review**: 2027-06-13
{compliance_extra}"""
    production = """# Production
Evidence class: independently tested, point-in-time
not an operating-over-time record
Assessment date: 2026-11-06
Owner role: Security lead. Review period: 2026-11-06. Next review: 2027-05-06.
Restricted evidence reference: restricted://assurance/production
does not establish ISO 27001 certification
does not establish a SOC 2 examination result
does not establish production readiness
"""
    soc2 = """# SOC 2
Assessment state: no assessment
The JSON is an illustrative response shape, not an attestation.
It does not establish ISO 27001 certification. It does not establish production readiness either.
This is not a certification.
"""
    return {
        COMPLIANCE: compliance,
        PRODUCTION: production,
        SOC2: soc2,
        EDITIONS / "ops/content.en.p09.json": json.dumps(
            {"09-security/compliance-audit": "ISO 27001 frameworks are not certifications."}
        ),
    }


def _tree(base: Path, docs: dict, index: dict) -> Path:
    for rel, text in docs.items():
        path = base / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
    index_path = base / DEFAULT_INDEX
    index_path.parent.mkdir(parents=True, exist_ok=True)
    index_path.write_text(json.dumps(index), encoding="utf-8")
    return index_path


def run_self_test(run) -> int:
    today = date(2026, 12, 13)
    checks = 0
    failures: list[str] = []

    def expect(name: str, condition: bool) -> None:
        nonlocal checks
        checks += 1
        if not condition:
            failures.append(name)

    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        good = {
            "schema": "generalbots.assurance.evidence-index/1.0",
            "classification": "restricted",
            "as_of": "2026-12-13",
            "entries": [_entry(area) for area in CLAIM_AREAS],
        }
        index = _tree(root, _documents(), good)
        good_errors = run(root, index, today)
        if good_errors:
            print("self-test fixture errors: " + "; ".join(good_errors))
        expect("good tree passes", good_errors == [])

        operating = copy.deepcopy(good)
        operating["entries"][0] = _entry("access_control", operating=True)
        operating_path = root / "operating.json"
        operating_path.write_text(json.dumps(operating), encoding="utf-8")
        expect("current operating evidence passes", run(root, operating_path, today) == [])

        period_cases = {
            "valid": ({"start": "2026-10-01", "end": "2026-12-31"}, None),
            "starts today": ({"start": "2026-12-13", "end": "2026-12-31"}, None),
            "ends today": ({"start": "2026-11-01", "end": "2026-12-13"}, None),
            "expired": ({"start": "2026-07-01", "end": "2026-09-30"}, "expired"),
            "future": ({"start": "2027-01-01", "end": "2027-01-10"}, "future"),
            "inverted": ({"start": "2026-12-31", "end": "2026-10-01"}, "inverted"),
        }
        for name, (period, reason) in period_cases.items():
            case = copy.deepcopy(operating)
            case["entries"][0] = _entry("access_control", operating=True, period=period)
            case_path = root / f"period-{name.replace(' ', '-')}.json"
            case_path.write_text(json.dumps(case), encoding="utf-8")
            case_errors = run(root, case_path, today)
            if reason is None:
                expect(f"{name} operating period passes", case_errors == [])
            else:
                expect(
                    f"{name} operating period fails with explicit reason",
                    any(reason in error for error in case_errors),
                )

        expired = copy.deepcopy(operating)
        expired["entries"][0]["states"]["expired"] = True
        expired_path = root / "expired.json"
        expired_path.write_text(json.dumps(expired), encoding="utf-8")
        expect(
            "expired artifact cannot be operating",
            any("expired artifact" in error for error in run(root, expired_path, today)),
        )

        skipped = copy.deepcopy(operating)
        skipped["entries"][0]["test_method"] = "skipped"
        skipped_path = root / "skipped.json"
        skipped_path.write_text(json.dumps(skipped), encoding="utf-8")
        expect(
            "skipped test cannot be operating",
            any("skipped test" in error for error in run(root, skipped_path, today)),
        )

        missing = copy.deepcopy(good)
        del missing["entries"][0]["owner_role"]
        missing_path = root / "missing.json"
        missing_path.write_text(json.dumps(missing), encoding="utf-8")
        expect("missing owner role fails", run(root, missing_path, today) != [])

        uncovered = copy.deepcopy(good)
        uncovered["entries"] = uncovered["entries"][:3]
        uncovered_path = root / "uncovered.json"
        uncovered_path.write_text(json.dumps(uncovered), encoding="utf-8")
        expect("missing sampled claim fails", run(root, uncovered_path, today) != [])

        bad_docs = _documents(compliance_extra="ISO 27001 certified.")
        bad_index = _tree(root / "bad-doc", bad_docs, good)
        expect("positive certification claim fails", run(root / "bad-doc", bad_index, today) != [])

        stale_docs = _documents()
        stale_docs[COMPLIANCE] = stale_docs[COMPLIANCE].replace(
            "**Next Review**: 2027-06-13", "**Next Review**: 2026-01-01"
        )
        stale_index = _tree(root / "stale", stale_docs, good)
        expect("expired document review fails", run(root / "stale", stale_index, today) != [])

        refreshed_docs = _documents()
        refreshed_docs[PRODUCTION] = (
            refreshed_docs[PRODUCTION]
            .replace("Assessment date: 2026-11-06", "Assessment date: 2026-12-01")
            .replace("Next review: 2027-05-06", "Next review: 2027-06-01")
        )
        refreshed_index = _tree(root / "refreshed", refreshed_docs, good)
        expect(
            "refreshed assessment date passes",
            run(root / "refreshed", refreshed_index, today) == [],
        )

        invalid_date_docs = _documents()
        invalid_date_docs[PRODUCTION] = invalid_date_docs[PRODUCTION].replace(
            "Assessment date: 2026-11-06", "Assessment date: 2027-02-30"
        )
        invalid_date_index = _tree(root / "invalid-date", invalid_date_docs, good)
        expect(
            "invalid calendar date fails with explicit reason",
            any(
                "not a real ISO date" in error
                for error in run(root / "invalid-date", invalid_date_index, today)
            ),
        )

        for name, check_day in (
            ("exact production review due date", date(2027, 5, 6)),
            ("production review day after due date", date(2027, 5, 7)),
        ):
            overdue_docs = _documents()
            overdue_root = root / f"overdue-{check_day.isoformat()}"
            overdue_index = _tree(overdue_root, overdue_docs, good)
            expect(
                f"{name} fails",
                any(
                    "Next review is expired" in error
                    for error in run(overdue_root, overdue_index, check_day)
                ),
            )

        bad_edition = _documents()
        bad_edition[EDITIONS / "ops/content.en.p09.json"] = json.dumps(
            {"09-security/compliance-audit": "SOC 2 compliant."}
        )
        edition_index = _tree(root / "edition", bad_edition, good)
        expect(
            "edition claim without disclaimer fails",
            run(root / "edition", edition_index, today) != [],
        )

    if failures:
        print(f"check_iso27001_assurance self-test: FAIL ({len(failures)}/{checks})")
        for failure in failures:
            print(f"  - {failure}")
        return 1
    print(f"check_iso27001_assurance self-test: PASS ({checks}/{checks})")
    return 0
