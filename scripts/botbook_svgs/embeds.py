"""Page embeds: every suite figure is wrapped in the scrollable figure block.

A 960 px artwork pasted into mdBook's 750 px column already shrinks to 0.781×;
on a phone the column is ~335 px and the labels would render at 4 px. The
generated wrapper keeps the drawing at a legible minimum width and lets the
figure scroll sideways on narrow screens instead of shrinking the labels.

The wrapper is generated, never hand-edited: ``--check`` fails with ``EMBED``
when a page carries a bare ``<img>``/markdown image, a different wrapper, or a
stale ``width``/``height`` (a flow that gained a step is taller and its aspect
box has to follow).
"""

from __future__ import annotations

import re
from xml.sax.saxutils import escape, unescape

QUOTES = {'"': "&quot;"}

MIN_WIDTH = 720

_FULL_WRAPPER = re.compile(
    r'<figure class="gb-screen"><div class="gb-screen-scroll">'
    r'<img src="(?P<src>[^"]*assets/suite/(?P<name>[a-z0-9-]+\.svg))" '
    r'alt="(?P<alt>[^"]*)" width="(?P<w>\d+)" height="(?P<h>\d+)">'
    r"</div></figure>"
)
_ANY_WRAPPER = re.compile(
    r'<figure class="gb-screen"><div class="gb-screen-scroll">'
    r'<img\b[^>]*src="(?P<src>[^"]*assets/suite/[a-z0-9-]+\.svg)"[^>]*>'
    r"</div></figure>"
)
_BARE_IMG = re.compile(r'<img\b[^>]*src="(?P<src>[^"]*assets/suite/[a-z0-9-]+\.svg)"[^>]*>')
_MD_IMG = re.compile(r"!\[(?P<alt>[^\]]*)\]\((?P<src>[^)]*assets/suite/[a-z0-9-]+\.svg)\)")
_ALT = re.compile(r'\balt="([^"]*)"')
_NAME = re.compile(r"assets/suite/([a-z0-9-]+\.svg)")


def wrapper(src: str, alt: str, width: int, height: int) -> str:
    return (
        '<figure class="gb-screen"><div class="gb-screen-scroll">'
        f'<img src="{src}" alt="{escape(alt, QUOTES)}" width="{width}" height="{height}">'
        "</div></figure>"
    )


def dims(svg: str) -> tuple[int, int]:
    width = re.search(r'\bwidth="(\d+)"', svg)
    height = re.search(r'\bheight="(\d+)"', svg)
    if width is None or height is None:
        raise SystemExit("embeds: generated SVG has no width/height")
    return int(width.group(1)), int(height.group(1))


def rewrite(text: str, sizes: dict[str, tuple[int, int]]) -> tuple[str, int]:
    """Turn every suite figure on a page into the canonical wrapper."""
    count = 0

    def unwrap(match: re.Match[str]) -> str:
        alt = _ALT.search(match.group(0))
        alt_text = unescape(alt.group(1)) if alt else ""
        return f'<img src="{match.group("src")}" alt="{escape(alt_text, QUOTES)}">'

    # Normalise an existing wrapper back to a bare image first, so the rewrite
    # below is the only place that decides what the wrapper looks like.
    text = _ANY_WRAPPER.sub(unwrap, text)

    def wrap(src: str, alt: str) -> str:
        name = _NAME.search(src)
        if name is None or name.group(1) not in sizes:
            return ""
        width, height = sizes[name.group(1)]
        return wrapper(src, alt, width, height)

    def bare(match: re.Match[str]) -> str:
        nonlocal count
        alt = _ALT.search(match.group(0))
        built = wrap(match.group("src"), unescape(alt.group(1)) if alt else "")
        if not built:
            return match.group(0)
        count += 1
        return built

    def markdown(match: re.Match[str]) -> str:
        nonlocal count
        built = wrap(match.group("src"), match.group("alt"))
        if not built:
            return match.group(0)
        count += 1
        return built

    text = _BARE_IMG.sub(bare, text)
    text = _MD_IMG.sub(markdown, text)
    return text, count


def problems(text: str, sizes: dict[str, tuple[int, int]]) -> list[str]:
    """Embed failures for one page: bare images, wrong wrapper, stale size."""
    issues: list[str] = []
    canonical = {match.span(): match for match in _FULL_WRAPPER.finditer(text)}
    wrapped: list[tuple[int, int]] = []
    for match in _ANY_WRAPPER.finditer(text):
        line = text.count("\n", 0, match.start()) + 1
        wrapped.append(match.span())
        exact = canonical.get(match.span())
        if exact is None:
            issues.append(f"EMBED line {line}: gb-screen wrapper is not the generated form")
            continue
        name = exact.group("name")
        expected = sizes.get(name)
        if expected is None:
            continue
        declared = (int(exact.group("w")), int(exact.group("h")))
        if declared != expected:
            issues.append(
                f"EMBED line {line}: {name} declares {declared[0]}x{declared[1]}, asset is "
                f"{expected[0]}x{expected[1]}"
            )
    masked = list(text)
    for start, end in wrapped:
        masked[start:end] = " " * (end - start)
    remaining = "".join(masked)
    for match in _BARE_IMG.finditer(remaining):
        line = remaining.count("\n", 0, match.start()) + 1
        issues.append(f"EMBED line {line}: bare <img> for {match.group('src').rsplit('/', 1)[-1]}")
    for match in _MD_IMG.finditer(remaining):
        line = remaining.count("\n", 0, match.start()) + 1
        issues.append(f"EMBED line {line}: markdown image for {match.group('src').rsplit('/', 1)[-1]}")
    return issues
