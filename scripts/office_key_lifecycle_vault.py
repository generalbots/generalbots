#!/usr/bin/env python3
"""Envelope-encrypted artifact store used by the #3721 drill."""

from __future__ import annotations

import copy
import secrets
import uuid
from datetime import timedelta
from typing import Any

from office_key_lifecycle_core import (
    ARTIFACT_TYPES,
    KEY_BYTES,
    NONCE_BYTES,
    PURPOSES,
    Artifact,
    Journal,
    Key,
    LifecycleError,
    RecoveryEnvelope,
    WrappedDEK,
    artifact_aad,
    b64,
    iso,
    now_utc,
    parse_iso,
    require_aesgcm,
    sha256_hex,
    unb64,
    wrap_aad,
)
from office_key_lifecycle_lifecycle import LifecycleMixin


class Vault(LifecycleMixin):
    """Envelope-encrypted artifact store with explicit lifecycle transitions."""

    def __init__(self, at: str | None = None) -> None:
        self.at = at or iso(now_utc())
        self.now = parse_iso(self.at)
        self.keys: dict[str, Key] = {}
        self.retired: dict[str, dict[str, Any]] = {}
        self.artifacts: dict[str, Artifact] = {}
        self.wrappings: dict[str, WrappedDEK] = {}
        self.envelopes: list[RecoveryEnvelope] = []
        self.primary_dek_id: str | None = None
        self.primary_kek_id: str | None = None
        self.journal = Journal(self.at)

    # -- generation ---------------------------------------------------------
    def generate(
        self,
        purpose: str,
        *,
        ttl_days: int | None = 90,
        primary: bool = False,
    ) -> Key:
        if purpose not in PURPOSES:
            raise LifecycleError("invalid_purpose", f"purpose must be one of {PURPOSES}")
        material = bytearray(secrets.token_bytes(KEY_BYTES))
        key_id = str(uuid.uuid4())
        expires = None if ttl_days is None else iso(self.now + timedelta(days=ttl_days))
        key = Key(
            id=key_id,
            purpose=purpose,
            material=material,
            created_at=self.at,
            expires_at=expires,
            is_primary=primary,
        )
        self.keys[key_id] = key
        if primary and purpose == "dek":
            self.primary_dek_id = key_id
        if primary and purpose == "kek":
            self.primary_kek_id = key_id
        self.journal.append(
            "generate",
            detail={"key_id": key_id, "purpose": purpose, "expires_at": expires, "primary": primary},
        )
        return key

    def _usable(self, key_id: str, *, for_write: bool) -> Key:
        if key_id in self.retired:
            raise LifecycleError("retired_key", f"key {key_id} is retired and unusable")
        key = self.keys.get(key_id)
        if key is None:
            raise LifecycleError("unknown_key", f"key {key_id} is not in the keyring")
        if key.state != "active":
            raise LifecycleError("retired_key", f"key {key_id} is {key.state}")
        if for_write and key.expired(self.now):
            raise LifecycleError("expired_key", f"key {key_id} expired at {key.expires_at}")
        return key

    # -- artifact encryption ------------------------------------------------
    def protect_artifact(self, artifact_id: str, kind: str, plaintext: bytes, dek_id: str) -> Artifact:
        if kind not in ARTIFACT_TYPES:
            raise LifecycleError("invalid_artifact_type", f"unsupported artifact type {kind!r}")
        key = self._usable(dek_id, for_write=True)
        nonce = secrets.token_bytes(NONCE_BYTES)
        ciphertext = require_aesgcm()(key.material_bytes()).encrypt(
            nonce, plaintext, artifact_aad(artifact_id, kind, dek_id, 1)
        )
        record = Artifact(
            artifact_id=artifact_id,
            kind=kind,
            version=1,
            dek_id=dek_id,
            nonce=b64(nonce),
            ciphertext=b64(ciphertext),
            ciphertext_sha256=sha256_hex(ciphertext),
            plaintext_sha256=sha256_hex(plaintext),
            sealed_at=self.at,
        )
        self.artifacts[artifact_id] = record
        self.journal.append(
            "protect",
            detail={
                "artifact_id": artifact_id,
                "kind": kind,
                "dek_id": dek_id,
                "plaintext_sha256": record.plaintext_sha256,
                "ciphertext_sha256": record.ciphertext_sha256,
            },
        )
        return record

    def unwrap_dek_material(self, dek_id: str) -> bytes:
        if dek_id in self.retired:
            raise LifecycleError("retired_key", f"DEK {dek_id} is retired")
        wrapping = self.wrappings.get(dek_id)
        if wrapping is None:
            raise LifecycleError("no_wrapping", f"DEK {dek_id} has no wrapped copy")
        if wrapping.kek_id in self.retired:
            raise LifecycleError("retired_key", f"KEK {wrapping.kek_id} is retired")
        kek = self._usable(wrapping.kek_id, for_write=False)
        try:
            material = require_aesgcm()(kek.material_bytes()).decrypt(
                unb64(wrapping.nonce),
                unb64(wrapping.ciphertext),
                wrap_aad(dek_id, wrapping.kek_id, wrapping.version),
            )
        except LifecycleError:
            raise
        except Exception as error:
            raise LifecycleError("authentication_failed", f"DEK unwrap failed: {error}") from error
        if len(material) != KEY_BYTES:
            raise LifecycleError("invalid_key_size", f"unwrapped DEK is {len(material)} bytes")
        return material

    def open_artifact(self, artifact_id: str) -> bytes:
        record = self.artifacts.get(artifact_id)
        if record is None:
            raise LifecycleError("unknown_artifact", f"artifact {artifact_id} is not stored")
        if record.dek_id in self.retired:
            raise LifecycleError(
                "retired_key",
                f"artifact {artifact_id} still references retired DEK {record.dek_id}",
            )
        dek = self.unwrap_dek_material(record.dek_id)
        try:
            plaintext = require_aesgcm()(dek).decrypt(
                unb64(record.nonce),
                unb64(record.ciphertext),
                artifact_aad(record.artifact_id, record.kind, record.dek_id, record.version),
            )
        except LifecycleError:
            raise
        except Exception as error:
            raise LifecycleError("authentication_failed", f"artifact open failed: {error}") from error
        if sha256_hex(plaintext) != record.plaintext_sha256:
            raise LifecycleError("plaintext_mismatch", f"artifact {artifact_id} digest mismatch")
        return plaintext

    # -- inspection / persistence ------------------------------------------
    def key_metadata(self) -> list[dict[str, Any]]:
        rows: list[dict[str, Any]] = []
        for key in self.keys.values():
            rows.append(
                {
                    "id": key.id,
                    "purpose": key.purpose,
                    "state": key.state,
                    "created_at": key.created_at,
                    "expires_at": key.expires_at,
                    "primary": key.id in (self.primary_dek_id, self.primary_kek_id),
                }
            )
        rows.extend(copy.deepcopy(list(self.retired.values())))
        return sorted(rows, key=lambda row: (row["purpose"], row["created_at"], row["id"]))

    def artifact_metadata(self) -> list[dict[str, Any]]:
        return [
            {
                "id": record.artifact_id,
                "kind": record.kind,
                "version": record.version,
                "dek_id": record.dek_id,
                "bytes_ciphertext": len(unb64(record.ciphertext)),
                "plaintext_sha256": record.plaintext_sha256,
                "ciphertext_sha256": record.ciphertext_sha256,
            }
            for record in sorted(self.artifacts.values(), key=lambda item: item.artifact_id)
        ]

    def persisted_state(self) -> dict[str, Any]:
        """State an on-disk store would keep. Contains no unwrapped key material."""
        return {
            "at": self.at,
            "keys": [row for row in self.key_metadata() if row.get("state") == "active"],
            "retired": copy.deepcopy(list(self.retired.values())),
            "artifacts": copy.deepcopy(list(self.artifacts.values())),
            "wrappings": copy.deepcopy(list(self.wrappings.values())),
            "envelopes": copy.deepcopy(self.envelopes),
            "primary_dek_id": self.primary_dek_id,
            "primary_kek_id": self.primary_kek_id,
        }

    @classmethod
    def restore(cls, state: dict[str, Any]) -> "Vault":
        vault = cls(state.get("at") or iso(now_utc()))
        for artifact in state.get("artifacts", []):
            vault.artifacts[artifact.artifact_id] = copy.deepcopy(artifact)
        for wrapping in state.get("wrappings", []):
            vault.wrappings[wrapping.dek_id] = copy.deepcopy(wrapping)
        for envelope in state.get("envelopes", []):
            vault.envelopes.append(copy.deepcopy(envelope))
        vault.retired = {
            row["id"]: copy.deepcopy(row)
            for row in state.get("retired", [])
            if isinstance(row, dict) and "id" in row
        }
        vault.primary_dek_id = state.get("primary_dek_id")
        vault.primary_kek_id = state.get("primary_kek_id")
        # Deliberately no keys: a restart starts with no unwrapped material.
        return vault


