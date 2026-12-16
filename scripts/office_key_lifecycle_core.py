#!/usr/bin/env python3
"""Shared constants and primitives for the #3721 key-lifecycle verifier."""

from __future__ import annotations

import base64
import hashlib
import json
import re
from dataclasses import dataclass
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

try:  # The drill is fail-closed when the primitive is absent.
    from cryptography.hazmat.primitives.ciphers.aead import AESGCM
except ImportError:  # pragma: no cover - exercised only on a bare interpreter
    AESGCM = None  # type: ignore[assignment]


HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
ISSUE = 3721
SCHEMA = "key-lifecycle-evidence-v1"
CONTROL_SCHEMA = "control-evidence-v1"
DEFAULT_EVIDENCE = Path("ops/evidence/3721/key-lifecycle-drill.json")
CONTROL_EVIDENCE = Path("ops/evidence/3727/control-3721-recovery-keys.json")

PASS, FAIL, GAP, UNRUN, SUPPORT = "PASS", "FAIL", "GAP", "UNRUN", "SUPPORT"
ARTIFACT_TYPES = ("docx", "xlsx", "pptx")
PURPOSES = ("kek", "dek")
KEY_BYTES = 32
NONCE_BYTES = 12
ISO = "%Y-%m-%dT%H:%M:%SZ"
SHA256_RE = re.compile(r"^[0-9a-f]{64}$")

#: Operations the drill must record. A record that merely says "pass" without
#: every one of these entries is not evidence.
REQUIRED_OPS = (
    "generate",
    "protect",
    "rewrap",
    "reencrypt",
    "seal-recovery",
    "recover",
    "retire",
)

#: Check ids the drill must report. The verifier treats a missing check as FAIL.
REQUIRED_CHECKS = (
    "generation.key-material",
    "generation.artifact-roundtrip",
    "generation.recovery-envelope",
    "generation.expired-key-refused",
    "retirement.refuses-primary-dek",
    "retirement.refuses-referenced-kek",
    "rotation.kek",
    "rotation.rewrap-is-not-reencrypt",
    "retirement.kek-unusable",
    "retirement.kek-zeroized",
    "retirement.refuses-referenced-dek",
    "rotation.dek",
    "rotation.reencrypt-changes-ciphertext",
    "retirement.retired-dek-unusable",
    "retirement.dek-zeroized",
    "recovery.after-restart",
    "recovery.wrong-passphrase",
    "recovery.tampered-envelope",
    "recovery.missing-envelope",
    "recovery.retired-envelope",
    "tamper.ciphertext",
    "tamper.cross-artifact-aad",
    "journal.hash-chain",
    "journal.required-operations",
    "evidence.no-key-material",
)

#: Source-level contract markers. This is a SUPPORT row, never a PASS row: the
#: code is not executed here. A missing marker is a FAIL (contract drift).
SOURCE_MARKERS: dict[str, tuple[str, ...]] = {
    "botserver/crates/botsecurity-crypto/src/encryption/mod.rs": (
        "Aes256Gcm",
        "key_rotation_days",
        "envelope_encryption",
        "EncryptedData",
        "key_lifecycle_tests",
    ),
    "botserver/crates/botsecurity-crypto/src/encryption/initialize.rs": (
        "rotate_keys",
        "encrypt_with_envelope",
        "decrypt_with_envelope",
        "remove_expired_keys",
    ),
    "botserver/crates/botsecurity-crypto/src/encryption/generate.rs": (
        "generate_primary",
        "is_expired",
        "is_valid",
    ),
    "botserver/crates/botsecurity-crypto/src/encryption/key_lifecycle_tests.rs": (
        "generation_creates_independent_primary_kek_and_dek",
        "a_keyless_restart_recovers_from_escrowed_material_or_fails_closed",
        "retiring_a_referenced_kek_fails_closed_without_rewrap",
    ),
}

SECRET_FIELD_NAMES = {
    "material",
    "key_data",
    "key_bytes",
    "plaintext",
    "passphrase",
    "recovery_secret",
    "private_key",
}


class LifecycleError(RuntimeError):
    """A lifecycle operation was refused. ``code`` is asserted by tests."""

    def __init__(self, code: str, detail: str) -> None:
        super().__init__(f"{code}: {detail}")
        self.code = code
        self.detail = detail


class EvidenceError(ValueError):
    """The evidence record could not be written or read."""


# ---------------------------------------------------------------------------
# Canonical helpers
# ---------------------------------------------------------------------------
def canonical(value: Any) -> str:
    return json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=False)


def sha256_hex(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def digest_of(value: Any) -> str:
    return sha256_hex(canonical(value).encode("utf-8"))


def now_utc() -> datetime:
    return datetime.now(timezone.utc)


def iso(value: datetime) -> str:
    return value.astimezone(timezone.utc).strftime(ISO)


def parse_iso(value: str) -> datetime:
    return datetime.strptime(value, ISO).replace(tzinfo=timezone.utc)


def b64(value: bytes) -> str:
    return base64.b64encode(value).decode("ascii")


def unb64(value: str) -> bytes:
    return base64.b64decode(value.encode("ascii"), validate=True)


def flip_b64(value: str) -> str:
    raw = bytearray(unb64(value))
    if not raw:
        raise ValueError("cannot flip an empty value")
    raw[0] ^= 0x01
    return b64(bytes(raw))


def require_aesgcm() -> Any:
    if AESGCM is None:
        raise LifecycleError(
            "crypto_unavailable",
            "the 'cryptography' package is not installed; the drill cannot claim a pass",
        )
    return AESGCM


def derive_recovery_key(passphrase: bytes, salt: bytes) -> bytes:
    # Synthetic drill material only. Production recovery material stays in the
    # operator's 0600 store and never in this repository.
    return hashlib.scrypt(passphrase, salt=salt, n=2**14, r=8, p=1, dklen=KEY_BYTES)


def artifact_aad(artifact_id: str, kind: str, dek_id: str, version: int) -> bytes:
    return canonical(
        {
            "aad": "office-artifact",
            "artifact_id": artifact_id,
            "kind": kind,
            "dek_id": dek_id,
            "version": version,
        }
    ).encode("utf-8")


def wrap_aad(dek_id: str, kek_id: str, version: int) -> bytes:
    return canonical(
        {
            "aad": "dek-wrap",
            "dek_id": dek_id,
            "kek_id": kek_id,
            "version": version,
        }
    ).encode("utf-8")


def recovery_aad(envelope_id: str, kek_id: str, salt_b64: str) -> bytes:
    return canonical(
        {
            "aad": "kek-recovery",
            "envelope_id": envelope_id,
            "kek_id": kek_id,
            "salt": salt_b64,
        }
    ).encode("utf-8")


# ---------------------------------------------------------------------------
# Journal
# ---------------------------------------------------------------------------
GENESIS = "0" * 64


class Journal:
    """Append-only hash chain. Any edit, drop or reorder is detectable."""

    def __init__(self, at: str) -> None:
        self.at = at
        self.entries: list[dict[str, Any]] = []

    def append(self, op: str, result: str = "ok", detail: dict[str, Any] | None = None) -> dict[str, Any]:
        body = {
            "seq": len(self.entries) + 1,
            "at": self.at,
            "op": op,
            "result": result,
            "detail": detail or {},
            "prev": self.entries[-1]["digest"] if self.entries else GENESIS,
        }
        entry = dict(body)
        entry["digest"] = digest_of(body)
        self.entries.append(entry)
        return entry

    @property
    def head(self) -> str:
        return self.entries[-1]["digest"] if self.entries else GENESIS

    def verify(self, entries: list[dict[str, Any]] | None = None) -> list[str]:
        """Return every broken link. Empty means the chain is intact."""
        items = self.entries if entries is None else entries
        problems: list[str] = []
        previous = GENESIS
        for index, entry in enumerate(items, 1):
            if not isinstance(entry, dict):
                problems.append(f"entry {index} is not an object")
                continue
            if entry.get("seq") != index:
                problems.append(f"entry {index} has seq {entry.get('seq')!r}")
            if entry.get("prev") != previous:
                problems.append(f"entry {index} has a broken prev link")
            body = {key: entry.get(key) for key in ("seq", "at", "op", "result", "detail", "prev")}
            expected = digest_of(body)
            if entry.get("digest") != expected:
                problems.append(f"entry {index} digest does not match its body")
            previous = entry.get("digest", "")
        return problems


# ---------------------------------------------------------------------------
# Keys and the vault
# ---------------------------------------------------------------------------
@dataclass
class Key:
    id: str
    purpose: str
    material: bytearray
    created_at: str
    expires_at: str | None
    state: str = "active"
    retired_at: str | None = None
    is_primary: bool = False

    def material_bytes(self) -> bytes:
        if len(self.material) != KEY_BYTES:
            raise LifecycleError(
                "key_material_destroyed",
                f"key {self.id} no longer holds {KEY_BYTES} bytes",
            )
        return bytes(self.material)

    def expired(self, at: datetime) -> bool:
        return self.expires_at is not None and at > parse_iso(self.expires_at)

    def destroy(self) -> None:
        for index in range(len(self.material)):
            self.material[index] = 0
        self.material.clear()


@dataclass
class Artifact:
    artifact_id: str
    kind: str
    version: int
    dek_id: str
    nonce: str
    ciphertext: str
    ciphertext_sha256: str
    plaintext_sha256: str
    sealed_at: str


@dataclass
class WrappedDEK:
    dek_id: str
    kek_id: str
    version: int
    nonce: str
    ciphertext: str
    wrapper_sha256: str


@dataclass
class RecoveryEnvelope:
    envelope_id: str
    kek_id: str
    label: str
    salt: str
    nonce: str
    ciphertext: str
    created_at: str
    kek_created_at: str
    kek_expires_at: str | None
    state: str = "active"
    retired_at: str | None = None




def _all_keys(value: Any) -> set[str]:
    found: set[str] = set()
    if isinstance(value, dict):
        for key, item in value.items():
            found.add(key)
            found |= _all_keys(item)
    elif isinstance(value, list):
        for item in value:
            found |= _all_keys(item)
    return found
