import io
import sys
from types import SimpleNamespace
from unittest.mock import Mock

from PIL import Image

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
        "language": "eng",
        "word_count": 2,
        "backend": "tesseract",
        "error": None,
    }
