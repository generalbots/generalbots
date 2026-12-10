"""OCR backends.

min tier: Tesseract via pytesseract — CPU-only, no GPU needed. Kept as the
fallback for hosts with no accelerator, even though it is the weakest option:
it flattens tables and is out of scope for handwriting.
max tier: PaddleOCR-VL-1.6 — 0.9B VLM, 96.3% on OmniDocBench v1.6, Apache 2.0.
"""

import io
import re
import shutil
import subprocess
from typing import Optional

from ...core.config import settings
from ...core.logging import get_logger
from ..errors import BackendNotLoadedError
from .base import Backend
from .sources import PADDLE_OCR_MODEL, resolve_model_source

logger = get_logger("backends.ocr")


class TesseractBackend(Backend):
    """Tesseract via pytesseract. min tier default, CPU-only."""

    name = "tesseract"
    capability = "ocr"

    def is_available(self) -> bool:
        if shutil.which("tesseract"):
            return True
        try:
            import pytesseract  # noqa: F401

            # The pip package does not install the system binary; without it
            # every call raises, so probe the binary too.
            pytesseract.get_tesseract_version()
            return True
        except Exception:  # noqa: BLE001 - any failure means unavailable
            return False

    def _load(self) -> None:
        """The system binary is the model; confirm it runs, load nothing.

        The base loader raises ``NotImplementedError``, so without this
        override a host that has Tesseract installed still answered "not
        loaded" on every call.
        """
        executable = shutil.which("tesseract")
        if executable:
            subprocess.run(
                [executable, "--version"], check=True, capture_output=True, text=True, timeout=5
            )
            return
        import pytesseract

        pytesseract.get_tesseract_version()

    def extract(self, image, languages: str = "eng") -> dict:
        self.ensure_loaded()

        executable = shutil.which("tesseract")
        if executable:
            image_buffer = io.BytesIO()
            image.save(image_buffer, format="PNG")
            process = subprocess.run(
                [executable, "stdin", "stdout", "-l", _tesseract_languages(languages), "tsv"],
                input=image_buffer.getvalue(),
                check=True,
                capture_output=True,
                timeout=60,
            )
            rows = process.stdout.decode("utf-8", errors="replace").splitlines()
            # Reuse the pytesseract layout pass: feed the TSV columns into the
            # same word dictionaries so both routes keep the printed rows.
            data: dict = {
                "text": [],
                "conf": [],
                "left": [],
                "top": [],
                "width": [],
                "height": [],
            }
            for row in rows[1:]:
                columns = row.split("\t")
                if len(columns) < 12:
                    continue
                data["left"].append(columns[6])
                data["top"].append(columns[7])
                data["width"].append(columns[8])
                data["height"].append(columns[9])
                data["conf"].append(columns[10])
                data["text"].append(columns[11])
            lines = _lines_of(data)
            confidences = [
                word["confidence"] for line in lines for word in line["words"]
            ]
            return {
                "text": "\n".join(_line_text(line) for line in lines),
                "confidence": round(sum(confidences) / len(confidences) / 100, 3)
                if confidences
                else 0.0,
            }

        import pytesseract
        from pytesseract import Output

        data = pytesseract.image_to_data(
            image, lang=_tesseract_languages(languages), output_type=Output.DICT
        )
        lines = _lines_of(data)
        confidences = [
            word["confidence"] for line in lines for word in line["words"]
        ]
        return {
            # Keep the printed layout: the layout parser splits tables on line
            # breaks and runs of two or more spaces. Collapsing the page to one
            # space-joined string would erase every column boundary.
            "text": "\n".join(_line_text(line) for line in lines),
            "confidence": round(sum(confidences) / len(confidences) / 100, 3)
            if confidences
            else 0.0,
        }


_TESSERACT_LANGUAGES = {
    "en": "eng",
    "pt": "por",
    "pt-br": "por",
    "es": "spa",
    "fr": "fra",
    "de": "deu",
    "it": "ita",
    "ru": "rus",
    "ja": "jpn",
    "zh": "chi_sim",
    "zh-cn": "chi_sim",
    "ko": "kor",
}


def _tesseract_languages(languages: str) -> str:
    """Map ISO codes (``en``/``pt-BR``) to Tesseract's names (``eng``/``por``).

    The botvision client sends the layout document's language, which is an ISO
    639-1 code. Tesseract looks for ``en.traineddata`` when asked for ``en`` and
    raises a 500 because the installed packs are ``eng``/``por``. Normalize,
    then intersect with the packs this host actually has so an unsupported
    language degrades to English instead of failing the page.
    """
    raw = (languages or "").strip().lower()
    mapped: list[str] = []
    if raw in _TESSERACT_LANGUAGES:
        mapped.append(_TESSERACT_LANGUAGES[raw])
    else:
        for part in re.split(r"[+,;\s]+", raw):
            if not part:
                continue
            code = _TESSERACT_LANGUAGES.get(part) or _TESSERACT_LANGUAGES.get(
                part.split("-")[0], part
            )
            if code not in mapped:
                mapped.append(code)
    if not mapped:
        return "eng"
    try:
        import pytesseract

        installed = set(pytesseract.get_languages(config=""))
    except Exception:  # noqa: BLE001 - probing must never break extraction
        installed = set()
    if installed:
        mapped = [code for code in mapped if code in installed]
    return "+".join(mapped) or "eng"


def _lines_of(data: dict) -> list[dict]:
    """Groups Tesseract's words into printed rows, in page order.

    Tesseract assigns every disconnected column its own block, so grouping by
    ``(block, paragraph, line)`` would put each table column on a separate
    row. Grouping by vertical position rebuilds the printed row instead.
    """
    words: list[dict] = []
    for index, text in enumerate(data.get("text", [])):
        stripped = (text or "").strip()
        if not stripped:
            continue
        try:
            confidence = float(data["conf"][index])
        except (KeyError, TypeError, ValueError):
            continue
        if confidence < 0:
            continue
        words.append(
            {
                "text": stripped,
                "top": int(data["top"][index]),
                "left": int(data["left"][index]),
                "width": int(data["width"][index]),
                "height": int(data["height"][index]),
                "confidence": confidence,
            }
        )
    if not words:
        return []
    words.sort(key=lambda word: (word["top"], word["left"]))
    heights = sorted(word["height"] for word in words)
    tolerance = max(1, int(0.6 * heights[len(heights) // 2]))
    lines: list[dict] = []
    for word in words:
        if lines and abs(word["top"] - lines[-1]["top"]) <= tolerance:
            lines[-1]["words"].append(word)
        else:
            lines.append({"top": word["top"], "words": [word]})
    for line in lines:
        line["words"].sort(key=lambda word: word["left"])
    return lines


def _line_text(line: dict) -> str:
    """Joins one line's words, keeping a visible gap at column boundaries."""
    parts: list[str] = []
    previous: Optional[dict] = None
    for word in line["words"]:
        if previous is None:
            parts.append(word["text"])
        else:
            gap = word["left"] - (previous["left"] + previous["width"])
            # A gap wider than a printed space is a column boundary; the
            # parser reads two spaces as a cell split and one as a word.
            threshold = 1.2 * max(previous["height"], word["height"], 1)
            parts.append(("  " if gap > threshold else " ") + word["text"])
        previous = word
    return "".join(parts)


class PaddleOcrBackend(Backend):
    """PaddleOCR-VL-1.6. max tier: structured markdown tables. Apache 2.0."""

    name = "paddleocr-vl"
    capability = "ocr"
    requires_gpu = True

    def __init__(self) -> None:
        super().__init__()
        self.pipeline = None

    def is_available(self) -> bool:
        try:
            import paddleocr  # noqa: F401

            return True
        except ImportError:
            return False

    def _load(self) -> None:
        from paddleocr import PaddleOCRVL

        source = resolve_model_source(settings.ocr_model_path, PADDLE_OCR_MODEL)
        logger.info("Loading PaddleOCR-VL backend", source=source)
        self.pipeline = PaddleOCRVL(model_name=source)

    def extract(self, image, languages: str = "eng") -> dict:
        self.ensure_loaded()
        if self.pipeline is None:  # pragma: no cover
            raise BackendNotLoadedError(self.capability, self.name)

        results = self.pipeline.predict(image)
        text_parts: list[str] = []
        for result in results:
            markdown = getattr(result, "markdown", None)
            if callable(markdown):
                parsed = markdown()
                text = getattr(parsed, "text", None)
                if isinstance(text, str):
                    text_parts.append(text)
                    continue
            if isinstance(markdown, str):
                text_parts.append(markdown)

        return {
            # Markdown tables, not flattened text: this is the whole point of
            # the max-tier backend.
            "text": "\n\n".join(text_parts),
            "structured": True,
        }


class RapidOcrBackend(Backend):
    """RapidOCR (PP-OCR ONNX). Pip-installable fallback when tesseract is absent.

    Tesseract needs a system binary installed by root; constrained/dev hosts
    often lack it. RapidOCR ships ONNX models through pip and runs on the same
    onnxruntime dependency already used by the speech stack.
    """

    name = "rapidocr"
    capability = "ocr"

    def __init__(self) -> None:
        super().__init__()
        self.engine = None

    def is_available(self) -> bool:
        try:
            import rapidocr_onnxruntime  # noqa: F401

            return True
        except ImportError:
            return False

    def _load(self) -> None:
        from rapidocr_onnxruntime import RapidOCR

        logger.info("Loading RapidOCR backend")
        self.engine = RapidOCR()

    def extract(self, image, languages: str = "eng") -> dict:
        self.ensure_loaded()
        if self.engine is None:  # pragma: no cover
            raise BackendNotLoadedError(self.capability, self.name)

        import numpy as np

        result, _elapsed = self.engine(np.array(image.convert("RGB")))
        items = result or []
        texts = [str(item[1]) for item in items if len(item) > 1 and item[1]]
        scores = [
            float(item[2])
            for item in items
            if len(item) > 2 and item[2] is not None
        ]
        return {
            "text": " ".join(texts),
            "confidence": round(sum(scores) / len(scores), 3) if scores else 0.0,
        }


OCR_BACKENDS: dict[str, type[Backend]] = {
    "tesseract": TesseractBackend,
    "rapidocr": RapidOcrBackend,
    "paddleocr-vl": PaddleOcrBackend,
}
