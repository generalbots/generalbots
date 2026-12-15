#!/usr/bin/env python3
"""One shared pilot capacity snapshot for signup and operator status (#3772).

The signup gate and the operator capacity view must never sample the host
themselves. Both read the *same* last usable snapshot produced off the request
path. This module owns that source:

* ``CapacityProducer`` is a bounded, supervised sampler: one daemon thread per
  process samples the host on an interval, catches a failed sample and keeps the
  previous snapshot until its TTL expires;
* ``CapacityStore.latest()`` is cheap and never samples. It returns the fresh
  decision, or ``measurement_unavailable`` when the snapshot is missing or
  stale, which pauses *new* pilot onboarding but does not touch accepted
  sessions or work;
* ``PilotCapacity.signup_decision()`` and ``PilotCapacity.operator_status()``
  are the only two consumers. Tests prove they agree on decision and sample
  age, and that neither starts a competing sample.

The slot numbers remain a **provisioning estimate**. Admitted sessions,
editors and AI turns are observed separately and never multiply the estimate
into measured concurrent-user capacity.

Usage::

    python3 scripts/pilot_capacity_snapshot.py --self-test
    python3 scripts/pilot_capacity_snapshot.py sample --input host.json --out snapshot.json
    python3 scripts/pilot_capacity_snapshot.py status --snapshot snapshot.json
    python3 scripts/pilot_capacity_snapshot.py decide --snapshot snapshot.json --plan free

Exit codes: 0 allowed/pass, 1 capacity paused/decision denied, 2 unusable input.
"""

from __future__ import annotations

import argparse
import json
import math
import os
import shutil
import sys
import threading
import time
from dataclasses import dataclass
from datetime import datetime, timezone
from pathlib import Path
from typing import Any, Callable, Mapping

SCHEMA = "generalbots.pilot.capacity-snapshot/1.0"
RUNBOOK = (
    "botbook/src/10-configuration-deployment/operations/runbook-disk-and-queue.md"
)

# Same defaults as botbilling::server_capacity. Operators may tune them through
# the existing environment variables; an invalid value falls back instead of
# disabling the gate.
CPU_PAUSE_THRESHOLD = 80.0
RAM_PAUSE_THRESHOLD = 85.0
DISK_PAUSE_THRESHOLD = 90.0
RAM_PER_FREE_ACCOUNT_MB = 128.0
RAM_PER_SHARED_ACCOUNT_MB = 512.0
FREE_RAM_ALLOCATION_FRACTION = 0.70

SAMPLE_INTERVAL_SECONDS = 10.0
SNAPSHOT_TTL_SECONDS = 30.0
MAX_SNAPSHOT_TTL_SECONDS = 300.0
RETRY_AFTER_SECONDS = 300

HEALTHY = "healthy"
WARNING = "warning"
CRITICAL = "critical"
UNKNOWN = "unknown"

ALLOWED = "allowed"
PAUSED = "paused"

MEASUREMENT_UNAVAILABLE = "measurement_unavailable"
CPU_PRESSURE = "cpu_pressure"
RAM_PRESSURE = "ram_pressure"
DISK_PRESSURE = "disk_pressure"
HEALTHY_REASON = "healthy"

REASONS = (
    HEALTHY_REASON,
    CPU_PRESSURE,
    RAM_PRESSURE,
    DISK_PRESSURE,
    MEASUREMENT_UNAVAILABLE,
)
DECISIONS = (ALLOWED, PAUSED)


class CapacityError(ValueError):
    """The sample, snapshot or configuration cannot be used."""


class CapacitySampleError(CapacityError):
    """One host sample failed; the previous snapshot may still be usable."""


def _finite(value: object, where: str) -> float:
    if isinstance(value, bool) or not isinstance(value, (int, float)):
        raise CapacitySampleError(f"{where} must be a finite number")
    number = float(value)
    if not math.isfinite(number):
        raise CapacitySampleError(f"{where} must be a finite number")
    return number


def _is_number(value: object) -> bool:
    return (
        not isinstance(value, bool)
        and isinstance(value, (int, float))
        and math.isfinite(float(value))
    )


def _non_negative(value: object, where: str) -> float:
    number = _finite(value, where)
    if number < 0.0:
        raise CapacitySampleError(f"{where} must be non-negative")
    return number


def _percentage(value: object, where: str) -> float:
    number = _finite(value, where)
    if number < 0.0 or number > 100.0:
        raise CapacitySampleError(f"{where} must be between 0 and 100")
    return number


def _rounded_age(value: float | None) -> float | None:
    """Both consumers publish the same, stable sample age."""
    return None if value is None else round(float(value), 2)


def _env_number(
    env: Mapping[str, str],
    key: str,
    fallback: float,
    minimum: float,
    maximum: float,
) -> float:
    raw = env.get(key)
    if raw is None:
        return fallback
    try:
        value = float(raw.strip())
    except (AttributeError, TypeError, ValueError):
        return fallback
    if not math.isfinite(value) or not (minimum <= value <= maximum):
        return fallback
    return value


@dataclass(frozen=True)
class CapacityConfig:
    """Thresholds and snapshot lifetime, matching the deployed gate."""

    cpu_pause_threshold: float = CPU_PAUSE_THRESHOLD
    ram_pause_threshold: float = RAM_PAUSE_THRESHOLD
    disk_pause_threshold: float = DISK_PAUSE_THRESHOLD
    ram_per_free_account_mb: float = RAM_PER_FREE_ACCOUNT_MB
    ram_per_shared_account_mb: float = RAM_PER_SHARED_ACCOUNT_MB
    free_ram_allocation_fraction: float = FREE_RAM_ALLOCATION_FRACTION
    sample_interval_seconds: float = SAMPLE_INTERVAL_SECONDS
    snapshot_ttl_seconds: float = SNAPSHOT_TTL_SECONDS

    def __post_init__(self) -> None:
        problems = self.problems()
        if problems:
            raise CapacityError("; ".join(problems))

    def problems(self) -> list[str]:
        problems: list[str] = []
        for name, value in (
            ("cpu_pause_threshold", self.cpu_pause_threshold),
            ("ram_pause_threshold", self.ram_pause_threshold),
            ("disk_pause_threshold", self.disk_pause_threshold),
        ):
            if not _is_number(value) or not (0.0 <= value <= 100.0):
                problems.append(f"{name} must be a percentage between 0 and 100")
        for name, value in (
            ("ram_per_free_account_mb", self.ram_per_free_account_mb),
            ("ram_per_shared_account_mb", self.ram_per_shared_account_mb),
            ("sample_interval_seconds", self.sample_interval_seconds),
            ("snapshot_ttl_seconds", self.snapshot_ttl_seconds),
        ):
            if not _is_number(value) or value <= 0.0:
                problems.append(f"{name} must be positive")
        if not _is_number(self.free_ram_allocation_fraction) or not (
            0.0 < self.free_ram_allocation_fraction <= 1.0
        ):
            problems.append("free_ram_allocation_fraction must be in (0, 1]")
        if self.snapshot_ttl_seconds < self.sample_interval_seconds:
            problems.append("snapshot_ttl_seconds must not be shorter than the sample interval")
        if self.snapshot_ttl_seconds > MAX_SNAPSHOT_TTL_SECONDS:
            problems.append(
                f"snapshot_ttl_seconds must not exceed {MAX_SNAPSHOT_TTL_SECONDS:g}"
            )
        return problems

    @classmethod
    def from_env(cls, env: Mapping[str, str] | None = None) -> "CapacityConfig":
        source = os.environ if env is None else env
        interval = _env_number(
            source, "SAAS_CAPACITY_SAMPLE_INTERVAL_SECONDS", SAMPLE_INTERVAL_SECONDS, 1.0, 300.0
        )
        ttl = _env_number(
            source,
            "SAAS_CAPACITY_SNAPSHOT_TTL_SECONDS",
            SNAPSHOT_TTL_SECONDS,
            2.0,
            MAX_SNAPSHOT_TTL_SECONDS,
        )
        # A valid pair is required: a TTL shorter than the interval would mark
        # every snapshot stale before the next one exists. Keep the gate usable
        # rather than failing the process on one malformed environment pair.
        if ttl < interval:
            ttl = max(SNAPSHOT_TTL_SECONDS, interval)
        return cls(
            cpu_pause_threshold=_env_number(
                source, "SAAS_CPU_PAUSE_THRESHOLD", CPU_PAUSE_THRESHOLD, 0.0, 100.0
            ),
            ram_pause_threshold=_env_number(
                source, "SAAS_RAM_PAUSE_THRESHOLD", RAM_PAUSE_THRESHOLD, 0.0, 100.0
            ),
            disk_pause_threshold=_env_number(
                source, "SAAS_DISK_PAUSE_THRESHOLD", DISK_PAUSE_THRESHOLD, 0.0, 100.0
            ),
            sample_interval_seconds=interval,
            snapshot_ttl_seconds=ttl,
        )


@dataclass(frozen=True)
class HostSample:
    """One sustained host observation. It contains no account counts."""

    cpu_pct: float
    cpu_cores: int
    ram_total_gb: float
    ram_used_gb: float
    ram_free_gb: float
    disk_total_gb: float
    disk_used_gb: float
    disk_available_gb: float
    sampler_error: str | None = None

    def __post_init__(self) -> None:
        _percentage(self.cpu_pct, "cpu_pct")
        if isinstance(self.cpu_cores, bool) or not isinstance(self.cpu_cores, int):
            raise CapacitySampleError("cpu_cores must be a positive integer")
        if self.cpu_cores < 1:
            raise CapacitySampleError("cpu_cores must be a positive integer")
        for name in (
            "ram_total_gb",
            "ram_used_gb",
            "ram_free_gb",
            "disk_total_gb",
            "disk_used_gb",
            "disk_available_gb",
        ):
            _non_negative(getattr(self, name), name)
        if self.ram_used_gb > self.ram_total_gb:
            raise CapacitySampleError("ram_used_gb cannot exceed ram_total_gb")
        if self.ram_free_gb > self.ram_total_gb:
            raise CapacitySampleError("ram_free_gb cannot exceed ram_total_gb")
        if self.disk_used_gb > self.disk_total_gb:
            raise CapacitySampleError("disk_used_gb cannot exceed disk_total_gb")
        if self.disk_available_gb > self.disk_total_gb:
            raise CapacitySampleError("disk_available_gb cannot exceed disk_total_gb")
        if self.sampler_error is not None and not str(self.sampler_error).strip():
            raise CapacitySampleError("sampler_error must be a non-empty string or None")

    @property
    def ram_available_gb(self) -> float:
        return max(self.ram_total_gb - self.ram_used_gb, 0.0)

    @property
    def ram_used_pct(self) -> float:
        return (self.ram_used_gb / self.ram_total_gb * 100.0) if self.ram_total_gb else 0.0

    @property
    def disk_used_pct(self) -> float:
        return (self.disk_used_gb / self.disk_total_gb * 100.0) if self.disk_total_gb else 0.0

    @classmethod
    def from_mapping(cls, value: object) -> "HostSample":
        if not isinstance(value, Mapping):
            raise CapacitySampleError("host sample must be a JSON object")
        error = value.get("sampler_error")
        if error not in (None, ""):
            raise CapacitySampleError(str(error))
        required = (
            "cpu_pct",
            "ram_total_gb",
            "ram_used_gb",
            "ram_free_gb",
            "disk_total_gb",
            "disk_used_gb",
        )
        missing = [key for key in required if key not in value]
        if missing:
            raise CapacitySampleError(
                "host sample is missing " + ", ".join(missing)
            )
        disk_total = _non_negative(value["disk_total_gb"], "disk_total_gb")
        disk_used = _non_negative(value["disk_used_gb"], "disk_used_gb")
        disk_available = _non_negative(
            value.get("disk_available_gb", disk_total - disk_used),
            "disk_available_gb",
        )
        cores = value.get("cpu_cores", os.cpu_count() or 1)
        if isinstance(cores, bool) or not isinstance(cores, int):
            raise CapacitySampleError("cpu_cores must be a positive integer")
        return cls(
            cpu_pct=_percentage(value["cpu_pct"], "cpu_pct"),
            cpu_cores=cores,
            ram_total_gb=_non_negative(value["ram_total_gb"], "ram_total_gb"),
            ram_used_gb=_non_negative(value["ram_used_gb"], "ram_used_gb"),
            ram_free_gb=_non_negative(value["ram_free_gb"], "ram_free_gb"),
            disk_total_gb=disk_total,
            disk_used_gb=disk_used,
            disk_available_gb=disk_available,
        )

    @classmethod
    def from_dict(cls, value: object) -> "HostSample":
        return cls.from_mapping(value)

    def to_dict(self) -> dict[str, Any]:
        return {
            "cpu_pct": round(self.cpu_pct, 4),
            "cpu_cores": self.cpu_cores,
            "ram_total_gb": round(self.ram_total_gb, 4),
            "ram_used_gb": round(self.ram_used_gb, 4),
            "ram_free_gb": round(self.ram_free_gb, 4),
            "ram_available_gb": round(self.ram_available_gb, 4),
            "disk_total_gb": round(self.disk_total_gb, 4),
            "disk_used_gb": round(self.disk_used_gb, 4),
            "disk_available_gb": round(self.disk_available_gb, 4),
        }

    def server_view(self) -> dict[str, Any]:
        return {
            "cpu_cores": self.cpu_cores,
            "cpu_usage_pct": round(self.cpu_pct, 2),
            "ram_total_gb": round(self.ram_total_gb, 2),
            "ram_used_gb": round(self.ram_used_gb, 2),
            "ram_available_gb": round(self.ram_available_gb, 2),
            "disk_total_gb": round(self.disk_total_gb, 2),
            "disk_used_gb": round(self.disk_used_gb, 2),
            "disk_available_gb": round(self.disk_available_gb, 2),
        }


@dataclass(frozen=True)
class ProvisioningEstimate:
    """Free/shared slots derived from the snapshot; never concurrent users."""

    raw_free_slots: int
    raw_shared_slots: int
    available_free_slots: int
    available_shared_slots: int
    allocatable_ram_mb: float
    unit: str = "provisioning_estimate"
    measured: bool = False

    @classmethod
    def from_sample(cls, sample: HostSample, config: CapacityConfig) -> "ProvisioningEstimate":
        allocatable_mb = (
            sample.ram_free_gb * 1024.0 * config.free_ram_allocation_fraction
        )
        raw_free = int(allocatable_mb / config.ram_per_free_account_mb)
        raw_shared = int(allocatable_mb / config.ram_per_shared_account_mb)
        return cls(
            raw_free_slots=raw_free,
            raw_shared_slots=raw_shared,
            available_free_slots=raw_free,
            available_shared_slots=raw_shared,
            allocatable_ram_mb=allocatable_mb,
        )

    def observed(self, load: "ObservedLoad") -> "ProvisioningEstimate":
        return ProvisioningEstimate(
            raw_free_slots=self.raw_free_slots,
            raw_shared_slots=self.raw_shared_slots,
            available_free_slots=max(
                self.raw_free_slots - max(load.active_free_accounts, 0), 0
            ),
            available_shared_slots=max(
                self.raw_shared_slots - max(load.active_shared_accounts, 0), 0
            ),
            allocatable_ram_mb=self.allocatable_ram_mb,
            unit=self.unit,
            measured=self.measured,
        )

    def to_dict(self) -> dict[str, Any]:
        return {
            "unit": self.unit,
            "measured": self.measured,
            "allocatable_ram_mb": round(self.allocatable_ram_mb, 2),
            "raw_free_slots": self.raw_free_slots,
            "raw_shared_slots": self.raw_shared_slots,
            "available_free_slots": self.available_free_slots,
            "available_shared_slots": self.available_shared_slots,
        }

    @classmethod
    def from_dict(cls, value: object) -> "ProvisioningEstimate":
        if not isinstance(value, Mapping):
            raise CapacityError("saas_capacity must be an object")
        try:
            return cls(
                raw_free_slots=int(value["raw_free_slots"]),
                raw_shared_slots=int(value["raw_shared_slots"]),
                available_free_slots=int(value["available_free_slots"]),
                available_shared_slots=int(value["available_shared_slots"]),
                allocatable_ram_mb=_non_negative(
                    value["allocatable_ram_mb"], "allocatable_ram_mb"
                ),
            )
        except (KeyError, TypeError, ValueError) as error:
            raise CapacityError(f"invalid saas_capacity: {error}") from error


@dataclass(frozen=True)
class ObservedLoad:
    """Observed provisioning counts. These never change the slot basis."""

    active_free_accounts: int = 0
    active_shared_accounts: int = 0
    admitted_active_sessions: int = 0
    admitted_editors: int = 0
    admitted_ai_turns: int = 0

    def __post_init__(self) -> None:
        for name in (
            "active_free_accounts",
            "active_shared_accounts",
            "admitted_active_sessions",
            "admitted_editors",
            "admitted_ai_turns",
        ):
            value = getattr(self, name)
            if isinstance(value, bool) or not isinstance(value, int) or value < 0:
                raise CapacityError(f"{name} must be a non-negative integer")


@dataclass(frozen=True)
class CapacitySnapshot:
    sampled_at: float
    ttl_seconds: float
    decision: str
    reason: str
    reasons: tuple[str, ...]
    capacity_health: str
    pressure_index: float
    sample: HostSample
    provisioning: ProvisioningEstimate

    def age_seconds(self, now: float) -> float:
        return max(float(now) - float(self.sampled_at), 0.0)

    def is_fresh(self, now: float) -> bool:
        return self.age_seconds(now) <= self.ttl_seconds

    def to_dict(self) -> dict[str, Any]:
        return {
            "schema": SCHEMA,
            "sampled_at": round(float(self.sampled_at), 3),
            "ttl_seconds": round(float(self.ttl_seconds), 3),
            "decision": self.decision,
            "reason": self.reason,
            "reasons": list(self.reasons),
            "capacity_health": self.capacity_health,
            "pressure_index": round(self.pressure_index, 2),
            "sample": self.sample.to_dict(),
            "server": self.sample.server_view(),
            "saas_capacity": self.provisioning.to_dict(),
        }

    @classmethod
    def from_dict(cls, value: object) -> "CapacitySnapshot":
        if not isinstance(value, Mapping):
            raise CapacityError("snapshot must be a JSON object")
        if value.get("schema") not in (None, SCHEMA):
            raise CapacityError(f"snapshot schema must be {SCHEMA}")
        decision = value.get("decision")
        reason = value.get("reason")
        if decision not in DECISIONS:
            raise CapacityError("snapshot decision must be allowed or paused")
        if reason not in REASONS:
            raise CapacityError(f"snapshot reason is not a known code: {reason!r}")
        reasons = value.get("reasons")
        if not isinstance(reasons, list) or any(item not in REASONS for item in reasons):
            raise CapacityError("snapshot reasons must be known reason codes")
        health = value.get("capacity_health")
        if health not in (HEALTHY, WARNING, CRITICAL, UNKNOWN):
            raise CapacityError("snapshot capacity_health is not known")
        try:
            sampled_at = _finite(value["sampled_at"], "sampled_at")
            ttl_seconds = _non_negative(value["ttl_seconds"], "ttl_seconds")
            pressure = _non_negative(value["pressure_index"], "pressure_index")
        except KeyError as error:
            raise CapacityError(f"snapshot is missing {error.args[0]}") from error
        return cls(
            sampled_at=sampled_at,
            ttl_seconds=ttl_seconds,
            decision=str(decision),
            reason=str(reason),
            reasons=tuple(str(item) for item in reasons),
            capacity_health=str(health),
            pressure_index=pressure,
            sample=HostSample.from_dict(value.get("sample")),
            provisioning=ProvisioningEstimate.from_dict(value.get("saas_capacity")),
        )


def build_snapshot(
    sample: HostSample,
    sampled_at: float,
    config: CapacityConfig,
) -> CapacitySnapshot:
    """Evaluate one host sample. The snapshot is immutable once published."""
    if sample.sampler_error:
        raise CapacitySampleError(sample.sampler_error)
    ram_pct = sample.ram_used_pct
    disk_pct = sample.disk_used_pct
    reasons: list[str] = []
    if sample.cpu_pct >= config.cpu_pause_threshold:
        reasons.append(CPU_PRESSURE)
    if ram_pct >= config.ram_pause_threshold:
        reasons.append(RAM_PRESSURE)
    if disk_pct >= config.disk_pause_threshold:
        reasons.append(DISK_PRESSURE)
    if reasons:
        decision = PAUSED
        reason = reasons[0]
    else:
        decision = ALLOWED
        reasons = [HEALTHY_REASON]
        reason = HEALTHY_REASON
    pressure_index = sample.cpu_pct * 0.30 + ram_pct * 0.50 + disk_pct * 0.20
    if decision == PAUSED:
        health = CRITICAL
    elif pressure_index < 60.0:
        health = HEALTHY
    elif pressure_index < 80.0:
        health = WARNING
    else:
        health = CRITICAL
    return CapacitySnapshot(
        sampled_at=float(sampled_at),
        ttl_seconds=config.snapshot_ttl_seconds,
        decision=decision,
        reason=reason,
        reasons=tuple(reasons),
        capacity_health=health,
        pressure_index=pressure_index,
        sample=sample,
        provisioning=ProvisioningEstimate.from_sample(sample, config),
    )


@dataclass(frozen=True)
class CapacityView:
    """The cheap read both consumers use. It never samples the host."""

    snapshot: CapacitySnapshot | None
    decision: str
    reason: str
    reasons: tuple[str, ...]
    sample_age_seconds: float | None
    last_sample_error: str | None = None
    source: str = "shared_snapshot"

    @property
    def signups_allowed(self) -> bool:
        return self.decision == ALLOWED

    @property
    def capacity_health(self) -> str:
        if self.snapshot is None:
            return UNKNOWN
        return self.snapshot.capacity_health

    def operator_status(self, load: ObservedLoad | None = None) -> dict[str, Any]:
        load = load or ObservedLoad()
        estimate = (
            self.snapshot.provisioning.observed(load)
            if self.snapshot is not None
            else None
        )
        status: dict[str, Any] = {
            "source": self.source,
            "sample_age_seconds": (
                _rounded_age(self.sample_age_seconds)
                if self.sample_age_seconds is not None
                else None
            ),
            "decision": self.decision,
            "reason": self.reason,
            "reasons": list(self.reasons),
            "capacity_health": self.capacity_health,
            "runbook": RUNBOOK,
            "last_sample_error": self.last_sample_error,
            "server": self.snapshot.sample.server_view() if self.snapshot else None,
            "saas_capacity": {
                "unit": "provisioning_estimate",
                "measured": False,
                "available_free_slots": (
                    estimate.available_free_slots if estimate else None
                ),
                "available_shared_slots": (
                    estimate.available_shared_slots if estimate else None
                ),
                "raw_free_slots": estimate.raw_free_slots if estimate else None,
                "raw_shared_slots": estimate.raw_shared_slots if estimate else None,
                "pressure_index": (
                    round(self.snapshot.pressure_index, 2) if self.snapshot else None
                ),
                "new_signups_allowed": self.signups_allowed,
            },
            "observed_load": {
                "active_free_accounts": load.active_free_accounts,
                "active_shared_accounts": load.active_shared_accounts,
                "admitted_active_sessions": load.admitted_active_sessions,
                "admitted_editors": load.admitted_editors,
                "admitted_ai_turns": load.admitted_ai_turns,
                "note": (
                    "Observed separately from the provisioning estimate; these "
                    "counts do not become concurrent-user capacity."
                ),
            },
            "existing_work": "unaffected: the signup gate never drains accepted sessions or writes",
        }
        return status


class CapacityStore:
    """Process-local, single-writer snapshot store. Reads are lock-cheap."""

    def __init__(
        self,
        config: CapacityConfig | None = None,
        clock: Callable[[], float] | None = None,
    ) -> None:
        self.config = config or CapacityConfig.from_env()
        self._clock = clock or time.monotonic
        self._lock = threading.Lock()
        self._snapshot: CapacitySnapshot | None = None
        self._last_sample_error: str | None = None
        self._failed_samples = 0

    def publish(
        self,
        sample: HostSample,
        sampled_at: float | None = None,
    ) -> CapacitySnapshot:
        at = (
            _finite(self._clock(), "clock")
            if sampled_at is None
            else _finite(sampled_at, "sampled_at")
        )
        snapshot = build_snapshot(sample, at, self.config)
        with self._lock:
            self._snapshot = snapshot
            self._last_sample_error = None
        return snapshot

    def restore(self, snapshot: CapacitySnapshot) -> None:
        with self._lock:
            self._snapshot = snapshot
            self._last_sample_error = None

    def record_failure(self, error: BaseException | str) -> None:
        message = str(error).strip() or type(error).__name__
        with self._lock:
            self._last_sample_error = message
            self._failed_samples += 1

    @property
    def failed_samples(self) -> int:
        with self._lock:
            return self._failed_samples

    def latest(self, now: float | None = None) -> CapacityView:
        at = (
            _finite(self._clock(), "clock")
            if now is None
            else _finite(now, "now")
        )
        with self._lock:
            snapshot = self._snapshot
            last_error = self._last_sample_error
        if snapshot is None:
            return CapacityView(
                snapshot=None,
                decision=PAUSED,
                reason=MEASUREMENT_UNAVAILABLE,
                reasons=(MEASUREMENT_UNAVAILABLE,),
                sample_age_seconds=None,
                last_sample_error=last_error,
            )
        age = snapshot.age_seconds(at)
        if not snapshot.is_fresh(at):
            return CapacityView(
                snapshot=snapshot,
                decision=PAUSED,
                reason=MEASUREMENT_UNAVAILABLE,
                reasons=(MEASUREMENT_UNAVAILABLE,),
                sample_age_seconds=age,
                last_sample_error=last_error,
            )
        return CapacityView(
            snapshot=snapshot,
            decision=snapshot.decision,
            reason=snapshot.reason,
            reasons=snapshot.reasons,
            sample_age_seconds=age,
            last_sample_error=last_error,
        )


@dataclass(frozen=True)
class SignupDecision:
    allowed: bool
    plan: str
    reason: str
    capacity_health: str
    sample_age_seconds: float | None
    retry_after_seconds: int
    status_code: int
    body: dict[str, Any]

    def to_dict(self) -> dict[str, Any]:
        return {
            "allowed": self.allowed,
            "plan": self.plan,
            "reason": self.reason,
            "capacity_health": self.capacity_health,
            "sample_age_seconds": self.sample_age_seconds,
            "retry_after_seconds": self.retry_after_seconds,
            "status_code": self.status_code,
            "body": self.body,
        }


class PilotCapacity:
    """The only facade signup and the operator panel are allowed to call."""

    def __init__(self, store: CapacityStore) -> None:
        self.store = store

    def signup_decision(
        self,
        plan: str = "free",
        now: float | None = None,
        load: ObservedLoad | None = None,
    ) -> SignupDecision:
        plan = (plan or "free").strip().lower()
        view = self.store.latest(now)
        sample_age = _rounded_age(view.sample_age_seconds)
        if plan not in ("free", "shared"):
            return SignupDecision(
                allowed=True,
                plan=plan,
                reason="plan_not_gated",
                capacity_health=view.capacity_health,
                sample_age_seconds=sample_age,
                retry_after_seconds=0,
                status_code=200,
                body={},
            )
        if view.signups_allowed:
            return SignupDecision(
                allowed=True,
                plan=plan,
                reason=HEALTHY_REASON,
                capacity_health=view.capacity_health,
                sample_age_seconds=sample_age,
                retry_after_seconds=0,
                status_code=200,
                body={},
            )
        load = load or ObservedLoad()
        estimate = view.snapshot.provisioning.observed(load) if view.snapshot else None
        age_text = (
            f"{view.sample_age_seconds:.1f}s"
            if view.sample_age_seconds is not None
            else "no sample"
        )
        if view.reason == MEASUREMENT_UNAVAILABLE:
            message = (
                f"{plan} plan temporarily unavailable: capacity measurement "
                f"is unavailable ({age_text}). Please try again later."
            )
        else:
            sample = view.snapshot.sample if view.snapshot else None
            metrics = (
                f"cpu {sample.cpu_pct:.0f}%, memory {sample.ram_used_pct:.0f}%, "
                f"disk {sample.disk_used_pct:.0f}%"
                if sample
                else "host pressure"
            )
            message = (
                f"{plan} plan temporarily unavailable ({metrics}). "
                "Please try again later."
            )
        body = {
            "error": "server_at_capacity",
            "message": message,
            "reason": view.reason,
            "reasons": list(view.reasons),
            "capacity_health": view.capacity_health,
            "sample_age_seconds": sample_age,
            "retry_after_seconds": RETRY_AFTER_SECONDS,
            "provisioning_estimate": (
                {
                    "unit": "provisioning_estimate",
                    "available_free_slots": estimate.available_free_slots,
                    "available_shared_slots": estimate.available_shared_slots,
                }
                if estimate
                else None
            ),
        }
        return SignupDecision(
            allowed=False,
            plan=plan,
            reason=view.reason,
            capacity_health=view.capacity_health,
            sample_age_seconds=sample_age,
            retry_after_seconds=RETRY_AFTER_SECONDS,
            status_code=503,
            body=body,
        )

    def operator_status(
        self,
        now: float | None = None,
        load: ObservedLoad | None = None,
    ) -> dict[str, Any]:
        return self.store.latest(now).operator_status(load)


class CapacityProducer:
    """One bounded, supervised off-request sampler per process."""

    def __init__(
        self,
        store: CapacityStore,
        sampler: Callable[[], HostSample],
        interval_seconds: float | None = None,
        clock: Callable[[], float] | None = None,
    ) -> None:
        self.store = store
        self._sampler = sampler
        self._interval = (
            store.config.sample_interval_seconds
            if interval_seconds is None
            else interval_seconds
        )
        if not math.isfinite(self._interval) or self._interval <= 0.0:
            raise CapacityError("producer interval must be positive")
        self._clock = clock or time.monotonic
        self._lock = threading.Lock()
        self._stop = threading.Event()
        self._thread: threading.Thread | None = None
        self.samples = 0
        self.failures = 0

    def start(self) -> bool:
        """Start once; a second call is a no-op instead of a second sampler."""
        with self._lock:
            if self._thread is not None and self._thread.is_alive():
                return False
            self._stop.clear()
            self._thread = threading.Thread(
                target=self._run,
                name="pilot-capacity-sampler",
                daemon=True,
            )
            self._thread.start()
            return True

    def sample_once(self) -> bool:
        """Take exactly one sample. Used by the supervised loop and tests."""
        try:
            sample = self._sampler()
            if not isinstance(sample, HostSample):
                raise CapacitySampleError("sampler did not return a HostSample")
            self.store.publish(sample, sampled_at=self._clock())
            self.samples += 1
            return True
        except Exception as error:  # one bad sample must not kill the producer
            self.store.record_failure(error)
            self.failures += 1
            return False

    def _run(self) -> None:
        while not self._stop.is_set():
            self.sample_once()
            if self._stop.wait(self._interval):
                break

    def stop(self, timeout: float = 2.0) -> None:
        self._stop.set()
        with self._lock:
            thread = self._thread
        if thread is not None and thread.is_alive():
            thread.join(timeout)


def _read_cpu_times() -> tuple[float, float]:
    try:
        line = Path("/proc/stat").read_text(encoding="utf-8").splitlines()[0]
    except (OSError, IndexError) as error:
        raise CapacitySampleError(f"cannot read /proc/stat: {error}") from error
    parts = line.split()
    if not parts or parts[0] != "cpu":
        raise CapacitySampleError("/proc/stat has no aggregate cpu line")
    values = [float(value) for value in parts[1:] if value]
    if len(values) < 2:
        raise CapacitySampleError("/proc/stat cpu line is incomplete")
    idle = values[3] + values[4] if len(values) > 4 else values[3]
    total = sum(values)
    return idle, total


def sustained_cpu_pct(window_seconds: float = 1.5, samples: int = 3) -> float:
    """Rust's three-sample sustained CPU measurement, without sysinfo."""
    if window_seconds <= 0.0 or samples < 2:
        raise CapacitySampleError("cpu window must be positive with at least two samples")
    interval = window_seconds / (samples - 1)
    previous_idle, previous_total = _read_cpu_times()
    values: list[float] = []
    for _ in range(samples - 1):
        time.sleep(interval)
        idle, total = _read_cpu_times()
        idle_delta = max(idle - previous_idle, 0.0)
        total_delta = max(total - previous_total, 0.0)
        values.append(
            0.0 if total_delta == 0.0 else (1.0 - idle_delta / total_delta) * 100.0
        )
        previous_idle, previous_total = idle, total
    return sum(values) / len(values)


def _read_meminfo_gb() -> tuple[float, float, float]:
    try:
        raw = Path("/proc/meminfo").read_text(encoding="utf-8").splitlines()
    except OSError as error:
        raise CapacitySampleError(f"cannot read /proc/meminfo: {error}") from error
    values: dict[str, float] = {}
    for line in raw:
        key, _, rest = line.partition(":")
        fields = rest.split()
        if fields:
            try:
                values[key] = float(fields[0]) / 1024.0 / 1024.0
            except ValueError:
                continue
    total = values.get("MemTotal")
    free = values.get("MemFree")
    if total is None or free is None:
        raise CapacitySampleError("/proc/meminfo is missing MemTotal or MemFree")
    available = values.get("MemAvailable", free)
    used = max(total - available, 0.0)
    return total, used, free


def read_host_sample(cpu_window_seconds: float = 1.5) -> HostSample:
    """Live Linux host sample. Only the producer/CLI calls this."""
    cpu_pct = sustained_cpu_pct(cpu_window_seconds)
    ram_total, ram_used, ram_free = _read_meminfo_gb()
    try:
        disk = shutil.disk_usage("/")
    except OSError as error:
        raise CapacitySampleError(f"cannot read root filesystem: {error}") from error
    gib = 1024.0 * 1024.0 * 1024.0
    return HostSample(
        cpu_pct=cpu_pct,
        cpu_cores=os.cpu_count() or 1,
        ram_total_gb=ram_total,
        ram_used_gb=ram_used,
        ram_free_gb=ram_free,
        disk_total_gb=disk.total / gib,
        disk_used_gb=disk.used / gib,
        disk_available_gb=disk.free / gib,
    )


# ---------------------------------------------------------------------------
# Self-test: missing, fresh, stale, pressure, shared reads, estimate and CLI.
# ---------------------------------------------------------------------------
def _fixture_sample(**overrides: Any) -> HostSample:
    values: dict[str, Any] = {
        "cpu_pct": 20.0,
        "cpu_cores": 4,
        "ram_total_gb": 16.0,
        "ram_used_gb": 6.0,
        "ram_free_gb": 10.0,
        "disk_total_gb": 100.0,
        "disk_used_gb": 50.0,
        "disk_available_gb": 50.0,
    }
    values.update(overrides)
    return HostSample(**values)


def self_test() -> int:
    checks = 0
    failures: list[str] = []

    def expect(name: str, condition: bool) -> None:
        nonlocal checks
        checks += 1
        if not condition:
            failures.append(name)

    config = CapacityConfig(snapshot_ttl_seconds=30.0, sample_interval_seconds=10.0)
    now = 1_800_000_000.0
    store = CapacityStore(config, clock=lambda: now)
    service = PilotCapacity(store)

    missing = service.signup_decision("free", now=now)
    missing_status = service.operator_status(now=now)
    expect("missing snapshot pauses signup", not missing.allowed)
    expect("missing snapshot names measurement_unavailable",
           missing.reason == MEASUREMENT_UNAVAILABLE)
    expect("missing snapshot has no age", missing.sample_age_seconds is None)
    expect("operator agrees snapshot missing",
           missing_status["decision"] == PAUSED
           and missing_status["reason"] == MEASUREMENT_UNAVAILABLE)

    store.publish(_fixture_sample(), sampled_at=now)
    fresh = service.signup_decision("free", now=now + 2.0)
    fresh_status = service.operator_status(now=now + 2.0)
    expect("fresh snapshot allows signup", fresh.allowed)
    expect("fresh signup age is 2s", fresh.sample_age_seconds == 2.0)
    expect("operator reports the same age",
           fresh_status["sample_age_seconds"] == fresh.sample_age_seconds)
    expect("operator reports the same decision allowed",
           fresh_status["decision"] == ALLOWED)

    stale = service.signup_decision("free", now=now + 31.0)
    stale_status = service.operator_status(now=now + 31.0)
    expect("stale snapshot pauses signup", not stale.allowed)
    expect("stale signup names measurement_unavailable",
           stale.reason == MEASUREMENT_UNAVAILABLE)
    expect("stale age agrees", stale_status["sample_age_seconds"] == 31.0)
    expect("stale operator retains last sample", stale_status["server"] is not None)

    for field, reason in (
        ("cpu_pct", CPU_PRESSURE),
        ("ram_used_gb", RAM_PRESSURE),
        ("disk_used_gb", DISK_PRESSURE),
    ):
        overrides = {field: 95.0}
        if field == "ram_used_gb":
            overrides["ram_used_gb"] = 14.0
        if field == "disk_used_gb":
            overrides["disk_used_gb"] = 96.0
        pressure_store = CapacityStore(config, clock=lambda: now)
        pressure_store.publish(_fixture_sample(**overrides), sampled_at=now)
        decision = PilotCapacity(pressure_store).signup_decision("free", now=now)
        expect(f"{reason} pauses signup", not decision.allowed)
        expect(f"{reason} is the reported reason", decision.reason == reason)

    estimate_store = CapacityStore(config, clock=lambda: now)
    estimate_store.publish(_fixture_sample(), sampled_at=now)
    load = ObservedLoad(
        active_free_accounts=4,
        active_shared_accounts=2,
        admitted_active_sessions=9,
        admitted_editors=3,
        admitted_ai_turns=5,
    )
    status = PilotCapacity(estimate_store).operator_status(now=now, load=load)
    capacity = status["saas_capacity"]
    expect("slots are labelled provisioning estimate",
           capacity["unit"] == "provisioning_estimate" and capacity["measured"] is False)
    expect("free slots subtract active free accounts",
           capacity["available_free_slots"] == 52)
    expect("shared slots subtract active shared accounts",
           capacity["available_shared_slots"] == 12)
    expect("admitted sessions are observed separately",
           status["observed_load"]["admitted_active_sessions"] == 9)
    other_load = ObservedLoad(
        active_free_accounts=4,
        active_shared_accounts=2,
        admitted_active_sessions=0,
        admitted_editors=0,
        admitted_ai_turns=0,
    )
    other = PilotCapacity(estimate_store).operator_status(now=now, load=other_load)
    expect("sessions/editors/AI do not change the slot estimate",
           other["saas_capacity"]["available_free_slots"] == 52
           and other["saas_capacity"]["available_shared_slots"] == 12)

    restarted = CapacitySnapshot.from_dict(
        estimate_store.latest(now).snapshot.to_dict()  # type: ignore[union-attr]
    )
    expect("snapshot round-trips through JSON", restarted.decision == ALLOWED)

    class CountingSampler:
        def __init__(self) -> None:
            self.calls = 0
            self.sampled = threading.Event()

        def __call__(self) -> HostSample:
            self.calls += 1
            self.sampled.set()
            return _fixture_sample()

    sampler = CountingSampler()
    producer_store = CapacityStore(config, clock=lambda: now)
    producer = CapacityProducer(producer_store, sampler, interval_seconds=60.0,
                                clock=lambda: now)
    producer_service = PilotCapacity(producer_store)
    for _ in range(20):
        producer_service.signup_decision("free", now=now)
        producer_service.operator_status(now=now)
    expect("signup and operator status never sample in-request", sampler.calls == 0)
    expect("producer starts once", producer.start() is True and producer.start() is False)
    expect("producer takes one sample", sampler.sampled.wait(2.0) and sampler.calls == 1)
    producer.stop()
    expect("producer samples are published", producer.samples == 1)

    failing_store = CapacityStore(config, clock=lambda: now)
    failing_store.publish(_fixture_sample(), sampled_at=now)
    failing_store.record_failure("synthetic sampler failure")
    before_ttl = failing_store.latest(now + 1.0)
    after_ttl = failing_store.latest(now + 31.0)
    expect("failed sample keeps the previous snapshot until TTL",
           before_ttl.signups_allowed)
    expect("failed sample is visible to the operator",
           before_ttl.last_sample_error == "synthetic sampler failure")
    expect("failed sample pauses after TTL", not after_ttl.signups_allowed)

    try:
        HostSample.from_mapping({"cpu_pct": 10.0})
    except CapacitySampleError:
        expect("partial host sample is rejected", True)
    else:
        expect("partial host sample is rejected", False)

    partial = CapacityConfig.from_env({
        "SAAS_CPU_PAUSE_THRESHOLD": "not-a-number",
        "SAAS_RAM_PAUSE_THRESHOLD": "140",
        "SAAS_CAPACITY_SNAPSHOT_TTL_SECONDS": "1",
    })
    expect("invalid threshold falls back",
           partial.cpu_pause_threshold == CPU_PAUSE_THRESHOLD)
    expect("out-of-range threshold falls back",
           partial.ram_pause_threshold == RAM_PAUSE_THRESHOLD)
    expect("too-short TTL falls back a usable configuration",
           partial.snapshot_ttl_seconds >= partial.sample_interval_seconds)

    if failures:
        print(f"pilot capacity snapshot self-test: FAIL ({len(failures)}/{checks})")
        for failure in failures:
            print(f"  - {failure}")
        return 1
    print(f"pilot capacity snapshot self-test: PASS ({checks}/{checks})")
    return 0


# ---------------------------------------------------------------------------
# CLI
# ---------------------------------------------------------------------------
def _load_json(path: str) -> object:
    try:
        return json.loads(Path(path).read_text(encoding="utf-8"))
    except OSError as error:
        raise CapacityError(f"cannot read {path}: {error}") from error
    except json.JSONDecodeError as error:
        raise CapacityError(f"{path}: {error}") from error


def _parse_instant(value: str | None) -> float:
    if value is None:
        return time.time()
    try:
        return float(value)
    except ValueError:
        pass
    try:
        parsed = datetime.fromisoformat(value.replace("Z", "+00:00"))
    except ValueError as error:
        raise CapacityError(f"time must be epoch seconds or ISO-8601: {value}") from error
    if parsed.tzinfo is None:
        parsed = parsed.replace(tzinfo=timezone.utc)
    return parsed.astimezone(timezone.utc).timestamp()


def _write_json(path: str, value: object) -> None:
    target = Path(path)
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text(json.dumps(value, indent=2, sort_keys=True) + "\n", encoding="utf-8")


def _load_observed(args: argparse.Namespace) -> ObservedLoad:
    return ObservedLoad(
        active_free_accounts=args.active_free,
        active_shared_accounts=args.active_shared,
        admitted_active_sessions=args.admitted_sessions,
        admitted_editors=args.admitted_editors,
        admitted_ai_turns=args.admitted_ai_turns,
    )


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--self-test", action="store_true", help="prove fresh/stale/pressure agree")
    sub = parser.add_subparsers(dest="command")

    sample_parser = sub.add_parser("sample", help="publish one host sample as a snapshot")
    sample_parser.add_argument("--input", help="JSON host sample; default reads the live host")
    sample_parser.add_argument("--out", help="write the snapshot JSON here")
    sample_parser.add_argument("--now", help="sample timestamp (epoch seconds or ISO-8601)")

    status_parser = sub.add_parser("status", help="operator view from one snapshot")
    status_parser.add_argument("--snapshot", required=True)
    status_parser.add_argument("--now", help="evaluation time (epoch seconds or ISO-8601)")
    status_parser.add_argument("--json", action="store_true", help="print operator JSON")

    decide_parser = sub.add_parser("decide", help="signup decision from the same snapshot")
    decide_parser.add_argument("--snapshot", required=True)
    decide_parser.add_argument("--plan", default="free")
    decide_parser.add_argument("--now", help="evaluation time (epoch seconds or ISO-8601)")
    decide_parser.add_argument("--json", action="store_true")

    for command in (status_parser, decide_parser):
        command.add_argument("--active-free", type=int, default=0)
        command.add_argument("--active-shared", type=int, default=0)
        command.add_argument("--admitted-sessions", type=int, default=0)
        command.add_argument("--admitted-editors", type=int, default=0)
        command.add_argument("--admitted-ai-turns", type=int, default=0)

    args = parser.parse_args(argv)
    if args.self_test:
        return self_test()

    try:
        if args.command == "sample":
            sample = (
                HostSample.from_mapping(_load_json(args.input))
                if args.input
                else read_host_sample()
            )
            store = CapacityStore(CapacityConfig.from_env())
            snapshot = store.publish(sample, sampled_at=_parse_instant(args.now))
            payload = snapshot.to_dict()
            if args.out:
                _write_json(args.out, payload)
                print(f"wrote capacity snapshot to {args.out}")
            else:
                print(json.dumps(payload, indent=2, sort_keys=True))
            return 0

        if args.command in ("status", "decide"):
            snapshot = CapacitySnapshot.from_dict(_load_json(args.snapshot))
            config = CapacityConfig.from_env()
            store = CapacityStore(config)
            store.restore(snapshot)
            service = PilotCapacity(store)
            now = _parse_instant(args.now)
            load = _load_observed(args)
            if args.command == "status":
                payload = service.operator_status(now=now, load=load)
                if args.json:
                    print(json.dumps(payload, indent=2, sort_keys=True))
                else:
                    age = payload["sample_age_seconds"]
                    print(
                        f"pilot capacity: {payload['decision'].upper()} "
                        f"reason={payload['reason']} "
                        f"age={age if age is not None else 'none'}s "
                        f"health={payload['capacity_health']}"
                    )
                    capacity = payload["saas_capacity"]
                    print(
                        "  provisioning estimate: "
                        f"free={capacity['available_free_slots']} "
                        f"shared={capacity['available_shared_slots']} "
                        f"(unit={capacity['unit']})"
                    )
                    if payload["last_sample_error"]:
                        print(f"  last sample error: {payload['last_sample_error']}")
                return 0 if payload["decision"] == ALLOWED else 1
            decision = service.signup_decision(plan=args.plan, now=now, load=load)
            if args.json:
                print(json.dumps(decision.to_dict(), indent=2, sort_keys=True))
            else:
                verdict = "ALLOW" if decision.allowed else "DENY"
                print(f"{verdict} {decision.reason} (age={decision.sample_age_seconds})")
            return 0 if decision.allowed else 1
    except CapacityError as error:
        print(f"error: {error}", file=sys.stderr)
        return 2

    parser.print_usage(sys.stderr)
    print("error: choose sample, status or decide (or --self-test)", file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main())
