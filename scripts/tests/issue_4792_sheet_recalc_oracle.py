#!/usr/bin/env python3
"""Independent spreadsheet recalculation oracle for issue #4792 C4 evidence.

The oracle parses and evaluates the small formula subset used by the fixture
(cell/range references, cross-sheet references, SUM, AVERAGE and arithmetic)
with exact rational arithmetic. It never imports or calls the Rust formula
engine. The same fixture is consumed by botsheet-core's recalc oracle test.

Usage:
  python3 scripts/tests/issue_4792_sheet_recalc_oracle.py          # verify
  python3 scripts/tests/issue_4792_sheet_recalc_oracle.py --write  # refresh
"""
from __future__ import annotations

import copy
import json
import re
import sys
from decimal import Decimal, localcontext
from fractions import Fraction
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
DEFAULT_FIXTURE = (
    ROOT
    / "botserver/crates/botsheet-core/tests/fixtures/recalc_oracle_4792.json"
)
TOKEN_RE = re.compile(r"\s*(\d+(?:\.\d+)?|[A-Za-z_][A-Za-z0-9_]*|[+\-*/(),:!])")
CELL_REF_RE = re.compile(r"^\$?([A-Za-z]{1,3})\$?(\d+)$")


def col_index(letters: str) -> int:
    value = 0
    for char in letters.upper():
        value = value * 26 + (ord(char) - ord("A") + 1)
    return value - 1


def parse_cell_ref(token: str) -> tuple[int, int] | None:
    match = CELL_REF_RE.match(token)
    if not match:
        return None
    letters, digits = match.groups()
    return int(digits) - 1, col_index(letters)


def tokenize(formula: str) -> list[str]:
    text = formula[1:] if formula.startswith("=") else formula
    tokens: list[str] = []
    pos = 0
    while pos < len(text):
        match = TOKEN_RE.match(text, pos)
        if not match:
            if text[pos:].strip() == "":
                break
            raise ValueError(f"unexpected formula text at {pos}: {text[pos:]!r}")
        tokens.append(match.group(1))
        pos = match.end()
    return tokens


class WorkbookOracle:
    def __init__(self, worksheets: list[dict]):
        self.sheets: dict[str, dict[tuple[int, int], dict]] = {}
        for sheet in worksheets:
            cells: dict[tuple[int, int], dict] = {}
            for cell in sheet.get("cells", []):
                cells[(int(cell["row"]), int(cell["col"]))] = {
                    key: value for key, value in cell.items() if key not in ("row", "col")
                }
            self.sheets[sheet["name"]] = cells
        self.memo: dict[tuple[str, int, int], Fraction] = {}
        self.stack: set[tuple[str, int, int]] = set()

    def sheet_name(self, name: str) -> str:
        for candidate in self.sheets:
            if candidate.lower() == name.lower():
                return candidate
        raise ValueError(f"unknown worksheet {name}")

    def cell_value(self, sheet: str, row: int, col: int) -> Fraction:
        sheet = self.sheet_name(sheet)
        key = (sheet, row, col)
        if key in self.memo:
            return self.memo[key]
        if key in self.stack:
            raise ValueError(f"formula cycle at {sheet}!{row},{col}")
        cell = self.sheets[sheet].get((row, col))
        if cell is None:
            return Fraction(0)
        self.stack.add(key)
        try:
            if "formula" in cell:
                value = self.evaluate_formula(sheet, cell["formula"])
            else:
                raw = str(cell.get("value", "")).strip()
                value = Fraction(raw) if raw else Fraction(0)
        finally:
            self.stack.remove(key)
        self.memo[key] = value
        return value

    def evaluate_formula(self, sheet: str, formula: str) -> Fraction:
        parser = FormulaParser(self, sheet, tokenize(formula))
        value = parser.expression()
        if parser.peek() is not None:
            raise ValueError(f"unconsumed formula tokens {parser.tokens[parser.pos:]}")
        return value

    def evaluate_all(self) -> dict[str, dict[str, str]]:
        result: dict[str, dict[str, str]] = {}
        for name, cells in self.sheets.items():
            rendered: dict[str, str] = {}
            for (row, col) in cells:
                rendered[f"{row},{col}"] = format_fraction(
                    self.cell_value(name, row, col)
                )
            result[name] = rendered
        return result


class FormulaParser:
    def __init__(self, oracle: WorkbookOracle, sheet: str, tokens: list[str]):
        self.oracle = oracle
        self.sheet = sheet
        self.tokens = tokens
        self.pos = 0

    def peek(self) -> str | None:
        if self.pos >= len(self.tokens):
            return None
        return self.tokens[self.pos]

    def take(self) -> str:
        token = self.peek()
        if token is None:
            raise ValueError("unexpected end of formula")
        self.pos += 1
        return token

    def expect(self, expected: str) -> None:
        token = self.take()
        if token != expected:
            raise ValueError(f"expected {expected!r}, got {token!r}")

    def expression(self) -> Fraction:
        value = self.term()
        while self.peek() in ("+", "-"):
            operator = self.take()
            right = self.term()
            value = value + right if operator == "+" else value - right
        return value

    def term(self) -> Fraction:
        value = self.factor()
        while self.peek() in ("*", "/"):
            operator = self.take()
            right = self.factor()
            if operator == "*":
                value *= right
            else:
                if right == 0:
                    raise ValueError("division by zero")
                value /= right
        return value

    def factor(self) -> Fraction:
        token = self.take()
        if token == "+":
            return self.factor()
        if token == "-":
            return -self.factor()
        if token == "(":
            value = self.expression()
            self.expect(")")
            return value
        if re.fullmatch(r"\d+(?:\.\d+)?", token):
            return Fraction(token)
        if re.fullmatch(r"[A-Za-z_][A-Za-z0-9_]*", token):
            if self.peek() == "(":
                self.take()
                args = self.function_args()
                upper = token.upper()
                numbers = [number for group in args for number in group]
                if upper == "SUM":
                    return sum(numbers, Fraction(0))
                if upper in ("AVERAGE", "AVG"):
                    if not numbers:
                        raise ValueError("AVERAGE over empty range")
                    return sum(numbers, Fraction(0)) / len(numbers)
                raise ValueError(f"unsupported function {token}")
            if self.peek() == "!":
                self.take()
                target_sheet = self.oracle.sheet_name(token)
                cell_token = self.take()
                if self.peek() == ":":
                    self.take()
                    end_token = self.take()
                    return self.read_range_value(
                        target_sheet, cell_token, end_token
                    )
                parsed = parse_cell_ref(cell_token)
                if parsed is None:
                    raise ValueError(f"bad cell reference {cell_token}")
                return self.oracle.cell_value(target_sheet, *parsed)
            parsed = parse_cell_ref(token)
            if parsed is not None:
                return self.oracle.cell_value(self.sheet, *parsed)
        raise ValueError(f"unsupported formula token {token!r}")

    def function_args(self) -> list[list[Fraction]]:
        groups: list[list[Fraction]] = []
        if self.peek() == ")":
            self.take()
            return groups
        while True:
            groups.append(self.argument_values())
            token = self.take()
            if token == ")":
                break
            if token != ",":
                raise ValueError(f"expected ',' or ')', got {token!r}")
        return groups

    def argument_values(self) -> list[Fraction]:
        token = self.peek()
        if token is None:
            raise ValueError("missing function argument")
        # Range argument (local or cross-sheet).
        start_pos = self.pos
        sheet = self.sheet
        if (
            re.fullmatch(r"[A-Za-z_][A-Za-z0-9_]*", token)
            and parse_cell_ref(token) is None
            and self.pos + 1 < len(self.tokens)
            and self.tokens[self.pos + 1] == "!"
        ):
            sheet = self.oracle.sheet_name(self.tokens[self.pos])
            self.pos += 2
            start_token = self.take()
        else:
            start_token = self.take()
        if self.peek() == ":":
            self.take()
            end_token = self.take()
            if parse_cell_ref(start_token) is None or parse_cell_ref(end_token) is None:
                raise ValueError(f"invalid range {start_token}:{end_token}")
            return self.range_values(sheet, start_token, end_token)
        # Not a range: rewind and parse as an ordinary arithmetic expression.
        self.pos = start_pos
        return [self.expression()]

    def range_values(self, sheet: str, start_token: str, end_token: str) -> list[Fraction]:
        start = parse_cell_ref(start_token)
        end = parse_cell_ref(end_token)
        if start is None or end is None:
            raise ValueError("invalid range")
        row_lo, row_hi = sorted((start[0], end[0]))
        col_lo, col_hi = sorted((start[1], end[1]))
        values: list[Fraction] = []
        for row in range(row_lo, row_hi + 1):
            for col in range(col_lo, col_hi + 1):
                values.append(self.oracle.cell_value(sheet, row, col))
        return values

    def read_range_value(self, sheet: str, start_token: str, end_token: str) -> Fraction:
        raise ValueError("range cannot be used as a scalar value")


def format_fraction(value: Fraction) -> str:
    if value.denominator == 1:
        return str(value.numerator)
    denominator = value.denominator
    for factor in (2, 5):
        while denominator % factor == 0:
            denominator //= factor
    if denominator != 1:
        raise ValueError(f"non-terminating oracle value {value}")
    with localcontext() as context:
        context.prec = 28
        decimal_value = Decimal(value.numerator) / Decimal(value.denominator)
        text = format(decimal_value, "f")
    if "." in text:
        text = text.rstrip("0").rstrip(".")
    return text


def compute_expected(fixture: dict) -> dict:
    initial = WorkbookOracle(copy.deepcopy(fixture["worksheets"])).evaluate_all()
    after = WorkbookOracle(copy.deepcopy(fixture["worksheets"]))
    edit = fixture.get("edit")
    if edit is not None:
        sheet = after.sheet_name(edit["worksheet"])
        after.sheets[sheet][(int(edit["row"]), int(edit["col"]))] = {
            "value": str(edit["value"])
        }
    return {
        "initial": initial,
        "after_edit": after.evaluate_all(),
    }


def main() -> int:
    args = [arg for arg in sys.argv[1:] if arg != "--write"]
    write = "--write" in sys.argv[1:]
    path = Path(args[0]) if args else DEFAULT_FIXTURE
    fixture = json.loads(path.read_text(encoding="utf-8"))
    expected = compute_expected(fixture)
    if write:
        fixture["expected"] = expected
        path.write_text(json.dumps(fixture, indent=2) + "\n", encoding="utf-8")
        print(f"wrote sheet recalc oracle: {path}")
        return 0
    if fixture.get("expected") != expected:
        print("sheet recalc oracle fixture mismatch", file=sys.stderr)
        print(
            json.dumps(fixture.get("expected"), indent=2, sort_keys=True),
            file=sys.stderr,
        )
        print(json.dumps(expected, indent=2, sort_keys=True), file=sys.stderr)
        return 1
    cells = sum(len(cells) for cells in expected["initial"].values())
    print(
        "sheet recalc oracle PASS: "
        f"{len(expected['initial'])} worksheets, {cells} cells, "
        f"initial+after_edit matched"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
