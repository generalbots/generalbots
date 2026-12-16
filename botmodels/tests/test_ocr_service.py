import io
import shutil
import sys
from types import SimpleNamespace
from unittest.mock import Mock

import pytest
from PIL import Image, ImageDraw, ImageFont

from src.services import ocr_service
from src.services.backends.ocr import TesseractBackend


def test_run_ocr_initializes_tesseract_before_extracting(monkeypatch):
    tesseract = SimpleNamespace(
        get_tesseract_version=Mock(),
        image_to_data=Mock(return_value={"text": ["Test", "OCR"], "conf": [90, 80]}),
        Output=SimpleNamespace(DICT="dict"),
    )
    monkeypatch.setitem(sys.modules, "pytesseract", tesseract)
    backend = TesseractBackend()
    monkeypatch.setattr(ocr_service.registry, "get", lambda capability: backend)
    with io.BytesIO() as png:
        Image.new("RGB", (10, 10), "white").save(png, format="PNG")
        result = ocr_service.run_ocr(png.getvalue(), language="eng")

    assert backend.loaded
    tesseract.get_tesseract_version.assert_called_once_with()
    assert tesseract.image_to_data.call_args.kwargs == {"lang": "eng", "output_type": "dict"}
    assert result == {
        "success": True,
        "text": "Test OCR",
        "confidence": 0.85,
        "words": [
            {"id": "w0", "text": "Test", "confidence": 0.9, "box": None},
            {"id": "w1", "text": "OCR", "confidence": 0.8, "box": None},
        ],
        "image": {"width": 10, "height": 10},
        "language": "eng",
        "word_count": 2,
        "backend": "tesseract",
        "error": None,
    }


@pytest.mark.skipif(shutil.which("tesseract") is None, reason="local Tesseract is absent")
def test_tesseract_cli_reads_local_ocr_fixture():
    image = Image.new("RGB", (520, 100), "white")
    ImageDraw.Draw(image).text((12, 24), "OCR FIXTURE 3091", fill="black", font=ImageFont.load_default(size=38))
    encoded = io.BytesIO()
    image.save(encoded, format="PNG")

    result = ocr_service.run_ocr(encoded.getvalue(), language="eng")

    assert result["success"] is True
    assert "OCR" in result["text"].upper()
    assert "3091" in result["text"]
    assert result["backend"] == "tesseract"
