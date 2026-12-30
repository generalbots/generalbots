#!/usr/bin/env python3
"""Independent schedule oracle for issue #4792 C4 evidence.

This script deliberately does not read, compile or call the Rust schedule
implementation. It computes the working-day CPM result straight from the
fixture's baseline dates, work, calendar and dependencies, then compares the
committed `oracle` block against that calculation.

Usage:
  python3 scripts/tests/issue_4792_schedule_oracle.py          # verify fixture
  python3 scripts/tests/issue_4792_schedule_oracle.py --write  # refresh oracle
"""
from __future__ import annotations

import datetime as dt
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
DEFAULT_FIXTURE = (
    ROOT
    / "botserver/crates/botproject/tests/fixtures/schedule_oracle_4792.json"
)
WEEKDAYS = {
    "monday": 0,
    "tuesday": 1,
    "wednesday": 2,
    "thursday": 3,
    "friday": 4,
    "saturday": 5,
    "sunday": 6,
}
MAX_STEPS = 7320


def parse_date(value: str) -> dt.date:
    return dt.date.fromisoformat(value)


def fmt_date(value: dt.date) -> str:
    return value.isoformat()


class Calendar:
    def __init__(self, settings: dict):
        names = settings.get("working_days") or list(WEEKDAYS)
        self.working = {WEEKDAYS[name.lower()] for name in names}
        self.holidays = {parse_date(value) for value in settings.get("holidays", [])}
        self.exceptions = {
            parse_date(item["date"]): bool(item["working"])
            for item in settings.get("calendar_exceptions", [])
        }

    def is_working(self, day: dt.date) -> bool:
        if day in self.exceptions:
            return self.exceptions[day]
        return day.weekday() in self.working and day not in self.holidays

    def snap(self, day: dt.date) -> dt.date:
        cursor = day
        for _ in range(MAX_STEPS):
            if self.is_working(cursor):
                return cursor
            cursor += dt.timedelta(days=1)
        return cursor

    def snap_back(self, day: dt.date) -> dt.date:
        cursor = day
        for _ in range(MAX_STEPS):
            if self.is_working(cursor):
                return cursor
            cursor -= dt.timedelta(days=1)
        return cursor

    def shift(self, day: dt.date, delta: int) -> dt.date:
        forward = delta >= 0
        if self.is_working(day):
            cursor = day
        elif forward:
            cursor = self.snap(day)
        else:
            cursor = self.snap_back(day)
        step = 1 if forward else -1
        for _ in range(min(abs(delta), MAX_STEPS)):
            cursor += dt.timedelta(days=step)
            cursor = self.snap(cursor) if forward else self.snap_back(cursor)
        return cursor

    def count_working_days(self, start: dt.date, end: dt.date) -> int:
        count = 0
        cursor = start
        steps = 0
        while cursor < end and steps < MAX_STEPS:
            if self.is_working(cursor):
                count += 1
            cursor += dt.timedelta(days=1)
            steps += 1
        return count

    def signed_gap(self, start: dt.date, end: dt.date) -> int:
        if start == end:
            return 0
        if end > start:
            return self.count_working_days(start, end)
        return -self.count_working_days(end, start)


def finish_offset(duration: int) -> int:
    return max(duration - 1, 0)


def fs_start_offset(successor_duration: int) -> int:
    return 1 if successor_duration > 0 else 0


def duration_of(task: dict) -> int:
    duration = int(task["duration_days"])
    if duration > 0:
        return duration
    return 0


def edge_need(calendar: Calendar, edge: dict, pred: dict, succ_duration: int) -> dt.date:
    kind = edge["dependency_type"]
    lag = int(edge.get("lag_days", 0))
    succ_span = finish_offset(succ_duration)
    if kind == "finish_to_start":
        return calendar.shift(pred["early_finish"], fs_start_offset(succ_duration) + lag)
    if kind == "start_to_start":
        return calendar.shift(pred["early_start"], lag)
    if kind == "finish_to_finish":
        return calendar.shift(calendar.shift(pred["early_finish"], lag), -succ_span)
    if kind == "start_to_finish":
        return calendar.shift(calendar.shift(pred["early_start"], lag), -succ_span)
    raise ValueError(f"unsupported dependency type: {kind}")


def late_edge_bound(calendar: Calendar, edge: dict, succ: dict, succ_duration: int, pred_span: int) -> dt.date:
    kind = edge["dependency_type"]
    lag = int(edge.get("lag_days", 0))
    if kind == "finish_to_start":
        return calendar.shift(
            succ["late_start"], -(fs_start_offset(succ_duration) + lag)
        )
    if kind == "start_to_start":
        return calendar.shift(calendar.shift(succ["late_start"], -lag), pred_span)
    if kind == "finish_to_finish":
        return calendar.shift(succ["late_finish"], -lag)
    if kind == "start_to_finish":
        return calendar.shift(calendar.shift(succ["late_finish"], -lag), pred_span)
    raise ValueError(f"unsupported dependency type: {kind}")


def free_float_allowed(calendar: Calendar, edge: dict, succ: dict, pred_span: int) -> dt.date:
    kind = edge["dependency_type"]
    lag = int(edge.get("lag_days", 0))
    if kind == "finish_to_start":
        return calendar.shift(
            succ["early_start"], -(fs_start_offset(succ["duration"]) + lag)
        )
    if kind == "start_to_start":
        return calendar.shift(calendar.shift(succ["early_start"], -lag), pred_span)
    if kind == "finish_to_finish":
        return calendar.shift(succ["early_finish"], -lag)
    if kind == "start_to_finish":
        return calendar.shift(calendar.shift(succ["early_finish"], -lag), pred_span)
    raise ValueError(f"unsupported dependency type: {kind}")


def compute_oracle(fixture: dict) -> dict:
    calendar = Calendar(fixture.get("settings", {}))
    origin = calendar.snap(parse_date(fixture["project_start"]))
    baseline_tasks = fixture["baseline"]["tasks"]
    by_id = {task["task_id"]: task for task in baseline_tasks}
    if len(by_id) != len(baseline_tasks):
        raise ValueError("duplicate task_id in fixture")

    order: list[str] = []
    incoming: dict[str, list[dict]] = {task_id: [] for task_id in by_id}
    outgoing: dict[str, list[dict]] = {task_id: [] for task_id in by_id}
    for task in baseline_tasks:
        task_id = task["task_id"]
        for dep in task.get("dependencies", []):
            pred_id = dep["predecessor_id"]
            if pred_id not in by_id:
                raise ValueError(f"unknown predecessor {pred_id}")
            edge = {
                "pred_id": pred_id,
                "succ_id": task_id,
                "dependency_type": dep["dependency_type"],
                "lag_days": int(dep.get("lag_days", 0)),
            }
            incoming[task_id].append(edge)
            outgoing[pred_id].append(edge)

    # Kahn topological order, preserving fixture task order for determinism.
    indegree = {task_id: len(incoming[task_id]) for task_id in by_id}
    queue = [task["task_id"] for task in baseline_tasks if indegree[task["task_id"]] == 0]
    while queue:
        task_id = queue.pop(0)
        order.append(task_id)
        for edge in outgoing[task_id]:
            succ_id = edge["succ_id"]
            indegree[succ_id] -= 1
            if indegree[succ_id] == 0:
                queue.append(succ_id)
    if len(order) != len(by_id):
        raise ValueError("fixture contains a dependency cycle")

    early: dict[str, dict] = {}
    for task_id in order:
        task = by_id[task_id]
        duration = duration_of(task)
        start = origin
        needs = [
            edge_need(calendar, edge, early[edge["pred_id"]], duration)
            for edge in incoming[task_id]
        ]
        if needs:
            need = max(needs)
            if need != start:
                start = calendar.snap(need)
        finish = calendar.shift(start, finish_offset(duration))
        early[task_id] = {
            "early_start": start,
            "early_finish": finish,
            "duration": duration,
        }

    project_start = min(item["early_start"] for item in early.values())
    project_end = max(item["early_finish"] for item in early.values())
    target_finish = calendar.snap_back(project_end)

    late: dict[str, dict] = {}
    for task_id in order:
        duration = early[task_id]["duration"]
        finish = calendar.snap_back(target_finish)
        late[task_id] = {
            "late_finish": finish,
            "late_start": calendar.shift(finish, -finish_offset(duration)),
        }

    for succ_id in reversed(order):
        succ_late = late[succ_id]
        succ_duration = duration_of(by_id[succ_id])
        for edge in incoming[succ_id]:
            pred_id = edge["pred_id"]
            pred_span = finish_offset(duration_of(by_id[pred_id]))
            bound_finish = late_edge_bound(
                calendar, edge, succ_late, succ_duration, pred_span
            )
            current = late[pred_id]
            if bound_finish < current["late_finish"]:
                current["late_finish"] = bound_finish
                current["late_start"] = calendar.shift(bound_finish, -pred_span)
            else:
                candidate_start = calendar.shift(bound_finish, -pred_span)
                if candidate_start < current["late_start"]:
                    current["late_start"] = candidate_start

    rows = []
    for task in baseline_tasks:
        task_id = task["task_id"]
        early_row = early[task_id]
        late_row = late[task_id]
        total_float = calendar.signed_gap(
            early_row["early_start"], late_row["late_start"]
        )
        free_float = total_float
        if outgoing[task_id]:
            pred_span = finish_offset(early_row["duration"])
            gaps = []
            for edge in outgoing[task_id]:
                succ_id = edge["succ_id"]
                succ = {
                    **early[succ_id],
                    "early_start": early[succ_id]["early_start"],
                    "early_finish": early[succ_id]["early_finish"],
                }
                allowed = free_float_allowed(calendar, edge, succ, pred_span)
                gaps.append(
                    calendar.signed_gap(
                        early_row["early_finish"] + dt.timedelta(days=1),
                        allowed + dt.timedelta(days=1),
                    )
                )
            if gaps:
                free_float = min(gaps)
        is_critical = total_float <= 0
        rows.append(
            {
                "task_id": task_id,
                "name": task["name"],
                "baseline_start": task["baseline_start"],
                "baseline_finish": task["baseline_finish"],
                "duration_days": int(task["duration_days"]),
                "work_hours": float(task["work_hours"]),
                "remaining_work_hours": float(task["remaining_work_hours"]),
                "dependency_count": len(task.get("dependencies", [])),
                "early_start": fmt_date(early_row["early_start"]),
                "early_finish": fmt_date(early_row["early_finish"]),
                "late_start": fmt_date(late_row["late_start"]),
                "late_finish": fmt_date(late_row["late_finish"]),
                "total_float_days": total_float,
                "free_float_days": free_float,
                "is_critical": is_critical,
            }
        )

    critical_path = [
        row["task_id"] for row in rows if row["is_critical"]
    ]
    fs_lag_checks = []
    for task in baseline_tasks:
        for dep in task.get("dependencies", []):
            if dep["dependency_type"] != "finish_to_start":
                continue
            pred_id = dep["predecessor_id"]
            succ_id = task["task_id"]
            lag = int(dep.get("lag_days", 0))
            shift_days = fs_start_offset(duration_of(task)) + lag
            expected = calendar.shift(early[pred_id]["early_finish"], shift_days)
            fs_lag_checks.append(
                {
                    "predecessor_id": pred_id,
                    "successor_id": succ_id,
                    "lag_days": lag,
                    "shift_working_days": shift_days,
                    "expected_start": fmt_date(expected),
                }
            )

    return {
        "project_start": fmt_date(project_start),
        "project_end": fmt_date(project_end),
        "total_duration_days": (project_end - project_start).days + 1,
        "critical_path_tasks": critical_path,
        "fs_lag_checks": fs_lag_checks,
        "tasks": rows,
    }


def main() -> int:
    args = [arg for arg in sys.argv[1:] if arg != "--write"]
    write = "--write" in sys.argv[1:]
    path = Path(args[0]) if args else DEFAULT_FIXTURE
    fixture = json.loads(path.read_text(encoding="utf-8"))
    oracle = compute_oracle(fixture)
    if write:
        fixture["oracle"] = oracle
        path.write_text(json.dumps(fixture, indent=2) + "\n", encoding="utf-8")
        print(f"wrote schedule oracle: {path}")
        return 0
    if fixture.get("oracle") != oracle:
        expected = json.dumps(fixture.get("oracle"), indent=2, sort_keys=True)
        actual = json.dumps(oracle, indent=2, sort_keys=True)
        print("schedule oracle fixture mismatch", file=sys.stderr)
        print(f"expected:\n{expected}\nactual:\n{actual}", file=sys.stderr)
        return 1
    print(
        "schedule oracle PASS: "
        f"{len(oracle['tasks'])} tasks, "
        f"span={oracle['total_duration_days']}d, "
        f"critical={','.join(oracle['critical_path_tasks'])}, "
        f"fs_lag_checks={len(oracle['fs_lag_checks'])}"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
