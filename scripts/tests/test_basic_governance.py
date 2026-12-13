#!/usr/bin/env python3
"""Offline dispatch tests for the BASIC governance phrases (#3567).

Run directly (``python3 scripts/tests/test_basic_governance.py``) or with
``python3 -m unittest discover -s scripts/tests``. No network, no cargo, no
server: the policy is synthetic and the recorder is in memory.
"""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))

import basic_governance as bg  # noqa: E402


class GovernanceDiagnosticTest(unittest.TestCase):
    def test_every_governance_phrase_is_refused(self) -> None:
        for phrase in bg.GOVERNANCE_PHRASES:
            diagnostic = bg.diagnose(f'{phrase} "x"')
            self.assertIsNotNone(diagnostic, phrase)
            self.assertEqual(diagnostic.code, "E-BAS-0002")
            self.assertEqual(diagnostic.phrase, phrase)
            self.assertIn("not a registered BASIC statement", diagnostic.message())
            self.assertTrue(diagnostic.reason.strip(), phrase)

    def test_compiler_table_carries_a_reason_for_each_phrase(self) -> None:
        reasons = bg.compiler_statements()
        for phrase in bg.GOVERNANCE_PHRASES:
            self.assertIn(phrase, reasons)
            self.assertGreater(len(reasons[phrase]), 20, phrase)

    def test_diagnostic_reports_the_offending_line(self) -> None:
        diagnostic = bg.diagnose('TALK "hello"\n\nAUDIT LOG "done"')
        self.assertIsNotNone(diagnostic)
        self.assertEqual(diagnostic.line, 3)
        self.assertTrue(diagnostic.message().startswith("line 3:"), diagnostic.message())

    def test_inline_then_branch_is_still_a_statement(self) -> None:
        diagnostic = bg.diagnose('IF ready THEN AUDIT LOG "approved"')
        self.assertIsNotNone(diagnostic)
        self.assertEqual(diagnostic.phrase, "AUDIT LOG")

    def test_comments_and_quoted_text_are_not_statements(self) -> None:
        for source in (
            "' AUDIT LOG is only a comment",
            "REM REQUIRE APPROVAL is only a comment",
            "// SIMULATE IMPACT is only a comment",
            'TALK "AUDIT LOG"',
            'TALK "SIMULATE IMPACT"',
            "result = CHECK CONSTRAINTS",
            'message = "REQUIRE APPROVAL"',
        ):
            self.assertIsNone(bg.diagnose(source), source)

    def test_longer_names_do_not_match(self) -> None:
        self.assertIsNone(bg.diagnose('AUDIT LOGS "x"'))
        self.assertIsNone(bg.diagnose("count = CHECK CONSTRAINTS + 1"))


class ApprovalGuardTest(unittest.TestCase):
    def test_executable_guard_is_detected(self) -> None:
        source = (
            "IF approval_is_approved(transfer_request) THEN\n"
            '    CALL "transfer"\n'
            "END IF"
        )
        self.assertEqual(bg.approval_guards(source), {"transfer_request"})

    def test_a_comment_is_not_an_approval(self) -> None:
        source = (
            "' REQUIRE APPROVAL\n"
            "' IF approval_is_approved(transfer_request) THEN\n"
            'CALL "transfer"'
        )
        self.assertEqual(bg.approval_guards(source), set())

    def test_a_string_literal_is_not_an_approval(self) -> None:
        source = 'TALK "IF approval_is_approved(transfer_request) THEN"'
        self.assertEqual(bg.approval_guards(source), set())


class DispatchTest(unittest.TestCase):
    def setUp(self) -> None:
        self.recorder = bg.EventRecorder()
        self.policy = bg.GovernancePolicy(
            approvals={"transfer_request": bg.approval_map("approved", "approve")},
            constraints={"limits": "ok"},
        )

    def test_unsupported_phrase_refuses_before_any_event(self) -> None:
        result = bg.dispatch(
            'AUDIT LOG "transfer.done"\nIF approval_is_approved(transfer_request) THEN',
            [bg.Action("transfer", "wire", approval="transfer_request")],
            self.policy,
            self.recorder,
        )
        self.assertIsNotNone(result.diagnostic)
        self.assertEqual(result.outcome, bg.Outcome())
        self.assertEqual(self.recorder.events, [])

    def test_approved_action_executes_and_audits_once(self) -> None:
        outcome = bg.run(
            [bg.Action("transfer", "wire", approval="transfer_request")],
            self.policy,
            self.recorder,
        )
        self.assertEqual(outcome.executed, ("transfer",))
        self.assertEqual([event.kind for event in self.recorder.events],
                         ["executed", "audit"])

    def test_refusal_cancellation_failure_and_timeout_stop_dependent_work(self) -> None:
        for status in ("pending", "rejected", "cancelled", "timedout", "error"):
            recorder = bg.EventRecorder()
            policy = bg.GovernancePolicy(
                approvals={"transfer_request": bg.approval_map(status)}
            )
            outcome = bg.run(
                [
                    bg.Action("transfer", "wire", approval="transfer_request"),
                    bg.Action("notify", "notify", depends_on=("transfer",)),
                ],
                policy,
                recorder,
            )
            self.assertEqual(outcome.executed, (), status)
            self.assertEqual(len(outcome.refused), 1, status)
            self.assertEqual(len(outcome.blocked), 1, status)
            self.assertEqual(recorder.events, [], status)

    def test_constraint_denial_stops_dependent_work(self) -> None:
        policy = bg.GovernancePolicy(constraints={"limits": "denied"})
        outcome = bg.run(
            [
                bg.Action("transfer", "wire", constraint="limits"),
                bg.Action("notify", "notify", depends_on=("transfer",)),
            ],
            policy,
            self.recorder,
        )
        self.assertEqual(outcome.executed, ())
        self.assertEqual(outcome.refused, (("transfer", "constraint denied"),))
        self.assertEqual(len(outcome.blocked), 1)
        self.assertEqual(self.recorder.events, [])

    def test_preview_is_separate_from_execution(self) -> None:
        outcome = bg.run(
            [
                bg.Action("impact", "simulate", preview=True),
                bg.Action("transfer", "wire", depends_on=("impact",)),
            ],
            self.policy,
            self.recorder,
        )
        self.assertEqual(outcome.previewed, ("impact",))
        self.assertEqual(outcome.executed, ())
        self.assertEqual(len(outcome.blocked), 1)
        self.assertEqual([(event.action_id, event.kind) for event in self.recorder.events],
                         [("impact", "preview")])
        self.assertEqual(self.recorder.of("audit"), [])

    def test_retrying_an_action_does_not_duplicate_the_audit_record(self) -> None:
        action = bg.Action("transfer", "wire", approval="transfer_request")
        self.assertTrue(bg.execute(action, self.recorder))
        self.assertFalse(bg.execute(action, self.recorder))
        self.assertEqual(len(self.recorder.of("executed")), 1)
        self.assertEqual(len(self.recorder.of("audit")), 1)


class RegisteredApprovalFunctionsTest(unittest.TestCase):
    def test_registered_names_exist_in_the_rust_source(self) -> None:
        source = (
            bg.REPO
            / "botserver"
            / "crates"
            / "botbasic_ai"
            / "src"
            / "keywords"
            / "human_approval"
            / "to_dynamic.rs"
        ).read_text(encoding="utf-8")
        for name in (
            "approval_is_approved",
            "approval_is_rejected",
            "approval_is_pending",
            "approval_is_timed_out",
            "approval_decision",
        ):
            self.assertIn(f'register_fn("{name}"', source, name)

    def test_predicates_match_the_registered_status_strings(self) -> None:
        approved = bg.approval_map("approved", "approve")
        self.assertTrue(bg.approval_is_approved(approved))
        self.assertFalse(bg.approval_is_rejected(approved))
        self.assertFalse(bg.approval_is_pending(approved))
        self.assertFalse(bg.approval_is_timed_out(approved))
        self.assertEqual(bg.approval_decision(approved), "approve")
        self.assertTrue(bg.approval_is_rejected(bg.approval_map("rejected")))
        self.assertTrue(bg.approval_is_pending(bg.approval_map("pending")))
        self.assertTrue(bg.approval_is_timed_out(bg.approval_map("timedout")))
        self.assertEqual(bg.approval_decision(bg.approval_map("pending")), "pending")


if __name__ == "__main__":
    unittest.main()
