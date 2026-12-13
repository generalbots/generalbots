#!/usr/bin/env python3
"""Statement-aware BASIC scans used by the generated reference (#3569).

Run with ``python3 -m unittest discover -s scripts/tests``.
"""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import basic_statements as bs  # noqa: E402


class UsesStatementTest(unittest.TestCase):
    def test_comment_styles_are_not_statements(self) -> None:
        for source in (
            "' AUDIT LOG \"only a comment\"",
            "REM TRANSFER CONVERSATION",
            "// REQUIRE APPROVAL",
        ):
            self.assertFalse(bs.uses_statement(source, "AUDIT LOG"), source)
            self.assertFalse(bs.uses_statement(source, "TRANSFER CONVERSATION"), source)
            self.assertFalse(bs.uses_statement(source, "REQUIRE APPROVAL"), source)

    def test_quoted_text_is_not_a_statement(self) -> None:
        source = 'TALK "AUDIT LOG and TRANSFER CONVERSATION are not calls"'
        self.assertFalse(bs.uses_statement(source, "AUDIT LOG"))
        self.assertFalse(bs.uses_statement(source, "TRANSFER CONVERSATION"))
        self.assertFalse(bs.uses_statement(
            'TALK "IF ready THEN AUDIT LOG"', "AUDIT LOG"
        ))
        self.assertFalse(bs.uses_statement('BROADCAST "TO BOTS"', "BROADCAST TO BOTS"))

    def test_longer_keyword_names_do_not_match(self) -> None:
        self.assertFalse(bs.uses_statement('AUDIT LOGS "x"', "AUDIT LOG"))
        self.assertFalse(bs.uses_statement("TRANSFER CONVERSATIONS", "TRANSFER CONVERSATION"))

    def test_expression_use_is_not_a_statement(self) -> None:
        for source in (
            "result = AUDIT LOG",
            "TALK str(REQUIRE APPROVAL)",
            "count = CHECK CONSTRAINTS + 1",
        ):
            self.assertFalse(bs.uses_statement(source, "AUDIT LOG"))
            self.assertFalse(bs.uses_statement(source, "REQUIRE APPROVAL"))
            self.assertFalse(bs.uses_statement(source, "CHECK CONSTRAINTS"))

    def test_real_statements_match_case_insensitively(self) -> None:
        self.assertTrue(bs.uses_statement('audit log "user.login"', "AUDIT LOG"))
        self.assertTrue(bs.uses_statement('Transfer Conversation To "billing"',
                                          "TRANSFER CONVERSATION"))

    def test_inline_then_branch_is_a_statement(self) -> None:
        self.assertTrue(bs.uses_statement('IF ready THEN AUDIT LOG "ok"', "AUDIT LOG"))

    def test_single_recipient_transfer_is_not_a_broadcast(self) -> None:
        self.assertFalse(bs.uses_statement("TRANSFER TO HUMAN", "TRANSFER CONVERSATION"))
        self.assertFalse(bs.uses_statement('BROADCAST "msg" TO recipients',
                                           "BROADCAST TO BOTS"))
        self.assertFalse(bs.uses_statement('BROADCAST "msg" TO BOTS_EXTRA',
                                           "BROADCAST TO BOTS"))
        self.assertFalse(bs.uses_statement('BROADCAST "TO BOTS" TO recipients',
                                           "BROADCAST TO BOTS"))

    def test_multi_bot_broadcast_is_detected_on_its_own(self) -> None:
        for source in (
            'BROADCAST "maintenance" TO BOTS',
            'broadcast "maintenance" to bots',
            'IF ready THEN BROADCAST "maintenance" TO BOTS',
            'BROADCAST "maintenance" TO BOTS \' trailing comment',
        ):
            self.assertTrue(bs.uses_statement(source, "BROADCAST TO BOTS"), source)
        self.assertTrue(bs.uses_statement('TRANSFER CONVERSATION TO "billing"',
                                          "TRANSFER CONVERSATION"))
        self.assertFalse(bs.uses_statement('TALK "BROADCAST TO BOTS"',
                                           "BROADCAST TO BOTS"))


class DirectiveTest(unittest.TestCase):
    def test_only_handled_directives_are_listed(self) -> None:
        repo = Path(__file__).resolve().parents[2]
        compiler = repo / "botserver" / "crates" / "botbasic_compiler" / "src"
        directives = bs.parse_directives(compiler, repo)
        names = {entry["name"] for entry in directives}
        self.assertEqual(
            names,
            {"SET SCHEDULE", "ON EVENT", "ON UPDATE OF", "WEBHOOK", "USE WEBSITE"},
        )
        # Help text from `Directive::description` must never leak into the table.
        self.assertNotIn("Agenda execução do script por cron", names)
        self.assertNotIn("ON CHANGE", names)
        for entry in directives:
            self.assertTrue((repo / entry["source"]).is_file(), entry["source"])


if __name__ == "__main__":
    unittest.main()
