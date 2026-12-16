#!/usr/bin/env python3
"""Rotation, recovery and retirement operations for the #3721 vault."""

from __future__ import annotations

import secrets
import uuid
from typing import Any

from office_key_lifecycle_core import (
    KEY_BYTES,
    NONCE_BYTES,
    Artifact,
    Key,
    LifecycleError,
    RecoveryEnvelope,
    WrappedDEK,
    b64,
    derive_recovery_key,
    recovery_aad,
    require_aesgcm,
    sha256_hex,
    unb64,
    wrap_aad,
)


class LifecycleMixin:
    """Methods that mutate key state on a :class:`Vault` instance."""

    # -- KEK rotation and rewrap -------------------------------------------
    def wrap_dek(self, dek_id: str, kek_id: str) -> WrappedDEK:
        dek = self._usable(dek_id, for_write=False)
        kek = self._usable(kek_id, for_write=True)
        nonce = secrets.token_bytes(NONCE_BYTES)
        ciphertext = require_aesgcm()(kek.material_bytes()).encrypt(
            nonce, dek.material_bytes(), wrap_aad(dek_id, kek_id, 1)
        )
        record = WrappedDEK(
            dek_id=dek_id,
            kek_id=kek_id,
            version=1,
            nonce=b64(nonce),
            ciphertext=b64(ciphertext),
            wrapper_sha256=sha256_hex(ciphertext),
        )
        self.wrappings[dek_id] = record
        self.journal.append(
            "wrap",
            detail={"dek_id": dek_id, "kek_id": kek_id, "wrapper_sha256": record.wrapper_sha256},
        )
        return record

    def rewrap_all(self, new_kek_id: str) -> int:
        self._usable(new_kek_id, for_write=True)
        wrapped = 0
        for dek_id in sorted(self.wrappings):
            current = self.wrappings[dek_id]
            if current.kek_id == new_kek_id:
                continue
            material = self.unwrap_dek_material(dek_id)
            nonce = secrets.token_bytes(NONCE_BYTES)
            ciphertext = require_aesgcm()(self._usable(new_kek_id, for_write=True).material_bytes()).encrypt(
                nonce, material, wrap_aad(dek_id, new_kek_id, current.version)
            )
            record = WrappedDEK(
                dek_id=dek_id,
                kek_id=new_kek_id,
                version=current.version,
                nonce=b64(nonce),
                ciphertext=b64(ciphertext),
                wrapper_sha256=sha256_hex(ciphertext),
            )
            self.wrappings[dek_id] = record
            wrapped += 1
            self.journal.append(
                "rewrap",
                detail={
                    "dek_id": dek_id,
                    "old_kek_id": current.kek_id,
                    "new_kek_id": new_kek_id,
                    "old_wrapper_sha256": current.wrapper_sha256,
                    "new_wrapper_sha256": record.wrapper_sha256,
                },
            )
        return wrapped

    # -- DEK rotation and re-encryption -------------------------------------
    def reencrypt_artifact(self, artifact_id: str, new_dek_id: str) -> Artifact:
        current = self.artifacts.get(artifact_id)
        if current is None:
            raise LifecycleError("unknown_artifact", f"artifact {artifact_id} is not stored")
        if current.dek_id == new_dek_id:
            return current
        plaintext = self.open_artifact(artifact_id)
        updated = self.protect_artifact(artifact_id, current.kind, plaintext, new_dek_id)
        self.journal.append(
            "reencrypt",
            detail={
                "artifact_id": artifact_id,
                "old_dek_id": current.dek_id,
                "new_dek_id": new_dek_id,
                "old_ciphertext_sha256": current.ciphertext_sha256,
                "new_ciphertext_sha256": updated.ciphertext_sha256,
            },
        )
        return updated

    def reencrypt_all(self, new_dek_id: str) -> int:
        self._usable(new_dek_id, for_write=True)
        changed = 0
        for artifact_id in sorted(self.artifacts):
            if self.artifacts[artifact_id].dek_id == new_dek_id:
                continue
            self.reencrypt_artifact(artifact_id, new_dek_id)
            changed += 1
        return changed

    # -- recovery -----------------------------------------------------------
    def seal_recovery(self, kek_id: str, passphrase: bytes, label: str) -> RecoveryEnvelope:
        kek = self._usable(kek_id, for_write=True)
        if kek.purpose != "kek":
            raise LifecycleError("invalid_purpose", "only a KEK can be escrowed for recovery")
        if not passphrase:
            raise LifecycleError("missing_passphrase", "a recovery passphrase is required")
        envelope_id = str(uuid.uuid4())
        salt = secrets.token_bytes(16)
        salt_b64 = b64(salt)
        rwk = derive_recovery_key(passphrase, salt)
        nonce = secrets.token_bytes(NONCE_BYTES)
        ciphertext = require_aesgcm()(rwk).encrypt(
            nonce, kek.material_bytes(), recovery_aad(envelope_id, kek_id, salt_b64)
        )
        envelope = RecoveryEnvelope(
            envelope_id=envelope_id,
            kek_id=kek_id,
            label=label,
            salt=salt_b64,
            nonce=b64(nonce),
            ciphertext=b64(ciphertext),
            created_at=self.at,
            kek_created_at=kek.created_at,
            kek_expires_at=kek.expires_at,
        )
        self.envelopes.append(envelope)
        self.journal.append(
            "seal-recovery",
            detail={"envelope_id": envelope_id, "kek_id": kek_id, "label": label},
        )
        return envelope

    def retire_envelope(self, envelope_id: str) -> RecoveryEnvelope:
        for envelope in self.envelopes:
            if envelope.envelope_id == envelope_id:
                if envelope.state != "active":
                    raise LifecycleError("already_retired", f"envelope {envelope_id} is retired")
                envelope.state = "retired"
                envelope.retired_at = self.at
                self.journal.append("retire-recovery", detail={"envelope_id": envelope_id})
                return envelope
        raise LifecycleError("unknown_envelope", f"envelope {envelope_id} does not exist")

    def recover(self, envelope: RecoveryEnvelope | None, passphrase: bytes) -> Key:
        if envelope is None:
            raise LifecycleError("missing_recovery_envelope", "no recovery envelope was supplied")
        if envelope.state != "active":
            raise LifecycleError(
                "retired_envelope",
                f"envelope {envelope.envelope_id} is {envelope.state}",
            )
        if envelope.kek_id in self.retired:
            raise LifecycleError("retired_key", f"KEK {envelope.kek_id} is retired")
        if not passphrase:
            raise LifecycleError("missing_passphrase", "a recovery passphrase is required")
        rwk = derive_recovery_key(passphrase, unb64(envelope.salt))
        try:
            material = require_aesgcm()(rwk).decrypt(
                unb64(envelope.nonce),
                unb64(envelope.ciphertext),
                recovery_aad(envelope.envelope_id, envelope.kek_id, envelope.salt),
            )
        except LifecycleError:
            raise
        except Exception as error:
            raise LifecycleError("recovery_authentication_failed", f"recovery open failed: {error}") from error
        if len(material) != KEY_BYTES:
            raise LifecycleError("invalid_key_size", f"recovered KEK is {len(material)} bytes")
        key = Key(
            id=envelope.kek_id,
            purpose="kek",
            material=bytearray(material),
            created_at=envelope.kek_created_at,
            expires_at=envelope.kek_expires_at,
            is_primary=envelope.kek_id == self.primary_kek_id,
        )
        self.keys[key.id] = key
        self.journal.append(
            "recover",
            detail={"envelope_id": envelope.envelope_id, "kek_id": envelope.kek_id},
        )
        return key

    # -- retirement ---------------------------------------------------------
    def retire(self, key_id: str) -> dict[str, Any]:
        if key_id in self.retired:
            raise LifecycleError("already_retired", f"key {key_id} is already retired")
        key = self.keys.get(key_id)
        if key is None:
            raise LifecycleError("unknown_key", f"key {key_id} is not in the keyring")
        if key_id == self.primary_dek_id or key_id == self.primary_kek_id:
            raise LifecycleError("primary_key", f"key {key_id} is still primary")
        if key.purpose == "kek":
            references = sorted(
                artifact_id
                for artifact_id, wrapping in self.wrappings.items()
                if wrapping.kek_id == key_id
            )
            if references:
                self.journal.append(
                    "retire",
                    result="refused",
                    detail={"key_id": key_id, "reason": "referenced_by_wrapping", "references": references},
                )
                raise LifecycleError(
                    "referenced_by_wrapping",
                    f"KEK {key_id} still wraps {len(references)} DEK(s): {', '.join(references)}",
                )
        else:
            references = sorted(
                artifact_id
                for artifact_id, artifact in self.artifacts.items()
                if artifact.dek_id == key_id
            )
            if references:
                self.journal.append(
                    "retire",
                    result="refused",
                    detail={"key_id": key_id, "reason": "referenced_by_artifacts", "references": references},
                )
                raise LifecycleError(
                    "referenced_by_artifacts",
                    f"DEK {key_id} still protects {len(references)} artifact(s): {', '.join(references)}",
                )
        if key.purpose == "dek":
            # The DEK no longer protects anything; do not leave a wrapper that
            # a later reader could mistake for a usable key.
            self.wrappings.pop(key_id, None)
        key.destroy()
        key.state = "retired"
        key.retired_at = self.at
        tombstone = {
            "id": key.id,
            "purpose": key.purpose,
            "state": "retired",
            "created_at": key.created_at,
            "expires_at": key.expires_at,
            "retired_at": self.at,
            "material_destroyed": len(key.material) == 0,
        }
        self.retired[key_id] = tombstone
        del self.keys[key_id]
        self.journal.append(
            "retire",
            detail={"key_id": key_id, "purpose": tombstone["purpose"], "references": 0},
        )
        return tombstone

