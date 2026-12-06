#!/usr/bin/env python3
"""The enforced limits the capacity envelope is derived from (#3283).

One entry per numeric limit a gate in this repository actually enforces, with
the Rust file and expression that holds it. ``scripts/capacity_envelope.py``
reads these values, derives the per-profile envelope from them and compares the
operations chapter against them; nothing here compiles anything.

Some entries are environment variables (``GB_DB_*``, ``GB_LLM_*``) and some are
code constants with no override (the Drive grounding gate, the listing cache,
the memory budget ratio). The ``meaning`` string is the same wording the
operations page publishes.
"""

from __future__ import annotations

import re
from dataclasses import dataclass
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

DB_POLICY = "botserver/crates/botcore/src/db_budget/policy.rs"
LLM_POLICY = "botserver/crates/botllm/src/admission/policy.rs"
DRIVE_GATE = "botserver/src/core/bot/pipeline/drive_context/drive_gate.rs"
LISTING_CACHE = "botserver/src/core/bot/pipeline/drive_context/listing_cache.rs"
CGROUP = "botserver/crates/botcore/src/shared/memory_admission/cgroup.rs"


@dataclass(frozen=True)
class Limit:
    """One enforced limit and the source expression that holds it."""

    name: str
    path: str
    pattern: str
    meaning: str
    group: int = 1
    product: bool = False

    def read(self, root: Path = ROOT) -> int:
        text = (root / self.path).read_text(encoding="utf-8", errors="replace")
        match = re.search(self.pattern, text)
        if match is None:
            raise ValueError(f"{self.name}: pattern not found in {self.path}")
        groups = [group.replace("_", "") for group in match.groups()]
        if not self.product:
            return int(groups[self.group - 1])
        value = 1
        for raw in groups:
            value *= int(raw)
        return value


# The enforced limits, in the order the operations page publishes them. A row
# whose name is absent from the page fails `--check`: a new gate must be
# documented in the same change that adds it.
LIMITS: tuple[Limit, ...] = (
    Limit("GB_DB_MAX_CONNECTIONS", DB_POLICY,
          r"const DEFAULT_TOTAL_CONNECTIONS: usize = (\d+);",
          "connections this process may hold in total"),
    Limit("GB_DB_RESERVED_CONNECTIONS", DB_POLICY,
          r"const DEFAULT_RESERVED_CONNECTIONS: usize = (\d+);",
          "kept for the main pool and admin/background work"),
    Limit("GB_DB_MAIN_POOL_CONNECTIONS", DB_POLICY,
          r"const DEFAULT_MAIN_POOL_CONNECTIONS: usize = (\d+);",
          "max_size of the process-wide main pool"),
    Limit("GB_DB_TENANT_POOL_CONNECTIONS", DB_POLICY,
          r"const DEFAULT_TENANT_POOL_CONNECTIONS: usize = (\d+);",
          "max_size of one tenant pool, and its per-key cap"),
    Limit("GB_DB_READER_STASH_CONNECTIONS", DB_POLICY,
          r"const DEFAULT_READER_STASH_CONNECTIONS: usize = (\d+);",
          "idle read-only clients kept per tenant database"),
    Limit("GB_DB_MAX_TENANT_POOLS", DB_POLICY,
          r"const DEFAULT_MAX_TENANT_POOLS: usize = (\d+);",
          "tenant/project pools cached at once (LRU)"),
    Limit("GB_LLM_LOCAL_SLOTS", LLM_POLICY,
          r"const DEFAULT_SLOTS: usize = (\d+);",
          "generations the local engine runs at once"),
    Limit("GB_LLM_QUEUE_INTERACTIVE", LLM_POLICY,
          r"const DEFAULT_QUEUE_INTERACTIVE: usize = (\d+);",
          "waiting chat turns before 429 local_llm_busy"),
    Limit("GB_LLM_QUEUE_AGENT", LLM_POLICY,
          r"const DEFAULT_QUEUE_AGENT: usize = (\d+);",
          "waiting agent/background calls before refusal"),
    Limit("GB_LLM_WAIT_INTERACTIVE_MS", LLM_POLICY,
          r"const DEFAULT_WAIT_INTERACTIVE_MS: u64 = ([\d_]+);",
          "longest a person waits for a slot"),
    Limit("GB_LLM_WAIT_AGENT_MS", LLM_POLICY,
          r"const DEFAULT_WAIT_AGENT_MS: u64 = ([\d_]+);",
          "longest agent work waits before yielding"),
    Limit("DRIVE_GROUNDING_PERMITS", DRIVE_GATE,
          r"const PERMITS: usize = (\d+);",
          "object-store calls in flight for grounding"),
    Limit("DRIVE_GROUNDING_WAIT_S", DRIVE_GATE,
          r"const WAIT: Duration = Duration::from_secs\((\d+)\);",
          "wait for a grounding permit, in seconds"),
    Limit("DRIVE_GROUNDING_CALL_BUDGET_S", DRIVE_GATE,
          r"const CALL_BUDGET: Duration = Duration::from_secs\((\d+)\);",
          "hard deadline for one listing/read, in seconds"),
    Limit("DRIVE_LISTING_CACHE_ENTRIES", LISTING_CACHE,
          r"max_entries: (\d+),",
          "listing-cache entries kept at most"),
    Limit("DRIVE_LISTING_CACHE_BYTES", LISTING_CACHE,
          r"max_bytes: (\d+)\s*\*\s*(\d+)\s*\*\s*(\d+),",
          "retained listing bytes kept at most", product=True),
    Limit("DRIVE_LISTING_CACHE_TTL_S", LISTING_CACHE,
          r"ttl: Duration::from_secs\((\d+)\),",
          "nominal listing lifetime, in seconds"),
    Limit("MEMORY_REQUEST_BUDGET_NUMERATOR", CGROUP,
          r"saturating_mul\((\d+)\)\s*/\s*(\d+);",
          "numerator of the per-request heap budget"),
    Limit("MEMORY_REQUEST_BUDGET_DENOMINATOR", CGROUP,
          r"saturating_mul\((\d+)\)\s*/\s*(\d+);",
          "denominator of the per-request heap budget", group=2),
)


def read_limits(root: Path = ROOT) -> dict[str, int]:
    """Every enforced limit, read from the source it lives in."""
    return {limit.name: limit.read(root) for limit in LIMITS}
