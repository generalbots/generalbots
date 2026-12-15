#!/usr/bin/env python3
"""Executable generation/rotation/recovery/retirement drill for #3721."""

from __future__ import annotations

import copy
import uuid
from dataclasses import dataclass, field, replace
from datetime import datetime
from typing import Any, Callable

from office_key_lifecycle_core import (
    ARTIFACT_TYPES,
    DEFAULT_EVIDENCE,
    FAIL,
    ISSUE,
    KEY_BYTES,
    PASS,
    REQUIRED_OPS,
    SCHEMA,
    SECRET_FIELD_NAMES,
    LifecycleError,
    _all_keys,
    b64,
    canonical,
    flip_b64,
    iso,
    now_utc,
    unb64,
)
from office_key_lifecycle_vault import Vault


# ---------------------------------------------------------------------------
# The drill
# ---------------------------------------------------------------------------
@dataclass
class DrillResult:
    evidence: dict[str, Any]
    checks: list[dict[str, str]]
    secret_material: tuple[bytes, ...] = field(default=(), repr=False)


def check(checks: list[dict[str, str]], check_id: str, ok: bool, detail: str) -> None:
    checks.append({"id": check_id, "status": PASS if ok else FAIL, "detail": detail})


def expect_refusal(
    checks: list[dict[str, str]],
    check_id: str,
    code: str,
    action: Callable[[], Any],
    detail: str,
) -> BaseException | None:
    try:
        action()
    except LifecycleError as error:
        check(checks, check_id, error.code == code, f"{detail} (refused with {error.code})")
        return error
    except Exception as error:  # noqa: BLE001 - the drill must report, not crash
        check(checks, check_id, False, f"{detail} (unexpected {type(error).__name__}: {error})")
        return error
    check(checks, check_id, False, f"{detail} (no refusal was raised)")
    return None


def run_drill(build: dict[str, Any] | None = None, at: datetime | None = None) -> DrillResult:
    """Execute generation, rotation, recovery/rewrap and retirement.

    Every value is generated with ``secrets.token_bytes``; the evidence record
    contains no key material. The drill is intentionally destructive to its own
    keyring so retirement and recovery are exercised, not just described.
    """
    build = build or {"revision": "unknown", "dirty": None}
    started = at or now_utc()
    started_iso = iso(started)
    vault = Vault(started_iso)
    checks: list[dict[str, str]] = []
    secret_material: list[bytes] = []

    passphrase_v1 = b"3721-drill recovery passphrase v1 (synthetic)"
    passphrase_v2 = b"3721-drill recovery passphrase v2 (synthetic)"

    # -- generation --------------------------------------------------------
    kek1 = vault.generate("kek", primary=True)
    dek1 = vault.generate("dek", primary=True)
    secret_material.extend((kek1.material_bytes(), dek1.material_bytes()))
    check(
        checks,
        "generation.key-material",
        len(kek1.material_bytes()) == KEY_BYTES
        and len(dek1.material_bytes()) == KEY_BYTES
        and kek1.material_bytes() != dek1.material_bytes()
        and kek1.id != dek1.id,
        "KEK and DEK are independent 32-byte CSPRNG values with different ids",
    )

    payloads = {
        "docx": b"PK\x03\x04 synthetic protected DOCX payload for issue 3721",
        "xlsx": b"PK\x03\x04 synthetic protected XLSX payload for issue 3721",
        "pptx": b"PK\x03\x04 synthetic protected PPTX payload for issue 3721",
    }
    for kind, payload in payloads.items():
        vault.wrap_dek(dek1.id, kek1.id)
        vault.protect_artifact(f"{kind}-1", kind, payload, dek1.id)
    roundtrip = all(vault.open_artifact(f"{kind}-1") == payload for kind, payload in payloads.items())
    check(
        checks,
        "generation.artifact-roundtrip",
        roundtrip,
        "DOCX, XLSX and PPTX round-trip through DEK1 wrapped by KEK1",
    )

    envelope_v1 = vault.seal_recovery(kek1.id, passphrase_v1, "recovery-2026-12")
    check(
        checks,
        "generation.recovery-envelope",
        envelope_v1.kek_id == kek1.id and envelope_v1.state == "active" and len(unb64(envelope_v1.ciphertext)) > 0,
        "recovery envelope escrows KEK1 under a passphrase-derived key",
    )

    expired = vault.generate("dek", ttl_days=-1)
    secret_material.append(expired.material_bytes())
    expect_refusal(
        checks,
        "generation.expired-key-refused",
        "expired_key",
        lambda: vault.protect_artifact("expired-1", "xlsx", b"must not be written", expired.id),
        "an expired DEK refuses a new artifact write",
    )

    # -- retirement must refuse while references remain -------------------
    expect_refusal(
        checks,
        "retirement.refuses-primary-dek",
        "primary_key",
        lambda: vault.retire(dek1.id),
        "the primary DEK cannot retire before a successor is promoted",
    )

    # -- KEK rotation + rewrap --------------------------------------------
    before_wrappers = {dek_id: record.wrapper_sha256 for dek_id, record in vault.wrappings.items()}
    before_ciphertexts = {aid: record.ciphertext_sha256 for aid, record in vault.artifacts.items()}
    kek2 = vault.generate("kek", primary=True)
    secret_material.append(kek2.material_bytes())
    expect_refusal(
        checks,
        "retirement.refuses-referenced-kek",
        "referenced_by_wrapping",
        lambda: vault.retire(kek1.id),
        "KEK1 cannot retire while a wrapped DEK still points at it",
    )
    wrapped = vault.rewrap_all(kek2.id)
    after_wrappers = {dek_id: record.wrapper_sha256 for dek_id, record in vault.wrappings.items()}
    after_ciphertexts = {aid: record.ciphertext_sha256 for aid, record in vault.artifacts.items()}
    check(
        checks,
        "rotation.kek",
        wrapped == len(before_wrappers)
        and before_wrappers != after_wrappers
        and all(wrapping.kek_id == kek2.id for wrapping in vault.wrappings.values())
        and all(vault.open_artifact(f"{kind}-1") == payload for kind, payload in payloads.items()),
        f"{wrapped} DEK wrapping(s) moved from KEK1 to KEK2; all artifacts still open",
    )
    check(
        checks,
        "rotation.rewrap-is-not-reencrypt",
        before_ciphertexts == after_ciphertexts and before_wrappers != after_wrappers,
        "rewrap changes only the DEK wrapper; artifact ciphertext is untouched",
    )

    envelope_v2 = vault.seal_recovery(kek2.id, passphrase_v2, "recovery-2027-03")
    vault.retire_envelope(envelope_v1.envelope_id)
    vault.retire(kek1.id)
    expect_refusal(
        checks,
        "retirement.kek-unusable",
        "retired_key",
        lambda: vault.seal_recovery(kek1.id, passphrase_v1, "must-not-work"),
        "a retired KEK cannot be used for a new recovery envelope",
    )
    check(
        checks,
        "retirement.kek-zeroized",
        kek1.id in vault.retired
        and len(kek1.material) == 0
        and vault.retired[kek1.id]["material_destroyed"] is True
        and all(wrapping.kek_id != kek1.id for wrapping in vault.wrappings.values()),
        "KEK1 is retired, its material is zeroized, and no wrapper references it",
    )

    # -- DEK rotation + re-encryption -------------------------------------
    dek2 = vault.generate("dek", primary=True)
    secret_material.append(dek2.material_bytes())
    vault.wrap_dek(dek2.id, kek2.id)
    vault.protect_artifact("xlsx-2", "xlsx", payloads["xlsx"], dek2.id)
    before_dek_ciphertexts = {
        artifact_id: record.ciphertext_sha256
        for artifact_id, record in vault.artifacts.items()
        if record.dek_id == dek1.id
    }
    before_new_dek_ciphertext = vault.artifacts["xlsx-2"].ciphertext_sha256
    expect_refusal(
        checks,
        "retirement.refuses-referenced-dek",
        "referenced_by_artifacts",
        lambda: vault.retire(dek1.id),
        "DEK1 cannot retire before the artifacts are re-encrypted",
    )
    reencrypted = vault.reencrypt_all(dek2.id)
    after_dek_ciphertexts = {
        artifact_id: record.ciphertext_sha256
        for artifact_id, record in vault.artifacts.items()
        if record.artifact_id in before_dek_ciphertexts
    }
    check(
        checks,
        "rotation.dek",
        reencrypted == len(before_dek_ciphertexts)
        and all(record.dek_id == dek2.id for record in vault.artifacts.values())
        and all(vault.open_artifact(f"{kind}-1") == payload for kind, payload in payloads.items()),
        f"{reencrypted} artifact(s) moved from DEK1 to DEK2 and still open",
    )
    check(
        checks,
        "rotation.reencrypt-changes-ciphertext",
        before_dek_ciphertexts != after_dek_ciphertexts
        and vault.artifacts["xlsx-2"].ciphertext_sha256 == before_new_dek_ciphertext,
        "re-encryption changes every rotated artifact's ciphertext and leaves the DEK2 artifact alone",
    )

    vault.retire(dek1.id)
    expect_refusal(
        checks,
        "retirement.retired-dek-unusable",
        "retired_key",
        lambda: vault.unwrap_dek_material(dek1.id),
        "a retired DEK cannot be unwrapped even though its wrapper was removed",
    )
    check(
        checks,
        "retirement.dek-zeroized",
        dek1.id in vault.retired and len(dek1.material) == 0 and vault.retired[dek1.id]["material_destroyed"],
        "DEK1 is retired and zeroized; any surviving reference would fail closed",
    )

    # -- recovery after a restart with no key material in memory -----------
    persisted = vault.persisted_state()
    restored = Vault.restore(persisted)
    restored.recover(envelope_v2, passphrase_v2)
    recovered_all = all(
        restored.open_artifact(artifact_id) == payloads[restored.artifacts[artifact_id].kind]
        for artifact_id in sorted(restored.artifacts)
    )
    check(
        checks,
        "recovery.after-restart",
        recovered_all,
        "a keyless restart recovers KEK2 from the envelope and opens every artifact",
    )
    if recovered_all:
        # The drill orchestrator records the successful recovery against the
        # persisted store; the restarted vault has its own journal.
        vault.journal.append(
            "recover",
            detail={
                "envelope_id": envelope_v2.envelope_id,
                "kek_id": kek2.id,
                "environment": "keyless-restart",
            },
        )

    blank_wrong = Vault.restore(persisted)
    expect_refusal(
        checks,
        "recovery.wrong-passphrase",
        "recovery_authentication_failed",
        lambda: blank_wrong.recover(envelope_v2, b"wrong recovery passphrase"),
        "a wrong recovery passphrase cannot unwrap the KEK",
    )

    tampered_envelope = replace(
        envelope_v2,
        envelope_id=str(uuid.uuid4()),
        ciphertext=flip_b64(envelope_v2.ciphertext),
    )
    blank_tampered = Vault.restore(persisted)
    expect_refusal(
        checks,
        "recovery.tampered-envelope",
        "recovery_authentication_failed",
        lambda: blank_tampered.recover(tampered_envelope, passphrase_v2),
        "a tampered recovery envelope is rejected",
    )

    blank_missing = Vault.restore(persisted)
    expect_refusal(
        checks,
        "recovery.missing-envelope",
        "missing_recovery_envelope",
        lambda: blank_missing.recover(None, passphrase_v2),
        "recovery without an envelope refuses instead of using a default key",
    )

    blank_retired = Vault.restore(persisted)
    expect_refusal(
        checks,
        "recovery.retired-envelope",
        "retired_envelope",
        lambda: blank_retired.recover(envelope_v1, passphrase_v1),
        "the pre-rotation recovery envelope is retired and cannot recover KEK1",
    )

    # -- tamper ------------------------------------------------------------
    stored = vault.artifacts["docx-1"]
    tampered_artifact = replace(
        stored,
        artifact_id="docx-tampered",
        ciphertext=flip_b64(stored.ciphertext),
    )
    vault.artifacts["docx-tampered"] = tampered_artifact
    expect_refusal(
        checks,
        "tamper.ciphertext",
        "authentication_failed",
        lambda: vault.open_artifact("docx-tampered"),
        "a one-bit ciphertext change fails AES-GCM authentication",
    )
    moved = replace(stored, artifact_id="xlsx-1", kind="xlsx")
    vault.artifacts["xlsx-moved"] = moved
    expect_refusal(
        checks,
        "tamper.cross-artifact-aad",
        "authentication_failed",
        lambda: vault.open_artifact("xlsx-moved"),
        "a ciphertext moved to another artifact id fails its AAD binding",
    )
    del vault.artifacts["docx-tampered"]
    del vault.artifacts["xlsx-moved"]

    # -- journal and required operations ----------------------------------
    journal_problems = vault.journal.verify()
    check(
        checks,
        "journal.hash-chain",
        not journal_problems,
        "hash chain intact" if not journal_problems else "; ".join(journal_problems),
    )
    ops = {entry["op"] for entry in vault.journal.entries}
    missing = sorted(set(REQUIRED_OPS) - ops)
    refusal_ops = [
        entry for entry in vault.journal.entries if entry["op"] == "retire" and entry["result"] == "refused"
    ]
    check(
        checks,
        "journal.required-operations",
        not missing and len(refusal_ops) >= 2,
        "every required operation is present, including at least two refused retirements"
        if not missing
        else f"missing operations: {', '.join(missing)}",
    )

    evidence = {
        "schema": SCHEMA,
        "issue": ISSUE,
        "control": "protected Office artifact key lifecycle",
        "measured": True,
        "run_id": str(uuid.uuid4()),
        "build": copy.deepcopy(build),
        "generated_at": started_iso,
        "method": "scripts/office_key_lifecycle_3721.py --run --write-evidence",
        "crypto": {
            "artifact": "AES-256-GCM",
            "dek_wrap": "AES-256-GCM",
            "recovery_kdf": "scrypt(n=2^14,r=8,p=1)",
            "key_bits": KEY_BYTES * 8,
        },
        "artifact_types": list(ARTIFACT_TYPES),
        "artifacts": vault.artifact_metadata(),
        "keys": vault.key_metadata(),
        "recovery_envelopes": [
            {
                "id": envelope.envelope_id,
                "kek_id": envelope.kek_id,
                "label": envelope.label,
                "state": envelope.state,
                "created_at": envelope.created_at,
            }
            for envelope in vault.envelopes
        ],
        "operations": copy.deepcopy(vault.journal.entries),
        "journal": {
            "entries": len(vault.journal.entries),
            "head": vault.journal.head,
            "verified": not journal_problems,
        },
        "checks": copy.deepcopy(checks),
        "status": PASS if all(item["status"] == PASS for item in checks) else FAIL,
        "evidence_ref": f"repo:{DEFAULT_EVIDENCE}",
    }

    # Prove the transcript is not a key dump. The scan is exact-value, so it
    # catches accidental base64/hex material even if a field is renamed.
    serialized = canonical(evidence)
    leaked = []
    for material in secret_material:
        for value in (material.hex(), b64(material)):
            if value in serialized:
                leaked.append(value)
    check(
        checks,
        "evidence.no-key-material",
        not leaked and not any(
            key in SECRET_FIELD_NAMES for key in _all_keys(evidence)
        ),
        "the evidence transcript contains no KEK/DEK material"
        if not leaked
        else f"key material leaked in {len(leaked)} form(s)",
    )
    evidence["checks"] = copy.deepcopy(checks)
    evidence["status"] = PASS if all(item["status"] == PASS for item in checks) else FAIL
    return DrillResult(evidence=evidence, checks=copy.deepcopy(checks), secret_material=tuple(secret_material))


