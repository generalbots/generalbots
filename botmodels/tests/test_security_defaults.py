"""Regression tests for the BotModels credential defaults (GHSA-vgpv-3cg8-r7jx).

No server: the policy is pure and the dependencies are exercised by patching
the settings singleton with the same mechanism the process uses at import.
"""

import sys
import unittest
from unittest.mock import patch

from src.api.dependencies import is_valid_api_key
from src.core.config import (
    MIN_API_KEY_LENGTH,
    Settings,
    api_key_credential_problem,
    api_key_problem,
    is_loopback_host,
    resolve_bind_host,
    settings,
)
from src.core.startup import validate_security

STRONG_KEY = "0123456789abcdef" * 2  # 32 characters, not a placeholder


class DefaultTests(unittest.TestCase):
    def test_defaults_are_loopback_and_no_key(self):
        self.assertEqual(Settings.model_fields["host"].default, "127.0.0.1")
        self.assertEqual(Settings.model_fields["api_key"].default, "")

    def test_explicit_key_still_configures_settings(self):
        configured = Settings(_env_file=None, api_key=STRONG_KEY, host="127.0.0.1")
        self.assertEqual(configured.api_key, STRONG_KEY)
        self.assertEqual(configured.host, "127.0.0.1")


class LoopbackTests(unittest.TestCase):
    def test_loopback_hosts(self):
        for host in ("127.0.0.1", "127.0.0.2", "localhost", "::1", "[::1]"):
            with self.subTest(host=host):
                self.assertTrue(is_loopback_host(host))

    def test_wildcard_and_remote_hosts_are_not_loopback(self):
        for host in ("0.0.0.0", "::", "[::]", "10.0.0.1", "example.com", ""):
            with self.subTest(host=host):
                self.assertFalse(is_loopback_host(host))


class CredentialPolicyTests(unittest.TestCase):
    def test_missing_key_is_rejected(self):
        self.assertIsNotNone(api_key_credential_problem(""))
        self.assertIsNotNone(api_key_credential_problem("   "))

    def test_known_placeholders_are_rejected(self):
        for key in ("change-me", "changeme", "change-me-in-production", "default",
                    "password", "secret", "Change-Me"):
            with self.subTest(key=key):
                self.assertIsNotNone(api_key_credential_problem(key))

    def test_short_key_is_rejected(self):
        self.assertIsNotNone(api_key_credential_problem("a" * (MIN_API_KEY_LENGTH - 1)))
        self.assertIsNone(api_key_credential_problem("a" * MIN_API_KEY_LENGTH))

    def test_dev_key_is_allowed_on_loopback_only(self):
        self.assertIsNone(api_key_problem("starter", "127.0.0.1"))
        self.assertIsNone(api_key_problem("starter", "::1"))
        self.assertIsNotNone(api_key_problem("starter", "0.0.0.0"))
        self.assertIsNotNone(api_key_problem("starter", "10.0.0.1"))

    def test_generated_key_is_allowed_on_remote_bind(self):
        self.assertIsNone(api_key_problem(STRONG_KEY, "0.0.0.0"))

    def test_placeholder_is_rejected_even_on_loopback(self):
        self.assertIsNotNone(api_key_problem("change-me", "127.0.0.1"))


class FailClosedTests(unittest.TestCase):
    def test_empty_configured_key_rejects_everything(self):
        with patch.object(settings, "api_key", ""):
            self.assertFalse(is_valid_api_key(""))
            self.assertFalse(is_valid_api_key(STRONG_KEY))

    def test_placeholder_configured_key_rejects_everything(self):
        with patch.object(settings, "api_key", "change-me"):
            self.assertFalse(is_valid_api_key("change-me"))
            self.assertFalse(is_valid_api_key(STRONG_KEY))

    def test_strong_configured_key_accepts_only_itself(self):
        with patch.object(settings, "api_key", STRONG_KEY):
            self.assertTrue(is_valid_api_key(STRONG_KEY))
            self.assertFalse(is_valid_api_key(""))
            self.assertFalse(is_valid_api_key("not-the-key"))


class StartupValidationTests(unittest.TestCase):
    def test_refuses_missing_key(self):
        with patch.object(settings, "api_key", ""):
            with self.assertRaises(RuntimeError):
                validate_security()

    def test_refuses_placeholder_key(self):
        with patch.object(settings, "api_key", "change-me"):
            with patch("src.core.startup.resolve_bind_host", return_value="127.0.0.1"):
                with self.assertRaises(RuntimeError):
                    validate_security()

    def test_refuses_dev_key_on_remote_bind(self):
        with patch.object(settings, "api_key", "starter"):
            with patch("src.core.startup.resolve_bind_host", return_value="0.0.0.0"):
                with self.assertRaises(RuntimeError):
                    validate_security()

    def test_accepts_dev_key_on_loopback(self):
        with patch.object(settings, "api_key", "starter"):
            with patch("src.core.startup.resolve_bind_host", return_value="127.0.0.1"):
                validate_security()

    def test_accepts_generated_key_on_remote_bind(self):
        with patch.object(settings, "api_key", STRONG_KEY):
            with patch("src.core.startup.resolve_bind_host", return_value="0.0.0.0"):
                validate_security()


class BindHostResolutionTests(unittest.TestCase):
    def test_uvicorn_host_flag_wins_over_settings(self):
        with patch.object(sys, "argv", ["uvicorn", "src.main:app", "--host", "0.0.0.0"]):
            self.assertEqual(resolve_bind_host(), "0.0.0.0")

    def test_host_equals_form_is_read(self):
        with patch.object(sys, "argv", ["uvicorn", "--host=0.0.0.0"]):
            self.assertEqual(resolve_bind_host(), "0.0.0.0")

    def test_falls_back_to_settings(self):
        with patch.object(sys, "argv", ["uvicorn", "src.main:app"]):
            with patch.object(settings, "host", "127.0.0.1"):
                self.assertEqual(resolve_bind_host(), "127.0.0.1")


if __name__ == "__main__":
    unittest.main()
