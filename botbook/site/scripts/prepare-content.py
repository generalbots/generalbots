#!/usr/bin/env python3
"""Turn the four English BotBook TOCs into Astro content and navigation.

Source of truth: botbook/editions/<book>/toc.json. Generated files are
disposable; edit the TOC, not src/content.
"""
from __future__ import annotations

import json
import re
import shutil
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]  # repo root
SITE = Path(__file__).resolve().parents[1]
CONTENT = SITE / "src/content"
NAV = SITE / "src/data/nav.json"
BOOKS = ["lite", "standard", "ops", "dev"]
SRC = ROOT / "botbook/src"
SUMMARY = SRC / "SUMMARY.md"

LINK = re.compile(r"\[([^\]]+)\]\(([^)\s]+?)(#[^)]*)?\)")
HREF = re.compile(r'(href=")([^"]+)(")')


def legacy_slug(path: Path) -> str:
    """README.md is the directory index on mdBook; keep that URL shape."""
    rel = path.relative_to(SRC)
    if rel.name == "README.md":
        parent = str(rel.parent)
        return "index" if parent == "." else f"{parent}/index"
    return str(rel)[:-3]


def rewrite_legacy_links(body: str, page: Path, known: set[str]) -> str:
    """Point links at published book addresses; drop links to unpublished pages.

    The old SUMMARY never published some targets (the guard list in AGENTS.md
    calls this out). A recovered page must not ship a 404: those links become
    plain text. Site paths (`/privacy`, `/terms`) are externalized to
    generalbots.org instead of pretending to be book chapters.
    """
    page_dir = page.parent

    def resolve_target(target: str) -> str | None:
        """Return the published book path, or None when it must be dropped."""
        if not target or target.startswith("#"):
            return target
        if re.match(r"^[a-z][a-z0-9+.-]*:", target):
            return target
        if target.startswith("/"):
            if target.startswith("/assets/"):
                return target
            path, _, frag = target.partition("#")
            slug = path.lstrip("/")
            if slug.endswith(".html"):
                slug = slug[: -len(".html")]
            if slug in known:
                return target
            return "https://generalbots.org" + path + (f"#{frag}" if frag else "")
        resolved = (page_dir / target).resolve()
        try:
            rel = resolved.relative_to(SRC.resolve())
        except ValueError:
            return target
        rel_text = str(rel)
        if target.endswith(".md"):
            slug = rel_text[:-3]
            if slug.endswith("/README"):
                slug = slug[: -len("/README")] + "/index"
            return f"/{slug}.html" if slug in known else None
        if target.endswith(".html"):
            slug = rel_text[: -len(".html")]
            return f"/{slug}.html" if slug in known else None
        if target.endswith("/"):
            slug = f"{rel_text.rstrip('/')}/index"
            return f"/{slug}.html" if slug in known else None
        if rel_text.startswith("assets/"):
            return f"/assets/{rel_text[len('assets/'):]}"
        return target

    def fix(target: str, anchor: str = "") -> str | None:
        resolved = resolve_target(target)
        return None if resolved is None else resolved + anchor

    def md(match: re.Match[str]) -> str:
        text, target, anchor = match.group(1), match.group(2), match.group(3) or ""
        resolved = fix(target, anchor)
        return text if resolved is None else f"[{text}]({resolved})"

    def html(match: re.Match[str]) -> str:
        resolved = fix(match.group(2))
        return match.group(0) if resolved is None else match.group(1) + resolved + match.group(3)

    return HREF.sub(html, LINK.sub(md, body))


def demote_h1(body: str) -> str:
    """The layout renders the page title. Keep extra H1s out of the body."""
    out: list[str] = []
    in_fence = False
    for line in body.splitlines():
        if line.lstrip().startswith("```"):
            in_fence = not in_fence
            out.append(line)
            continue
        if not in_fence and re.match(r"^#\s+\S", line):
            out.append("## " + line[2:].lstrip())
        else:
            out.append(line)
    return "\n".join(out)


def add_legacy(nav_books: dict[str, dict]) -> None:
    """Recover the previous book (src/SUMMARY.md) at its original addresses."""
    if not SUMMARY.is_file():
        return
    target_dir = CONTENT / "legacy" / "en"
    target_dir.mkdir(parents=True, exist_ok=True)
    for old in target_dir.glob("*.md"):
        old.unlink()

    parts: list[dict] = []
    current: dict | None = None
    seen: set[str] = set()
    part_title = "Front matter"

    for line in SUMMARY.read_text(encoding="utf-8").splitlines():
        heading = re.match(r"^#\s+(.+?)\s*$", line)
        if heading:
            current = None
            text = heading.group(1).strip()
            if not text.lower().startswith("summary"):
                part_title = text
            continue
        match = re.match(r"^\s*(?:[-*]\s+)?\[(.+?)\]\((.+?)\)\s*$", line)
        if not match:
            continue
        title, target = match.group(1).strip(), match.group(2).split("#")[0]
        if target.startswith(("http://", "https://")):
            continue
        path = (SRC / target.lstrip("./")).resolve()
        if not path.is_file() or path.suffix != ".md" or SRC.resolve() not in path.parents:
            continue
        slug = legacy_slug(path)
        if slug in seen or slug in {"index", "books"}:
            continue
        seen.add(slug)
        if current is None:
            current = {"index": len(parts), "title": part_title, "pages": []}
            parts.append(current)
        current["pages"].append({"slug": slug, "path": path, "title": title})

    known = {page["slug"] for part in parts for page in part["pages"]}
    order = 0
    nav_parts: list[dict] = []
    for part_index, part in enumerate(parts):
        nav_pages = []
        for page in part["pages"]:
            order += 1
            raw = page["path"].read_text(encoding="utf-8", errors="replace")
            if raw.startswith("---"):
                end = raw.find("\n---", 3)
                raw = raw[end + 4 :] if end != -1 else raw
            lines = raw.lstrip("\n").split("\n")
            if lines and re.match(r"^#\s+", lines[0]):
                body = "\n".join(lines[1:]).lstrip("\n")
            else:
                body = raw
            body = demote_h1(rewrite_legacy_links(body, page["path"], known))
            slug = page["slug"]
            description = first_sentence(body)
            minutes = max(1, round(len(body.split()) / 200))
            frontmatter = {
                "book": "legacy",
                "title": page["title"],
                "part": part["title"],
                "partIndex": part_index,
                "order": order,
                "pageSlug": slug,
                "description": description,
                "minutes": minutes,
                "headings": headings(body),
            }
            lines_out = ["---"]
            for key, value in frontmatter.items():
                lines_out.append(f"{key}: {json.dumps(value, ensure_ascii=False)}")
            lines_out.extend(["---", "", body, ""])
            (target_dir / (slug.replace("/", "__") + ".md")).write_text(
                "\n".join(lines_out), encoding="utf-8"
            )
            nav_pages.append(
                {
                    "title": page["title"],
                    "pageSlug": slug,
                    "href": f"/{slug}.html",
                    "description": description,
                    "minutes": minutes,
                }
            )
        nav_parts.append({"index": part_index, "title": part["title"], "pages": nav_pages})

    nav_books["legacy"] = {
        "book": "legacy",
        "locale": "en",
        "title": "Reference",
        "pageCount": order,
        "parts": nav_parts,
    }
    print(f"prepare-content: legacy: {order} pages, {len(nav_parts)} parts")


def first_sentence(markdown: str, limit: int = 170) -> str:
    text = re.sub(r"```.*?```", "", markdown, flags=re.S)
    text = re.sub(r"[#>*_`\-]+", " ", text)
    text = re.sub(r"\s+", " ", text).strip()
    match = re.match(r"(.+?[.!?])(\s|$)", text)
    sentence = match.group(1) if match else text
    if len(sentence) > limit:
        sentence = sentence[: limit - 1].rstrip() + "…"
    return sentence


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


def sync_assets() -> None:
    """Serve the book's real assets (screens, diagrams) from public/assets."""
    source = SRC / "assets"
    target = SITE / "public" / "assets"
    if source.is_dir():
        target.mkdir(parents=True, exist_ok=True)
        shutil.copytree(source, target, dirs_exist_ok=True)


def main() -> int:
    sync_assets()
    nav_books: dict[str, dict] = {}
    locale = "en"
    for book in BOOKS:
        toc = ROOT / f"botbook/editions/{book}/toc.json"
        data = json.loads(toc.read_text(encoding="utf-8"))
        pages = data["page_content"]
        titles = {
            page["slug"]: page["titles"][locale]
            for part in data["parts"]
            for page in part["pages"]
        }

        target_dir = CONTENT / book / locale
        target_dir.mkdir(parents=True, exist_ok=True)
        for old in target_dir.glob("*.md"):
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
                minutes = max(1, round(len(body.split()) / 200))
                frontmatter = {
                    "book": book,
                    "title": title,
                    "part": part_title,
                    "partIndex": index,
                    "order": order,
                    "pageSlug": slug,
                    "description": description,
                    "minutes": minutes,
                    "headings": headings(body),
                }
                lines = ["---"]
                for key, value in frontmatter.items():
                    lines.append(f"{key}: {json.dumps(value, ensure_ascii=False)}")
                lines.append("---")
                lines.append("")
                lines.append(body)
                lines.append("")
                target = target_dir / (slug.replace("/", "__") + ".md")
                target.write_text("\n".join(lines), encoding="utf-8")
                part_pages.append(
                    {
                        "title": title,
                        "pageSlug": slug,
                        "href": f"/{book}/{locale}/{slug}.html",
                        "description": description,
                        "minutes": minutes,
                    }
                )
            nav_parts.append(
                {
                    "index": index,
                    "title": part_title,
                    "pages": part_pages,
                }
            )

        nav_books[book] = {
            "book": book,
            "locale": locale,
            "title": titles[next(iter(titles))],
            "pageCount": order,
            "parts": nav_parts,
        }
        print(f"prepare-content: {book}: {order} pages, {len(nav_parts)} parts")

    add_legacy(nav_books)

    NAV.parent.mkdir(parents=True, exist_ok=True)
    NAV.write_text(
        json.dumps({"locale": locale, "books": nav_books}, ensure_ascii=False, indent=2)
        + "\n",
        encoding="utf-8",
    )
    print(f"prepare-content: wrote {NAV.relative_to(SITE)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
