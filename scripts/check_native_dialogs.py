#!/usr/bin/env python3
"""Native dialog guard (issues #2297/#2295, hardened for #3553).

Suite UI must use the themed in-app dialogs (GBModal / GBToasts / GBAlerts)
instead of blocking browser dialogs: alert/confirm/prompt are blocked inside
the desktop-shell webview and cannot be themed or cancelled safely. The GB
dialog systems themselves are exempt because they own the isolated fallback.

The scan covers direct calls, ``.call``/``.apply`` wrappers, host aliases
(``window``, ``globalThis``, ``self``, ``top``, ``parent``) and computed member
calls, while ignoring comments, quoted sanitizer vectors and shadowed locals.

Popups follow the same rule: only the shared GBOpen helper calls
``window.open``. ``GBOpen.app()`` opens a suite app in the window manager and
``GBOpen.external()`` creates one safe tab for an external URL.


Usage:
    python3 scripts/check_native_dialogs.py --check
    python3 scripts/check_native_dialogs.py --list
    python3 scripts/check_native_dialogs.py --self-test
    python3 scripts/check_native_dialogs.py --root <repo>

Exit codes: 0 clean, 1 violations found.
"""

from __future__ import annotations

import argparse
import contextlib
import io
import re
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SCAN_ROOT = Path("botui/ui")
SUFFIXES = (".js", ".html")
SKIP_SEGMENTS = ("vendor", "node_modules", "tests")
SKIP_SUFFIXES = (".orig",)
# The GB dialog systems own the isolated-browser fallback to the native APIs.
ALLOWED_FILES = frozenset({
    Path("botui/ui/suite/js/gb-modal.js"),
    Path("botui/ui/suite/js/gb-shared.js"),
    Path("botui/ui/suite/js/gb-alerts.js"),
    Path("botui/ui/suite/js/gb-toasts.js"),
})
# GBOpen owns the single raw `window.open` call.
ALLOWED_OPEN_FILES = frozenset({
    Path("botui/ui/suite/js/gb-open.js"),
})
DIALOG_HOST = r"(?:(?:window|globalThis|self|top|parent)\s*\.\s*)?"
NATIVE_DIALOG = re.compile(
    rf"(?<![\w$.'\"`]){DIALOG_HOST}(alert|confirm|prompt)\s*(?:\.\s*(?:call|apply)\s*)?\("
)
COMPUTED_DIALOG = re.compile(
    r"(?<![\w$.'\"`])(?:window|globalThis|self|top|parent)\s*\[\s*(['\"])(alert|confirm|prompt)\1\s*\]\s*\("
)
OPEN_HOST = r"(?:window|globalThis|self|top|parent)"
RAW_OPEN = re.compile(
    rf"(?<![\w$.'\"`]){OPEN_HOST}\s*\.\s*open\s*(?:\.\s*(?:call|apply)\s*)?\("
)
COMPUTED_OPEN = re.compile(
    r"(?<![\w$.'\"`])(?:window|globalThis|self|top|parent)\s*\[\s*(['\"])open\1\s*\]\s*\("
)
BLOCK_COMMENT = re.compile(r"/\*.*?\*/", re.DOTALL)
HTML_COMMENT = re.compile(r"<!--.*?-->", re.DOTALL)
LINE_COMMENT = re.compile(r"(?<![:\\])//[^\n]*")
INLINE_HANDLER = re.compile(
    r"\bon[a-z]+\s*=\s*(?:\"([^\"]*)\"|'([^']*)')", re.IGNORECASE
)
FUNCTION_DECL = re.compile(r"\bfunction\s+(?:alert|confirm|prompt)\b")


def _strip_strings(text: str) -> str:
    """Blank quoted contents with a small state machine.

    Regex pairing fails on a sanitizer vector such as
    ``{ html: "<script>alert(1)</script>" }`` when a single quote inside the
    double-quoted string starts a false pair. Walking the text keeps the real
    delimiter and preserves the executable `alert(` outside the quote only.
    """
    out = []
    quote = ""
    escaped = False
    for char in text:
        if quote:
            if escaped:
                escaped = False
                continue
            if char == "\\":
                escaped = True
                continue
            if char == "\n":
                # A single/double quoted JS string cannot span a raw newline;
                # a regex literal like /['"]/ must not swallow the next lines.
                # Keep the newline in either case so reported line numbers stay
                # aligned with the source file.
                if quote != "`":
                    quote = ""
                out.append(char)
                continue
            if char == quote:
                quote = ""
                out.append(char)
            continue
        if char in "'\"`":
            quote = char
            out.append(char)
            continue
        out.append(char)
    return "".join(out)


def _strip_comments(text: str) -> str:
    """Blank comments but keep quoted text and executable call syntax."""
    text = BLOCK_COMMENT.sub("", text)
    text = HTML_COMMENT.sub("", text)
    return LINE_COMMENT.sub("", text)


def _strip_non_executable(text: str) -> str:
    """Blank comments and string contents while keeping call syntax.

    A dialog name inside a quoted sanitizer vector or a comment is not an
    executable call; `alert("x")` keeps its `alert(` prefix because only the
    quoted contents are removed.
    """
    return _strip_strings(_strip_comments(text))


def _in_quoted(text: str, position: int) -> bool:
    """Return True when ``position`` falls inside a quoted JS literal."""
    quote = ""
    escaped = False
    for char in text[:position]:
        if quote:
            if escaped:
                escaped = False
            elif char == "\\":
                escaped = True
            elif char == "\n" and quote != "`":
                quote = ""
            elif char == quote:
                quote = ""
        elif char in "'\"`":
            quote = char
    return bool(quote)


def _computed_matches(text: str) -> list[re.Match[str]]:
    """Return executable ``window["alert"](...)`` style calls outside strings."""
    return [
        match
        for match in COMPUTED_DIALOG.finditer(text)
        if not _in_quoted(text, match.start())
    ]


def _executable_matches(text: str) -> list[re.Match[str]]:
    matches = []
    for match in NATIVE_DIALOG.finditer(text):
        prefix = text[max(0, match.start() - 12):match.start()]
        if FUNCTION_DECL.search(prefix):
            continue
        if re.search(r"\bfunction\s+$", prefix):
            continue
        # A local function/closure bound to the same name (`var prompt =
        # function () {}`) is shadowing, not the browser API.
        if re.search(r"(?:=|:)\s*$", prefix):
            continue
        matches.append(match)
    return matches


def _open_matches(text: str) -> list[re.Match[str]]:
    """Return executable host.open() matches outside strings."""
    return list(RAW_OPEN.finditer(text))


def scan_open_text(text: str) -> list[int]:
    """Return 1-based line numbers of executable raw window.open calls."""
    lines: set[int] = set()
    stripped = _strip_non_executable(text)
    for match in _open_matches(stripped):
        lines.add(stripped.count("\n", 0, match.start()) + 1)
    commentless = _strip_comments(text)
    for match in COMPUTED_OPEN.finditer(commentless):
        if not _in_quoted(commentless, match.start()):
            lines.add(commentless.count("\n", 0, match.start()) + 1)
    for match in INLINE_HANDLER.finditer(text):
        if _in_quoted(text, match.start()):
            continue
        value = match.group(1) if match.group(1) is not None else match.group(2) or ""
        stripped_value = _strip_non_executable(value)
        if _open_matches(stripped_value) or COMPUTED_OPEN.search(_strip_comments(value)):
            lines.add(text.count("\n", 0, match.start()) + 1)
    return sorted(lines)


def scan_text(text: str) -> list[int]:
    """Return 1-based line numbers of executable native dialog calls."""
    lines: set[int] = set()
    stripped = _strip_non_executable(text)
    for match in _executable_matches(stripped):
        lines.add(stripped.count("\n", 0, match.start()) + 1)
    commentless = _strip_comments(text)
    for match in _computed_matches(commentless):
        lines.add(commentless.count("\n", 0, match.start()) + 1)
    # Inline HTML handlers are executable but sit inside an attribute string
    # that the general pass strips. Scan their values on their own.
    for match in INLINE_HANDLER.finditer(text):
        # A sanitizer vector inside a JS string can contain `onerror="alert(1)"`
        # without being an HTML attribute on the page.
        if _in_quoted(text, match.start()):
            continue
        value = match.group(1) if match.group(1) is not None else match.group(2) or ""
        stripped_value = _strip_non_executable(value)
        if _executable_matches(stripped_value) or _computed_matches(_strip_comments(value)):
            lines.add(text.count("\n", 0, match.start()) + 1)
    return sorted(lines)



def candidates(root: Path) -> list[Path]:
    base = root / SCAN_ROOT
    if not base.is_dir():
        return []
    files = []
    for path in base.rglob("*"):
        if not path.is_file() or path.suffix.lower() not in SUFFIXES:
            continue
        if any(part in SKIP_SEGMENTS for part in path.parts):
            continue
        if any(str(path).endswith(suffix) for suffix in SKIP_SUFFIXES):
            continue
        if path.relative_to(root) in ALLOWED_FILES:
            continue
        files.append(path)
    return sorted(files)


def check(root: Path) -> int:
    violations = 0
    for path in candidates(root):
        try:
            text = path.read_text(encoding="utf-8", errors="replace")
        except OSError as exc:
            print(f"warning: cannot read {path}: {exc}", file=sys.stderr)
            continue
        for line in scan_text(text):
            print(
                f"{path.relative_to(root)}:{line}: native dialog call; "
                "use GBModal / GBToasts / GBAlerts"
            )
            violations += 1
        if path.relative_to(root) not in ALLOWED_OPEN_FILES:
            for line in scan_open_text(text):
                print(
                    f"{path.relative_to(root)}:{line}: raw window.open call; "
                    "use GBOpen.app / GBOpen.external / GBOpen.popup"
                )
                violations += 1
    if violations:
        print(f"\n{violations} native dialog or popup call(s) in first-party UI.")
        return 1
    print(
        "no native alert/confirm/prompt or raw window.open calls in first-party UI "
        "(GB dialog and GBOpen systems exempt)"
    )
    return 0


def list_sites(root: Path) -> int:
    total = 0
    for path in candidates(root):
        try:
            text = path.read_text(encoding="utf-8", errors="replace")
        except OSError:
            continue
        for line in scan_text(text):
            print(f"{path.relative_to(root)}:{line} native-dialog")
            total += 1
        if path.relative_to(root) not in ALLOWED_OPEN_FILES:
            for line in scan_open_text(text):
                print(f"{path.relative_to(root)}:{line} window-open")
                total += 1
    print(f"\n{total} site(s)")
    return 0


def self_test() -> int:
    bad = [
        'window.alert("x")',
        'window.confirm("x")',
        'window.prompt("x", "y")',
        'globalThis.alert("x")',
        "if (ok) window . confirm (msg);",
        'alert("bare")',
        'if (confirm("bare?")) go();',
        'onclick="prompt(\'name\')"',
        "window.alert(1)",
        'self.confirm("x")',
        'top.prompt("x")',
        'parent.alert("x")',
        'window["alert"]("x")',
        "globalThis['confirm']('x')",
        'window.confirm.call(window, "x")',
        'onclick="self.alert(\'x\')"',
        'window.open("https://example.test")',
        'self.open("https://example.test")',
        'window["open"]("https://example.test")',
        'onclick="window.open(\'/suite/desktop.html\')"',
    ]
    good = [
        'GBModal.confirm(message, onYes)',
        'GBModal.prompt(message, fallback, title, onOk)',
        'GBToasts.show(title, message, "info")',
        "// native dialogs are forbidden in the suite",
        "var fn = alert;",
        'var fixture = "<script>alert(1)</script>";',
        "function prompt() { return null; }",
        "var local = prompt();",
        '<!-- #2307 replaces native confirm() -->',
        'var fixture = \'window["alert"]("x")\';',
        'dialog.prompt("themed")',
        'var copy = { alert: "text" };',
        'GBOpen.external("https://example.test")',
        'GBOpen.app("terminal", {})',
        'var fixture = "window.open(\'/suite/desktop.html\')";',
        'dialog.open("file")',
        'function open() { return null; }',
    ]
    failures = 0
    for line in bad:
        if not scan_text(line) and not scan_open_text(line):
            print(f"self-test: missed {line}")
            failures += 1
    for line in good:
        if scan_text(line) or scan_open_text(line):
            print(f"self-test: false positive on {line}")
            failures += 1

    # End-to-end: a synthetic first-party file must fail --check, and the
    # themed replacement must pass. Runs entirely under a temporary root.
    with tempfile.TemporaryDirectory(prefix="native-dialog-guard-") as tmp:
        sandbox = Path(tmp)
        scan_dir = sandbox / SCAN_ROOT / "suite"
        scan_dir.mkdir(parents=True)
        synthetic = scan_dir / "synthetic.js"
        synthetic.write_text('window.alert("synthetic");\n', encoding="utf-8")
        output = io.StringIO()
        with contextlib.redirect_stdout(output):
            status = check(sandbox)
        if status != 1 or "synthetic.js:1" not in output.getvalue():
            print("self-test: --check did not catch the synthetic violation")
            failures += 1
        synthetic.write_text('window.open("/suite/desktop.html");\n', encoding="utf-8")
        open_output = io.StringIO()
        with contextlib.redirect_stdout(open_output):
            status = check(sandbox)
        if status != 1 or "raw window.open" not in open_output.getvalue():
            print("self-test: --check did not catch the synthetic window.open")
            failures += 1
        synthetic.write_text(
            'GBModal.alert("themed");\nGBOpen.external("https://example.test");\n',
            encoding="utf-8",
        )
        clean_output = io.StringIO()
        with contextlib.redirect_stdout(clean_output):
            status = check(sandbox)
        if status != 0:
            print("self-test: --check reported a false positive on a themed dialog")
            failures += 1

    if failures:
        return 1
    print("self-test ok (synthetic window.alert and window.open caught by --check)")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--root", type=Path, default=ROOT)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--check", action="store_true", default=True)
    mode.add_argument("--list", action="store_true")
    mode.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    if args.self_test:
        return self_test()
    root = args.root.resolve()
    if args.list:
        return list_sites(root)
    return check(root)


if __name__ == "__main__":
    raise SystemExit(main())
