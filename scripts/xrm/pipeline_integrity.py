"""Pure rules for XRM pipeline-stage integrity.

Mirrors the GB Desktop catalogue:

* ``botserver/crates/botxrm/src/pipeline_defaults.rs`` — the eleven category
  pipelines (`DEFAULT_PIPELINES`);
* ``botserver/crates/botxrm/src/stages.rs`` — the six legacy global stages
  (`GLOBAL_STAGES`).

The functions below normalise a *mirror* of ``xrm_pipelines``,
``xrm_pipeline_stages`` and ``xrm_deals`` in memory.  They return column-level
updates, deterministic inserts and the issues a human must resolve.  No I/O is
performed here; the caller applies the plan (or only reports it on a dry run).
"""

from __future__ import annotations

import json
import uuid
from dataclasses import dataclass
from typing import Any

from xrm.categories import CANONICAL_CATEGORIES, is_canonical, slug

NAMESPACE = uuid.uuid5(uuid.NAMESPACE_URL, "general-bots/xrm/integrity")


@dataclass(frozen=True)
class Phase:
    key: str
    label: str
    probability: int
    is_won: bool = False
    is_lost: bool = False


def _phase(key: str, label: str, probability: int) -> Phase:
    return Phase(key, label, probability)


def _won(key: str, label: str) -> Phase:
    return Phase(key, label, 100, is_won=True)


def _lost(key: str, label: str) -> Phase:
    return Phase(key, label, 0, is_lost=True)


# Kept byte-for-byte aligned with `DEFAULT_PIPELINES` in Rust.
DEFAULT_PIPELINES: dict[str, tuple[Phase, ...]] = {
    "investor_fund": (
        _phase("researching", "Researching", 10), _phase("contacted", "Contacted", 20),
        _phase("intro", "Intro", 30), _phase("first_meeting", "First meeting", 45),
        _phase("due_diligence", "Due diligence", 60), _phase("term_sheet", "Term sheet", 80),
        _won("committed", "Committed"), _lost("passed", "Passed"),
    ),
    "investor_angel": (
        _phase("target", "Target", 10), _phase("intro", "Intro", 30),
        _phase("pitch", "Pitch", 50), _phase("diligence", "Diligence", 70),
        _won("committed", "Committed"), _lost("passed", "Passed"),
    ),
    "accelerator": (
        _phase("target", "Target", 10), _phase("applied", "Applied", 25),
        _phase("screening", "Screening", 40), _phase("interview", "Interview", 55),
        _phase("offer", "Offer", 80), _won("accepted", "Accepted"), _lost("rejected", "Rejected"),
    ),
    "partner": (
        _phase("prospect", "Prospect", 10), _phase("intro", "Intro", 20),
        _phase("evaluation", "Evaluation", 35), _phase("pilot", "Pilot", 50),
        _phase("agreement", "Agreement", 75), _won("active", "Active"),
        _phase("paused", "Paused", 50), _lost("ended", "Ended"),
    ),
    "customer": (
        _phase("lead", "Lead", 10), _phase("qualified", "Qualified", 25),
        _phase("proposal", "Proposal", 50), _phase("negotiation", "Negotiation", 75),
        _won("won", "Won"), _lost("lost", "Lost"), _phase("renewal", "Renewal", 60),
    ),
    "media": (
        _phase("target", "Target", 10), _phase("pitch", "Pitch", 35),
        _phase("accepted", "Accepted", 60), _phase("interview", "Interview", 80),
        _won("published", "Published"), _lost("declined", "Declined"),
    ),
    "program": (
        _phase("target", "Target", 10), _phase("eligibility", "Eligibility", 20),
        _phase("applied", "Applied", 35), _phase("screening", "Screening", 50),
        _phase("interview", "Interview", 65), _won("awarded", "Awarded"),
        _lost("rejected", "Rejected"),
    ),
    "platform": (
        _phase("target", "Target", 10), _phase("submitted", "Submitted", 40),
        _won("listed", "Listed"), _lost("rejected", "Rejected"), _phase("stale", "Stale", 10),
    ),
    "lead": (
        _phase("new", "New", 10), _phase("contacted", "Contacted", 30),
        _phase("qualified", "Qualified", 60), _won("converted", "Converted"),
        _lost("disqualified", "Disqualified"),
    ),
    "vendor": (
        _phase("prospect", "Prospect", 10), _phase("evaluation", "Evaluation", 40),
        _phase("contract", "Contract", 70), _won("active", "Active"),
        _lost("terminated", "Terminated"),
    ),
    "other": (
        _phase("new", "New", 10), _phase("in_progress", "In progress", 50),
        _won("done", "Done"), _lost("archived", "Archived"),
    ),
}

# The six legacy global stages seeded by `stages.rs` for branches with deals.
GLOBAL_STAGES: tuple[Phase, ...] = (
    Phase("new", "new", 10),
    Phase("qualified", "qualified", 25),
    Phase("proposal", "proposal", 50),
    Phase("negotiation", "negotiation", 75),
    Phase("won", "won", 100, is_won=True),
    Phase("lost", "lost", 0, is_lost=True),
)


def _int(value: object, default: int = 0) -> int:
    try:
        return int(str(value).strip())
    except (TypeError, ValueError):
        return default


def _flag(value: object) -> bool:
    return str(value).strip().casefold() in {"1", "true", "yes", "y"}


def _group(stage: dict[str, Any]) -> tuple[str, str | None]:
    pipeline = str(stage.get("pipeline_id") or "") or None
    return str(stage.get("branch_id") or ""), pipeline


def _sort_key(stage: dict[str, Any]) -> tuple[int, str, str]:
    return (_int(stage.get("stage_order")), str(stage.get("name") or ""), str(stage.get("id") or ""))


def _terminal(category: str | None, won: bool) -> Phase:
    phases = DEFAULT_PIPELINES.get(category or "", GLOBAL_STAGES)
    for phase in phases:
        if phase.is_won is won and phase.is_lost is (not won):
            return phase
    return Phase("won", "Won", 100, is_won=True) if won else Phase("lost", "Lost", 0, is_lost=True)


def _unique_key(base: str, used: set[str]) -> str:
    candidate = slug(base) or "stage"
    if candidate not in used:
        used.add(candidate)
        return candidate
    index = 2
    while f"{candidate}_{index}" in used:
        index += 1
    unique = f"{candidate}_{index}"
    used.add(unique)
    return unique


def plan_pipelines(pipelines: list[dict[str, Any]]) -> tuple[list[dict[str, Any]], list[dict[str, Any]], list[dict[str, Any]]]:
    """Normalise pipeline rows; return ``(normalized, updates, issues)``."""
    normalized: list[dict[str, Any]] = []
    updates: list[dict[str, Any]] = []
    issues: list[dict[str, Any]] = []
    seen_default: set[tuple[str, str]] = set()
    for pipeline in sorted(pipelines, key=lambda row: str(row.get("id") or "")):
        row = dict(pipeline)
        values: dict[str, Any] = {}
        category = str(row.get("category_slug") or "").strip()
        if not category:
            issues.append({"code": "unknown_category", "table": "pipelines",
                           "id": str(row.get("id") or ""), "detail": "pipeline has no category"})
        elif not is_canonical(category):
            issues.append({"code": "unknown_category", "table": "pipelines",
                           "id": str(row.get("id") or ""), "detail": category})
        if not str(row.get("name") or "").strip():
            values["name"] = category or "Pipeline"
        branch = str(row.get("branch_id") or "")
        if _flag(row.get("is_default")) and category in CANONICAL_CATEGORIES:
            key = (branch, category)
            if key in seen_default:
                issues.append({"code": "duplicate_default_pipeline", "table": "pipelines",
                               "id": str(row.get("id") or ""), "detail": f"another default for {category}"})
            else:
                seen_default.add(key)
        if values:
            row.update(values)
            updates.append({"id": str(row.get("id") or ""), "values": values})
        normalized.append(row)
    return normalized, updates, issues


def plan_stages(
    stages: list[dict[str, Any]],
    pipelines: list[dict[str, Any]],
    seed_missing: bool = True,
) -> tuple[list[dict[str, Any]], list[dict[str, Any]], list[dict[str, Any]]]:
    """Normalise stages and seed empty pipelines.

    Returns ``(normalized, updates, inserts)``.
    """
    category_of = {
        str(row.get("id") or ""): str(row.get("category_slug") or "").strip()
        for row in pipelines
    }
    branch_of = {str(row.get("id") or ""): str(row.get("branch_id") or "") for row in pipelines}
    groups: dict[tuple[str, str | None], list[dict[str, Any]]] = {}
    for stage in stages:
        groups.setdefault(_group(stage), []).append(dict(stage))

    updates: list[dict[str, Any]] = []
    inserts: list[dict[str, Any]] = []
    normalized: list[dict[str, Any]] = []

    def add_inserts(group: tuple[str, str | None], phases: tuple[Phase, ...], start: int) -> None:
        branch, pipeline = group
        used = {str(row.get("key") or "").casefold() for row in groups[group]}
        category = category_of.get(pipeline or "") or None
        for index, phase in enumerate(phases, start=start):
            key = _unique_key(phase.key, used)
            values = {
                "id": str(uuid.uuid5(NAMESPACE, f"stage:{branch}:{pipeline or ''}:{key}")),
                "branch_id": branch,
                "pipeline_id": pipeline,
                "category_slug": category,
                "name": phase.key,
                "key": key,
                "label": phase.label,
                "stage_order": index,
                "probability": phase.probability,
                "is_won": int(phase.is_won),
                "is_lost": int(phase.is_lost),
                "required_fields": "[]",
            }
            inserts.append({"values": values, "codes": ["missing_terminal_stage"]})
            groups[group].append(dict(values))
            normalized.append(dict(values))

    for (branch, pipeline), group in sorted(groups.items(), key=lambda item: (item[0][0], item[0][1] or "")):
        category = category_of.get(pipeline or "") or None
        group.sort(key=_sort_key)
        used: set[str] = set()
        for index, stage in enumerate(group, start=1):
            values: dict[str, Any] = {}
            if _int(stage.get("stage_order")) != index:
                values["stage_order"] = index
            name = str(stage.get("name") or "").strip()
            if not name:
                name = f"stage_{index}"
                values["name"] = name
            key = _unique_key(str(stage.get("key") or name), used)
            if str(stage.get("key") or "") != key:
                values["key"] = key
            if not str(stage.get("label") or "").strip():
                values["label"] = name
            probability = max(0, min(100, _int(stage.get("probability"))))
            if _int(stage.get("probability")) != probability:
                values["probability"] = probability
            won = _flag(stage.get("is_won"))
            lost = _flag(stage.get("is_lost"))
            if won and lost:
                lost = False
            if _flag(stage.get("is_won")) != won:
                values["is_won"] = int(won)
            if _flag(stage.get("is_lost")) != lost:
                values["is_lost"] = int(lost)
            if won and probability != 100:
                values["probability"] = 100
            if lost and probability != 0:
                values["probability"] = 0
            if str(stage.get("required_fields") or "") != "[]":
                try:
                    parsed = json.loads(str(stage.get("required_fields")))
                except json.JSONDecodeError:
                    parsed = None
                if not isinstance(parsed, list):
                    values["required_fields"] = "[]"
            if values:
                stage.update(values)
                updates.append({"id": str(stage.get("id") or ""), "values": values})
            normalized.append(stage)

        won_rows = sorted((row for row in group if _flag(row.get("is_won"))), key=_sort_key)
        lost_rows = sorted((row for row in group if _flag(row.get("is_lost"))), key=_sort_key)

        def keeper(rows: list[dict[str, Any]], won: bool) -> list[dict[str, Any]]:
            if not rows:
                return rows
            terminal = _terminal(category, won)
            wanted = {terminal.key.casefold(), ("won" if won else "lost")}
            preferred = [
                row for row in rows
                if str(row.get("key") or "").casefold() in wanted
                or str(row.get("name") or "").casefold() in wanted
            ]
            return [*preferred, *(row for row in rows if row not in preferred)]

        won_rows = keeper(won_rows, True)
        lost_rows = keeper(lost_rows, False)
        for extra in won_rows[1:]:
            extra["is_won"] = 0
            updates.append({"id": str(extra.get("id") or ""), "values": {"is_won": 0}})
        for extra in lost_rows[1:]:
            extra["is_lost"] = 0
            updates.append({"id": str(extra.get("id") or ""), "values": {"is_lost": 0}})
        if not won_rows and seed_missing:
            add_inserts((branch, pipeline), (_terminal(category, True),), len(group) + 1)
        if not lost_rows and seed_missing:
            add_inserts((branch, pipeline), (_terminal(category, False),), len(groups[(branch, pipeline)]) + 1)

    if seed_missing:
        for pipeline in sorted(pipelines, key=lambda row: str(row.get("id") or "")):
            pipeline_id = str(pipeline.get("id") or "")
            branch = branch_of.get(pipeline_id, "")
            if (branch, pipeline_id) in groups:
                continue
            category = category_of.get(pipeline_id) or ""
            phases = DEFAULT_PIPELINES.get(category)
            if phases:
                groups[(branch, pipeline_id)] = []
                add_inserts((branch, pipeline_id), phases, 1)
    return normalized, updates, inserts


def plan_deals(
    deals: list[dict[str, Any]],
    stages: list[dict[str, Any]],
    pipelines: list[dict[str, Any]],
) -> tuple[list[dict[str, Any]], list[dict[str, Any]]]:
    """Return ``(updates, issues)`` for deals that disagree with their stage."""
    by_group: dict[tuple[str, str | None], list[dict[str, Any]]] = {}
    for stage in stages:
        by_group.setdefault(_group(stage), []).append(stage)
    for group in by_group.values():
        group.sort(key=_sort_key)
    default: dict[tuple[str, str], str] = {}
    for pipeline in pipelines:
        if _flag(pipeline.get("is_default")):
            key = (str(pipeline.get("branch_id") or ""), str(pipeline.get("category_slug") or ""))
            default.setdefault(key, str(pipeline.get("id") or ""))

    updates: list[dict[str, Any]] = []
    issues: list[dict[str, Any]] = []
    for deal in deals:
        branch = str(deal.get("branch_id") or "")
        category = str(deal.get("category_slug") or "").strip()
        pipeline_id = default.get((branch, category)) or default.get(("", category))
        scope = by_group.get((branch, pipeline_id)) or by_group.get((branch, None)) or []
        if not scope:
            scope = [stage for (group_branch, _), rows in by_group.items()
                     if group_branch == branch for stage in rows]
        if not scope:
            issues.append({"code": "no_pipeline_stages", "table": "deals",
                           "id": str(deal.get("id") or ""), "detail": "no stage to resolve a deal"})
            continue
        by_id = {str(stage.get("id") or ""): stage for stage in scope}
        by_name: dict[str, dict[str, Any]] = {}
        for stage in scope:
            by_name.setdefault(str(stage.get("name") or "").casefold(), stage)
            by_name.setdefault(str(stage.get("key") or "").casefold(), stage)
        wanted = str(deal.get("stage") or "").strip().casefold()
        stage = by_id.get(str(deal.get("stage_id") or "")) or by_name.get(wanted) or scope[0]
        desired = {
            "stage_id": str(stage.get("id") or ""),
            "stage": str(stage.get("name") or ""),
            "probability": _int(stage.get("probability")),
            "won": int(_flag(stage.get("is_won"))),
        }
        values = {name: value for name, value in desired.items()
                  if str(deal.get(name, "")) != str(value)}
        if values:
            codes = ["deal_stage_mismatch"]
            if stage is scope[0] and str(deal.get("stage_id") or "") not in by_id:
                codes.append("unmapped_deal_stage")
            updates.append({"id": str(deal.get("id") or ""), "values": values, "codes": codes})
    return updates, issues
