#!/usr/bin/env python3
"""Turn the BotBook Lite TOC into Astro content and navigation.

Source of truth: botbook/editions/lite/toc.json. The generated files are
disposable; edit the TOC, not src/content.
"""
from __future__ import annotations

import json
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]  # repo root
TOC = ROOT / "botbook/editions/lite/toc.json"
SITE = Path(__file__).resolve().parents[1]
CONTENT = SITE / "src/content/lite/en"
NAV = SITE / "src/data/lite-nav.json"


def slugify(text: str) -> str:
    text = text.lower()
    text = re.sub(r"[^\w\s-]", "", text)
    text = re.sub(r"\s+", "-", text.strip())
    return text


def headings(markdown: str) -> list[dict]:
    out = []
    for line in markdown.splitlines():
        match = re.match(r"^(#{2,3})\s+(.+?)\s*$", line)
        if match:
            out.append(
                {
                    "depth": len(match.group(1)),
                    "text": match.group(2),
                    "id": slugify(match.group(2)),
                }
            )
    return out


def first_sentence(markdown: str, limit: int = 170) -> str:
    text = re.sub(r"```.*?```", "", markdown, flags=re.S)
    text = re.sub(r"[#>*_`\-]+", " ", text)
    text = re.sub(r"\s+", " ", text).strip()
    match = re.match(r"(.+?[.!?])(\s|$)", text)
    sentence = match.group(1) if match else text
    if len(sentence) > limit:
        sentence = sentence[: limit - 1].rstrip() + "…"
    return sentence


def main() -> int:
    data = json.loads(TOC.read_text(encoding="utf-8"))
    locale = "en"
    pages = data["page_content"]
    titles = {
        page["slug"]: page["titles"][locale]
        for part in data["parts"]
        for page in part["pages"]
    }

    CONTENT.mkdir(parents=True, exist_ok=True)
    for old in CONTENT.glob("*.md"):
        old.unlink()

    nav_parts = []
    order = 0
    for index, part in enumerate(data["parts"]):
        part_title = part["titles"][locale]
        part_pages = []
        for page in part["pages"]:
            slug = page["slug"]
            order += 1
            body = pages[slug][locale].strip()
            title = titles[slug]
            description = first_sentence(body)
            words = len(body.split())
            frontmatter = {
                "title": title,
                "part": part_title,
                "partIndex": index,
                "order": order,
                "slug": slug,
                "description": description,
                "minutes": max(1, round(words / 200)),
                "headings": headings(body),
            }
            lines = ["---"]
            for key, value in frontmatter.items():
                lines.append(f"{key}: {json.dumps(value, ensure_ascii=False)}")
            lines.append("---")
            lines.append("")
            lines.append(body)
            lines.append("")
            target = CONTENT / (slug.replace("/", "__") + ".md")
            target.write_text("\n".join(lines), encoding="utf-8")
            part_pages.append(
                {
                    "title": title,
                    "slug": slug,
                    "href": f"/lite/{locale}/{slug}.html",
                    "description": description,
                }
            )
        nav_parts.append(
            {
                "index": index,
                "title": part_title,
                "pages": part_pages,
            }
        )

    NAV.parent.mkdir(parents=True, exist_ok=True)
    NAV.write_text(
        json.dumps(
            {
                "book": "lite",
                "locale": locale,
                "title": "GB Lite",
                "parts": nav_parts,
            },
            ensure_ascii=False,
            indent=2,
        )
        + "\n",
        encoding="utf-8",
    )
    print(f"prepare-content: {order} pages, {len(nav_parts)} parts -> {CONTENT}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
