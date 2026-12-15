#!/usr/bin/env python3
"""Compare captured fixture bundles against explicitly reviewed baselines."""

import argparse
import json
from pathlib import Path
import shutil
import sys

from PIL import Image, ImageChops

from fixtures import CHROME, EPIC_IDS, NEGATIVE, required


def read_json(path):
    return json.loads(path.read_text(encoding="utf-8"))


def captures(root):
    return {path.parent.name: read_json(path) for path in root.glob("*/capture.json")}


def image(path):
    with Image.open(path) as png:
        return png.convert("RGB")


def changes(expected, actual):
    result = {}
    for key in sorted(expected.keys() | actual.keys()):
        left, right = expected.get(key), actual.get(key)
        if left == right:
            continue
        result[key] = {"expected": left, "actual": right}
        if type(left) in (int, float) and type(right) in (int, float):
            result[key]["delta"] = right - left
    return result


def compare_region(name, expected, actual, left, right, artifacts, force):
    metrics = changes(expected.get("metrics", {}), actual.get("metrics", {}))
    source, candidate = left / f"{name}.png", right / f"{name}.png"
    delta = None
    if source.is_file() and candidate.is_file():
        reference, observed = image(source), image(candidate)
        size = tuple(max(a, b) for a, b in zip(reference.size, observed.size))
        if reference.size != observed.size:
            metrics["pixels"] = {"expected": reference.size, "actual": observed.size,
                                 "delta": [b - a for a, b in zip(reference.size, observed.size)]}
        reference_pad, observed_pad = Image.new("RGB", size), Image.new("RGB", size)
        reference_pad.paste(reference)
        observed_pad.paste(observed)
        delta = ImageChops.difference(reference_pad, observed_pad)
        pixels = sum(pixel != (0, 0, 0) for pixel in delta.getdata())
    else:
        pixels = None
        metrics["image"] = {"expected": source.is_file(), "actual": candidate.is_file()}
    if not (force or metrics or pixels):
        return None
    out = artifacts / name
    out.mkdir(parents=True)
    if source.is_file():
        shutil.copyfile(source, out / "expected.png")
    if candidate.is_file():
        shutil.copyfile(candidate, out / "actual.png")
    if delta is not None:
        delta.point(lambda channel: min(255, channel * 4)).save(out / "diff.png")
    return {"metrics": metrics, "differentPixels": pixels}


def compare_case(expected, actual, left, right, artifacts):
    result = {
        "app": actual.get("app", expected.get("app")), "expectedRevision": expected.get("revision"),
        "actualRevision": actual.get("revision"), "errors": list(actual.get("errors", [])),
        "regions": {},
    }
    if not expected or not actual:
        result["errors"].append("missing reviewed baseline" if not expected else "missing capture")
    if expected.get("errors"):
        result["errors"].append("reference contains assertion failures")
    if expected and actual:
        expected_env, actual_env = expected["spec"].copy(), actual["spec"].copy()
        expected_env.pop("negative")
        actual_env.pop("negative")
        result["errors"].extend(key + " differs from reference" for key in ("chrome", "fonts", "accent", "paperToken", "inkToken")
                                if expected[key] != actual[key])
        if expected_env != actual_env:
            result["errors"].append("fixture settings differ from reference")
        if expected.get("chrome") != CHROME:
            result["errors"].append("reference Chrome version differs from pin")
    expected_regions, actual_regions = expected.get("regions", {}), actual.get("regions", {})
    for name in sorted(expected_regions.keys() | actual_regions.keys()):
        if not name or not all(char.isalnum() or char in "-_" for char in name):
            raise ValueError("Invalid region name")
        region = compare_region(name, expected_regions.get(name, {}), actual_regions.get(name, {}),
                                left, right, artifacts, bool(result["errors"]))
        if region:
            result["regions"][name] = region
    result["verdict"] = "fail" if result["errors"] or result["regions"] else "pass"
    return result


def control_detected(defect, result):
    regions, errors = result["regions"], result["errors"]
    if defect == "scheme":
        return any(error.startswith("scheme mismatch:") for error in errors)
    if defect == "shift":
        return regions.get("frame", {}).get("metrics", {}).get("x", {}).get("delta") == 1
    if defect == "stroke":
        return "stroke" in regions.get("send", {}).get("metrics", {})
    return any(error.startswith("new-chat: clipped label") for error in errors)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--expected", required=True, type=Path)
    parser.add_argument("--actual", required=True, type=Path)
    parser.add_argument("--inventory", required=True, type=Path)
    parser.add_argument("--exceptions", type=Path, help="Reviewed mapping from app ID to reason")
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args()
    expected, actual = captures(args.expected), captures(args.actual)
    inventory = read_json(args.inventory)
    ids = {entry["id"] for entry in inventory}
    exceptions = read_json(args.exceptions) if args.exceptions else {}
    if not EPIC_IDS <= ids or len(ids) != len(inventory):
        raise ValueError("Inventory must have one row per #3655 ID plus discovered apps")
    if exceptions.keys() - ids or any(not reason.strip() for reason in exceptions.values()):
        raise ValueError("Exceptions must give a reason for a known app ID")
    if any(capture["spec"]["negative"] for capture in expected.values()):
        raise ValueError("Reviewed baselines must contain clean captures only")
    args.out.mkdir(parents=True, exist_ok=False)
    normal_actual = {name for name, data in actual.items() if not data["spec"]["negative"]}
    cases = required(ids - exceptions.keys()) | expected.keys() | normal_actual
    report = {"cases": {}, "controls": {}, "apps": {}}
    for name in sorted(cases):
        reference, observed = expected.get(name, {}), actual.get(name, {})
        report["cases"][name] = compare_case(reference, observed, args.expected / name,
                                             args.actual / name, args.out / name)
    for entry in inventory:
        app = entry["id"]
        names = [name for name in report["cases"] if name.startswith(app + ".")]
        if app in exceptions and not names:
            coverage = {"verdict": "exception", "reason": exceptions[app]}
        else:
            passed = names and all(report["cases"][name]["verdict"] == "pass" for name in names)
            coverage = {"verdict": "pass" if passed else "fail", "cases": names}
        report["apps"][app] = {**entry, **coverage}
    for defect in NEGATIVE:
        results = {}
        for name, observed in actual.items():
            if observed["spec"]["negative"] != defect:
                continue
            baseline, suffix = name.rsplit(".", 1)
            if suffix != defect or baseline not in expected:
                continue
            results[name] = compare_case(expected[baseline], observed, args.expected / baseline,
                                         args.actual / name, args.out / name)
        detected = any(control_detected(defect, result) for result in results.values())
        report["controls"][defect] = {"verdict": "pass" if detected else "fail", "captures": results}
    path = args.out / "report.json"
    path.write_text(json.dumps(report, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    failures = sum(item["verdict"] == "fail" for group in report.values() for item in group.values())
    print(json.dumps({"report": str(path), "failures": failures}))
    return int(failures > 0)


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (ValueError, OSError, KeyError) as error:
        sys.exit(str(error))
