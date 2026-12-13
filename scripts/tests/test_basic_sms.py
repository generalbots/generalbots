#!/usr/bin/env python3
"""Offline checks for the SMS surface classification (#3561).

Run with ``python3 -m unittest discover -s scripts/tests``.
"""

from __future__ import annotations

import re
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import basic_sms  # noqa: E402

REPO = Path(__file__).resolve().parents[2]


class ClassificationTest(unittest.TestCase):
    def test_bare_sms_is_a_statement(self) -> None:
        result = basic_sms.inspect('SMS phone, message\n')
        self.assertEqual(result["bare"], [(1, "SMS phone, message")])
        result = basic_sms.inspect('IF ready THEN SMS phone, message\n')
        self.assertEqual(len(result["bare"]), 1)

    def test_send_forms_are_not_bare(self) -> None:
        for source in (
            "SEND SMS phone, message\n",
            "SEND_SMS phone, message\n",
            "result = SEND SMS phone, message\n",
        ):
            result = basic_sms.inspect(source)
            self.assertFalse(result["bare"], source)
            self.assertEqual(len(result["send"]), 1, source)

    def test_comments_and_literals_are_ignored(self) -> None:
        for source in (
            "' SEND SMS phone, message\n",
            "REM SMS phone, message\n",
            'TALK "SEND SMS phone, message"\n',
            'msg = "SMS phone, message"\n',
        ):
            result = basic_sms.inspect(source)
            self.assertFalse(result["bare"], source)
            self.assertFalse(result["send"], source)
            self.assertTrue(result["ignored"], source)

    def test_identifiers_are_not_keywords(self) -> None:
        for source in ("WITH sms\n", 'SAVE "sms_log.csv", sms\n', "SMS_LOG = 1\n"):
            result = basic_sms.inspect(source)
            self.assertFalse(result["bare"], source)
            self.assertFalse(result["send"], source)

    def test_sms_inside_a_longer_keyword_is_not_bare(self) -> None:
        result = basic_sms.inspect("SEND_SMS_LOG phone, message\n")
        self.assertFalse(result["bare"])
        self.assertFalse(result["send"])


class ArityTest(unittest.TestCase):
    def test_registered_arities_are_counted(self) -> None:
        for source, expected in (
            ("SEND SMS phone, message\n", 2),
            ("SEND SMS phone, message, priority\n", 3),
            ("SEND SMS phone, message, provider, priority\n", 4),
            ('SEND SMS "+15551234567", "hi, there"\n', 2),
            ("SEND SMS phone\n", 1),
            ("SEND SMS phone,\n", -1),
            ("SEND SMS a, b, c, d, e\n", 5),
        ):
            result = basic_sms.inspect(source)
            self.assertEqual(result["send"][0][2], expected, source)

    def test_message_commas_stay_inside_the_literal(self) -> None:
        # The compiler masks the string content, so both calls are two arguments.
        result = basic_sms.inspect('SEND SMS "+1555", "a, b, c"\n')
        self.assertEqual(result["send"][0][2], 2)


class SurfaceTest(unittest.TestCase):
    def test_catalog_and_rewrite_agree(self) -> None:
        self.assertEqual(basic_sms.audit(repo=REPO), [])

    def test_bare_sms_has_an_explicit_alternative(self) -> None:
        inv = basic_sms.build_inventory()
        unavailable = {basic_sms.normalize(e["name"]): e for e in inv["unavailable"]}
        self.assertIn("SMS", unavailable)
        self.assertEqual(
            basic_sms.normalize(unavailable["SMS"]["alternative"]),
            "SEND SMS PHONE, MESSAGE",
        )

    def test_model_signature_uses_positional_arguments(self) -> None:
        text = basic_sms.REFERENCE.read_text(encoding="utf-8")
        self.assertIn('SEND SMS "+5511999999999", "text"', text)
        self.assertNotIn("SEND SMS TO", text)
        form = re.search(
            r'\(\s*"SEND SMS"\s*,\s*r#"(.*?)"#\s*\)', text, re.S
        )
        self.assertIsNotNone(form)
        self.assertIsNone(re.search(r"\b(TO|MESSAGE)\b", form.group(1)))


if __name__ == "__main__":
    unittest.main()
