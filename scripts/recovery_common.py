#!/usr/bin/env python3
"""Shared pieces of the recovery and incident checklists (#3586, #3587).

Both executable checklists read the same declarative objectives and probe the
same real health surfaces, so the parsing, the payload shapes and the status
classification live here instead of being copied twice.

The fixture HTTP server lives in ``recovery_fixture.py``; this module stays
import-light so a contract check needs neither a socket nor a thread.
"""

from __future__ import annotations

import json
import re
import time
import urllib.error
import urllib.request
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any, Callable

from slo_common import parse_simple_yaml

ROOT = Path(__file__).resolve().parents[1]
DEFAULT_OBJECTIVES = ROOT / "ops" / "recovery-objectives.yaml"

REQUIRED_FIELDS = ("service", "endpoint", "probe", "healthy", "rto_minutes", "runbook")
OBJECTIVE_PREFIX = "objective."
HEALTHY, DEGRADED, FAILED = "healthy", "degraded", "failed"


class ChecklistError(RuntimeError):
    """A checklist step was attempted out of order or without its evidence."""


@dataclass(frozen=True)
class Objective:
    """One recovery objective: surface, field, deadline and rehearsal."""

    id: str
    service: str
    endpoint: str
    probe: str
    healthy: tuple[str, ...]
    degraded: tuple[str, ...]
    rto_minutes: int
    rpo_minutes: int
    runbook: str
    rehearsal: str = ""
    tier: int = 2

    @property
    def rto_ms(self) -> int:
        return self.rto_minutes * 60_000

    @property
    def needs_authentication(self) -> bool:
        return self.endpoint.startswith("/api/") and self.endpoint != "/api/health"


@dataclass
class Observation:
    """One HTTP read of a health surface, including failures."""

    path: str
    status: int
    body: str
    elapsed_ms: float
    error: str = ""
    json: Any = field(default=None)


@dataclass
class Verdict:
    """Classification of one observation against one objective."""

    state: str
    value: str
    detail: str


def _csv(value: Any) -> tuple[str, ...]:
    if value is None:
        return ()
    return tuple(part.strip() for part in str(value).split(",") if part.strip())


def load_objectives(path: Path = DEFAULT_OBJECTIVES) -> list[Objective]:
    """Load the flat ``objective.<id>.<key>`` map into ordered objectives."""
    text = path.read_text(encoding="utf-8")
    try:
        import yaml  # type: ignore[import-not-found]
    except ImportError:
        raw = parse_simple_yaml(text)
    else:
        loaded = yaml.safe_load(text)
        if not isinstance(loaded, dict):
            raise ValueError(f"{path} must be a mapping at the top level")
        raw = loaded

    grouped: dict[str, dict[str, Any]] = {}
    for key, value in raw.items():
        if not isinstance(key, str) or not key.startswith(OBJECTIVE_PREFIX):
            continue
        parts = key.split(".")
        if len(parts) != 3:
            continue
        _, identifier, field_name = parts
        grouped.setdefault(identifier, {})[field_name] = value

    objectives: list[Objective] = []
    for identifier, fields in grouped.items():
        missing = [name for name in REQUIRED_FIELDS if fields.get(name) in (None, "")]
        if missing:
            raise ValueError(f"objective {identifier} is missing: {', '.join(missing)}")
        try:
            rto = int(fields["rto_minutes"])
            rpo = int(fields.get("rpo_minutes") or 0)
            tier = int(fields.get("tier") or 2)
        except (TypeError, ValueError) as error:
            raise ValueError(f"objective {identifier} has a non-numeric deadline: {error}") from error
        if rto <= 0:
            raise ValueError(f"objective {identifier} must declare a positive RTO")
        if rpo < 0:
            raise ValueError(f"objective {identifier} must not declare a negative RPO")
        objectives.append(
            Objective(
                id=identifier,
                service=str(fields["service"]),
                endpoint=str(fields["endpoint"]),
                probe=str(fields["probe"]),
                healthy=_csv(fields["healthy"]),
                degraded=_csv(fields.get("degraded")),
                rto_minutes=rto,
                rpo_minutes=rpo,
                runbook=str(fields["runbook"]),
                rehearsal=str(fields.get("rehearsal") or ""),
                tier=tier,
            )
        )
    if not objectives:
        raise ValueError(f"{path} declares no objective.<id>.* entries")
    return objectives


# ---------------------------------------------------------------------------
# Payload builders: the exact shape botserver publishes.
# ---------------------------------------------------------------------------
DEPENDENCIES = ("postgres", "cache", "drive", "llm", "vault")
OPS_SERVICES = ("api", "database", "cache", "drive")


def liveness_body(status: str = "ok", reason: str | None = None) -> dict[str, Any]:
    body: dict[str, Any] = {
        "status": status,
        "service": "botserver",
        "version": "0.0.0-fixture",
        "tls": {"enabled": False},
    }
    if reason:
        body["reason"] = reason
    return body


def readiness_body(failing: list[str] | None = None, vault: str = "ok") -> dict[str, Any]:
    failing = list(failing or [])
    dependencies: dict[str, Any] = {}
    for name in DEPENDENCIES:
        state = "fail" if name in failing else "ok"
        if name == "vault":
            state = vault if name not in failing else "fail"
        dependencies[name] = {"status": state, "latency_ms": 3}
    reasons: list[str] = []
    if "postgres" in failing:
        reasons.append("postgres: probe failed")
    if "vault" in failing or vault in ("sealed", "uninitialized", "unreachable"):
        reasons.append(f"vault: {vault if vault != 'ok' else 'sealed'}")
    if "postgres" in failing or ("vault" in failing and vault in ("sealed", "uninitialized")):
        status = "unavailable"
    elif failing or vault in ("sealed", "uninitialized", "unreachable"):
        status = "degraded"
    else:
        status = "ok"
    return {
        "status": status,
        "service": "botserver",
        "failing": failing,
        "reasons": reasons,
        "dependencies": dependencies,
    }


def ops_status_body(database: bool = True, cache: bool = True) -> dict[str, Any]:
    return {
        "status": "operational" if database else "degraded",
        "database": "up" if database else "down",
        "cache": "up" if cache else "down",
        "timestamp": "2026-12-13T00:00:00Z",
    }


def ops_services_html(failing: list[str] | None = None) -> str:
    failing = set(failing or [])
    rows = []
    for name in OPS_SERVICES:
        healthy = name not in failing
        css = "healthy" if healthy else "unhealthy"
        label = "Operational" if healthy else "Unreachable"
        rows.append(
            f'<div class="service-row" data-service="{name}">'
            f'<span class="service-dot {css}"></span>'
            f'<span class="service-status {css}">{label}</span></div>'
        )
    return "".join(rows)


# ---------------------------------------------------------------------------
# HTTP reads and classification.
# ---------------------------------------------------------------------------
def http_get(base_url: str, path: str, token: str | None = None, timeout: float = 2.0) -> Observation:
    """Read one real health path; HTTP errors are observations, not exceptions."""
    started = time.monotonic()
    request = urllib.request.Request(base_url.rstrip("/") + path)
    if token:
        request.add_header("Authorization", f"Bearer {token}")
    request.add_header("Accept", "application/json, text/html")
    try:
        with urllib.request.urlopen(request, timeout=timeout) as response:
            raw = response.read().decode("utf-8", "replace")
            status = response.status
    except urllib.error.HTTPError as error:
        raw = error.read().decode("utf-8", "replace")
        status = error.code
        error.close()
    except (urllib.error.URLError, TimeoutError, OSError) as error:
        elapsed = (time.monotonic() - started) * 1000.0
        return Observation(path, 0, "", elapsed, str(error))
    elapsed = (time.monotonic() - started) * 1000.0
    parsed: Any = None
    try:
        parsed = json.loads(raw)
    except json.JSONDecodeError:
        parsed = None
    return Observation(path, status, raw, elapsed, "", parsed)


def probe_value(body: Any, probe: str) -> str:
    """Resolve ``status`` or ``dependencies.<name>.status`` from a payload."""
    if not isinstance(body, dict):
        return ""
    current: Any = body
    for part in probe.split("."):
        if not isinstance(current, dict) or part not in current:
            return ""
        current = current[part]
    if isinstance(current, dict):
        return str(current.get("status", ""))
    return str(current)


def parse_ops_services(html: str) -> dict[str, str]:
    """Map the ops dashboard's ``data-service`` rows to healthy/unhealthy."""
    services: dict[str, str] = {}
    pattern = re.compile(
        r'data-service="(?P<name>[^"]+)".*?service-status\s+(?P<state>healthy|unhealthy)',
        re.DOTALL,
    )
    for match in pattern.finditer(html):
        services[match.group("name")] = match.group("state")
    return services


def classify(objective: Objective, observation: Observation) -> Verdict:
    """Decide healthy/degraded/failed, naming the observed value."""
    if observation.error:
        return Verdict(FAILED, observation.error, "health endpoint unreachable")

    if objective.probe == "services":
        services = parse_ops_services(observation.body)
        if not services:
            return Verdict(FAILED, "no rows", "ops dashboard returned no data-service rows")
        unhealthy = sorted(name for name, state in services.items() if state != "healthy")
        if unhealthy:
            return Verdict(FAILED, ",".join(unhealthy), "ops dashboard reports unhealthy services")
        return Verdict(HEALTHY, "all_healthy", "every ops dashboard row is healthy")

    value = probe_value(observation.json, objective.probe)
    if not value:
        if observation.status >= 500:
            return Verdict(FAILED, f"HTTP {observation.status}", "no probe value and a 5xx status")
        return Verdict(DEGRADED, "", f"probe {objective.probe!r} is absent from the payload")
    if value in objective.healthy:
        return Verdict(HEALTHY, value, "value is in the healthy set")
    if value in objective.degraded:
        return Verdict(DEGRADED, value, "value is in the degraded set")
    return Verdict(FAILED, value, "value is in neither the healthy nor the degraded set")


def render_snapshot(objective: Objective, observation: Observation) -> str:
    """One-line evidence string used in reports and incident timelines."""
    return (
        f"{objective.id}: {observation.path} HTTP {observation.status or 'ERR'} "
        f"in {observation.elapsed_ms:.1f}ms"
    )


def headings(text: str) -> set[str]:
    """Heading titles plus their first word, so `## Mitigation — disk` is Mitigation."""
    titles: set[str] = set()
    for match in re.finditer(r"^##\s+(.+)$", text, re.MULTILINE):
        title = match.group(1).strip().lower()
        titles.add(title)
        first = re.split(r"[\s—–\-]", title, maxsplit=1)[0].strip(" ,:.")
        if first:
            titles.add(first)
    return titles


Clock = Callable[[], int]


def real_clock() -> int:
    return int(time.monotonic() * 1000)


class FakeClock:
    """Deterministic clock for the self-test; advancing it never sleeps."""

    def __init__(self) -> None:
        self.ms = 0
        self.sleeps: list[int] = []

    def __call__(self) -> int:
        return self.ms

    def advance(self, milliseconds: int) -> None:
        self.sleeps.append(milliseconds)
        self.ms += milliseconds
