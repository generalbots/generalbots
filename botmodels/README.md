# BotModels - AI Inference Service

<p align="center"><img src="../logo.svg" alt="General Bots" width="200"></p>

**Version:** 1.0.0  
**Purpose:** Multimodal AI inference service for General Bots

---

## Overview

BotModels is a Python-based AI inference service that provides multimodal capabilities to the General Bots platform. It serves as a companion to botserver (Rust), specializing in cutting-edge AI/ML models from the Python ecosystem including image generation, video creation, speech synthesis, and vision/captioning.

While botserver handles business logic, networking, and systems-level operations, BotModels exists solely to leverage the extensive Python AI/ML ecosystem for inference tasks that are impractical to implement in Rust.

For comprehensive documentation, see **[docs.generalbots.org](https://docs.generalbots.org)** or the **[BotBook](../botbook)** for detailed guides, API references, and tutorials.

---

## Features

- **Image Generation**: Generate images from text prompts using Stable Diffusion
- **Video Generation**: Create short videos from text descriptions using Zeroscope
- **Speech Synthesis**: Text-to-speech using Coqui TTS
- **Speech Recognition**: Audio transcription using OpenAI Whisper
- **Vision/Captioning**: Image and video description using BLIP2
- **Music Generation**: Full songs, vocals, lyrics and variations using ACE-Step 1.5

---

## Quick Start

### Installation

```bash
# Clone the repository
cd botmodels

# Create virtual environment
python -m venv venv
source venv/bin/activate  # Linux/Mac
# or
.\venv\Scripts\activate  # Windows

# Install dependencies
pip install -r requirements.txt
```

Optional extras:

```bash
pip install -r requirements-barcode.txt   # pyzbar, needs the libzbar system library
```

### Offline pythonbox (desktop bundle)

The desktop bundle ships a CPU-tier wheelhouse and installs without network
access:

```bash
./install.sh            # Linux bundle, --no-index --find-links ./wheelhouse
./install.sh --online --yes   # explicit PyPI fallback (~4 GiB download)
```

On Windows use the PowerShell entry points:

```powershell
.\install.ps1           # offline: install from .\wheelhouse
.\install.ps1 -Online -Yes     # explicit PyPI fallback (~4 GiB download)
.\run.ps1               # BotModels on 127.0.0.1:8085
```

New Linux and Windows pythonbox environments use their own site-packages by
default. To include the base interpreter's site-packages at creation, use
`--system-site-packages` on Linux or `-SystemSitePackages` on Windows. To add a
specific package directory, use `--site DIR` on Linux or `-Site DIR` on Windows.
The interpreter still honors inherited `PYTHONHOME` and `PYTHONPATH` settings.

`run.ps1` binds loopback, reuses `$env:API_KEY` when set (or
`$env:BOTMODELS_API_KEY`), and otherwise generates a key once and stores it in
`%LOCALAPPDATA%\GeneralBots\botmodels-api-key`. Pass the same value to
botserver as `botmodels-api-key`.

The wheelhouse is built by `botmodels/scripts/wheelhouse.py` (see `plan`, `build`,
`inspect` and `estimate`). It downloads torch/torchaudio/torchvision from
PyTorch's CPU index so no `nvidia-*` CUDA wheels enter the archive, then the
rest of the requirements from PyPI. The first run requires at least **6 GiB**
free (`BOTMODELS_MIN_FREE_GIB` changes the floor; an online install requires
**12 GiB**). The estimate is wheelhouse size ×3 + 1 GiB, so a larger
wheelhouse raises the requirement.

System libraries are not installable with pip:

- `libzbar0` — **optional** barcode/QR decoding (`apt-get install -y libzbar0`).
  `install.sh` adds `requirements-barcode.txt` only when libzbar is present;
  without it BotModels still starts and `/api/health` reports
  `media_capabilities.barcode.available: false` with the remediation. The
  barcode endpoints return 503 instead of an import traceback.
- `tesseract-ocr` — optional OCR backend; RapidOCR is the pip-only fallback.

### Configuration

BotModels refuses to start without a usable API key. There is no default
credential. Generate one and export it (never commit a real key):

```bash
export API_KEY="$(python3 -c 'import secrets; print(secrets.token_hex(32))')"
```

Copy the example environment file and configure:

```bash
cp .env.example .env
```

The example file contains placeholders only; startup refuses to bind until
`API_KEY` is replaced with a generated value (and `HOST` is left at — or set
to — a loopback address unless you are exposing the service on purpose).

Edit `.env` with your settings:

```env
# Loopback by default. Binding 0.0.0.0 (or ::) is an explicit opt-in and
# requires a generated key: see "API keys and bind addresses" below.
HOST=127.0.0.1
PORT=8085
# Paste the generated key here; empty, placeholder or short keys stop startup.
API_KEY=
DEVICE=cuda
IMAGE_MODEL_PATH=./models/stable-diffusion-v1-5
VIDEO_MODEL_PATH=./models/zeroscope-v2
VISION_MODEL_PATH=./models/blip2
ACESTEP_API_URL=http://127.0.0.1:8001
# Set when ACE-Step is started with ACESTEP_API_KEY
ACESTEP_API_KEY=
```

### API keys and bind addresses

| Rule | Behaviour |
|------|-----------|
| Missing/empty `API_KEY` | Startup fails with `RuntimeError`; every request is rejected |
| Known placeholder (`change-me`, `changeme`, `change-me-in-production`, `default`, `password`, `secret`) | Startup fails |
| Shorter than 32 characters | Startup fails |
| `HOST` = `127.0.0.1`, `localhost` or `::1` | Allowed; the only bind that can use the local dev key |
| `HOST` = `0.0.0.0` or `::` | Explicit opt-in; requires a generated key |
| `API_KEY=starter` | Local development only (set by `restart.sh`); refused on a non-loopback bind |

The check runs at startup (also for `--host` passed to uvicorn) and the auth
dependencies fail closed at request time: if the configured key is empty or a
placeholder, no request is authenticated, including one sending an empty header.

### Running the Server

```bash
# Development mode (loopback only; API_KEY exported above)
python -m uvicorn src.main:app --host 127.0.0.1 --port 8085 --reload

# Expose remotely on purpose: loopback is the default, so name the bind
# explicitly and keep the generated key.
python -m uvicorn src.main:app --host 0.0.0.0 --port 8085 --workers 4

# With HTTPS (production)
python -m uvicorn src.main:app --host 0.0.0.0 --port 8085 \
  --ssl-keyfile key.pem --ssl-certfile cert.pem
```

---

## Philosophy & Scope

### Why Python?

- **Rust vs. Python Rule**:
  - If logic is deterministic, systems-level, or performance-critical: **Do it in Rust (botserver)**
  - If logic requires cutting-edge ML models, rapid experimentation with HuggingFace, or specific Python-only libraries: **Do it here**

### Architecture Principles

- **Inference Only**: This service should NOT hold business state. It accepts inputs, runs inference, and returns predictions.
- **Stateless**: Treated as a sidecar to `botserver`.
- **API First**: Exposes strict HTTP/REST endpoints consumed by `botserver`.

---

## Technology Stack

- **Runtime**: Python 3.10+
- **Web Framework**: FastAPI (preferred over Flask for async/performance)
- **ML Frameworks**: PyTorch, HuggingFace Transformers, Diffusers
- **Quality**: `ruff` (linting), `black` (formatting), `mypy` (typing)

---

## API Endpoints

All endpoints require the `X-API-Key` header for authentication.

### Image Generation

```http
POST /api/image/generate
Content-Type: application/json
X-API-Key: your-api-key

{
  "prompt": "a cute cat playing with yarn",
  "steps": 30,
  "width": 512,
  "height": 512,
  "guidance_scale": 7.5,
  "seed": 42
}
```

### Video Generation

```http
POST /api/video/generate
Content-Type: application/json
X-API-Key: your-api-key

{
  "prompt": "a rocket launching into space",
  "num_frames": 24,
  "fps": 8,
  "steps": 50
}
```

### Music Generation (ACE-Step 1.5)

Start the official ACE-Step API on port 8001, then submit and poll through
BotModels. BotModels keeps the ACE-Step service and its optional key private.

```http
POST /api/music/generate
Content-Type: application/json
X-API-Key: your-api-key

{
  "title": "City After Rain",
  "simple_mode": true,
  "description": "late-night Brazilian soul with warm Rhodes and intimate vocals",
  "duration": 90,
  "batch_size": 2,
  "thinking": true
}
```

The response contains `job_id`. Poll `GET /api/music/jobs/{job_id}` until the
status is `succeeded`, then stream each returned `audio_path` through
`GET /api/music/audio?path=...`.

### Speech Generation (TTS)

```http
POST /api/speech/generate
Content-Type: application/json
X-API-Key: your-api-key

{
  "prompt": "Hello, welcome to our service!",
  "voice": "default",
  "language": "en"
}
```

### Speech to Text

```http
POST /api/speech/totext
Content-Type: multipart/form-data
X-API-Key: your-api-key

file: <audio_file>
```

### Image Description

```http
POST /api/vision/describe
Content-Type: multipart/form-data
X-API-Key: your-api-key

file: <image_file>
prompt: "What is in this image?" (optional)
```

### Video Description

```http
POST /api/vision/describe_video
Content-Type: multipart/form-data
X-API-Key: your-api-key

file: <video_file>
num_frames: 8 (optional)
```

### Visual Question Answering

```http
POST /api/vision/vqa
Content-Type: multipart/form-data
X-API-Key: your-api-key

file: <image_file>
question: "How many people are in this image?"
```

### Health Check

```http
GET /api/health
```

The payload includes `media_capabilities` so callers can tell which optional
system libraries are present, for example:

```json
"media_capabilities": {
  "barcode": {
    "available": false,
    "library": "libzbar0",
    "detail": "Unable to find zbar shared library",
    "remediation": "apt-get install -y libzbar0"
  },
  "ocr": {
    "available": true,
    "detail": null,
    "remediation": null
  }
}
```

Interactive API documentation:
- Swagger UI: `http://localhost:8085/api/docs`
- ReDoc: `http://localhost:8085/api/redoc`

---

## Integration with BotServer

### Configuration (config.csv)

```csv
key,value
botmodels-enabled,true
botmodels-host,127.0.0.1
botmodels-port,8085
botmodels-api-key,<same key as API_KEY>
botmodels-https,false
image-generator-model,../../../../data/diffusion/sd_turbo_f16.gguf
image-generator-steps,4
image-generator-width,512
image-generator-height,512
video-generator-model,../../../../data/diffusion/zeroscope_v2_576w
video-generator-frames,24
video-generator-fps,8
```

### BASIC Script Keywords

```basic
// Generate an image
file = IMAGE "a beautiful sunset over mountains"
SEND FILE TO user, file

// Generate a video
video = VIDEO "waves crashing on a beach"
SEND FILE TO user, video

// Generate speech
audio = AUDIO "Welcome to General Bots!"
SEND FILE TO user, audio

// Get image/video description
caption = SEE "/path/to/image.jpg"
TALK caption
```

---

## Error messages and localization (#2095)

Every message this service authors for a person is defined once, under a stable
kebab-case key, in `src/utils/error_codes.py`:

```python
from src.utils.error_codes import text, detail

text("botmodels-speech-empty-upload")                    # "Empty audio upload"
text("botmodels-scoring-failed", error=str(exc))         # "Scoring failed: ..."
detail("botmodels-auth-invalid-key")                     # {"code": ..., "message": ...}
```

`text()` returns the English message and the routes keep putting it in the
FastAPI `detail` field, so the wire format is unchanged
(`{"detail": "Empty audio upload"}`). `detail()` is the structured form
(`{"code": "botmodels-...", "message": "..."}`) for routes that want clients to
translate by key instead of by sentence.

**Where the strings are rendered:** `botserver`'s BotModels client reads
`detail` and surfaces it as the `error` field of its own JSON response (or as
chat tool output), which the web suite shows through `window.gbT` when a
translated string exists — otherwise the English text is displayed as-is. The
matching Fluent namespace, when a locale file lands, is
`botlib/locales/<locale>/errors.ftl`.

**Keys today:** `botmodels-auth-{missing,invalid}-key`,
`botmodels-speech-{empty-upload,audio-too-large,no-audio,realtime-unavailable,backend-failed}`,
`botmodels-scoring-{failed,batch-failed}`,
`botmodels-music-{invalid-job,backend-failed}`. Pass-through messages that come
from a model backend or an exception (`str(exc)`) are wrapped in the matching
`*-backend-failed` key so the user always sees a labelled sentence.

---

## Architecture

<a href="../.github/svg/diagram-botmodels.svg"><img src="../.github/svg/diagram-botmodels.svg" alt="botserver in Rust calls botmodels in Python over HTTPS: BASIC keywords IMAGE, VIDEO, AUDIO and SEE map to AI models such as Stable Diffusion, Zeroscope, TTS and BLIP2, with config read from CSV and results written as files" width="900"></a>

---

## Development Guidelines

### Modern Model Usage

- **Deprecate Legacy**: Move away from outdated libs (e.g., old `allennlp`) in favor of **HuggingFace Transformers** and **Diffusers**
- **Quantization**: Always consider quantized models (bitsandbytes, GGUF) to reduce VRAM usage

### Performance & Loading

- **Lazy Loading**: Do NOT load 10GB models at module import time. Load on startup lifecycle or first request with locking
- **GPU Handling**: Robustly detect CUDA/MPS (Mac) and fallback to CPU gracefully

### Code Quality

- **Type Hints**: All functions MUST have type hints
- **Error Handling**: No bare `except:`. Catch precise exceptions and return structured JSON errors to `botserver`

### Project Structure

```
botmodels/
├── src/
│   ├── api/
│   │   ├── v1/
│   │   │   └── endpoints/
│   │   │       ├── image.py
│   │   │       ├── video.py
│   │   │       ├── speech.py
│   │   │       └── vision.py
│   │   └── dependencies.py
│   ├── core/
│   │   ├── config.py
│   │   └── logging.py
│   ├── schemas/
│   │   └── generation.py
│   ├── services/
│   │   ├── image_service.py
│   │   ├── video_service.py
│   │   ├── speech_service.py
│   │   └── vision_service.py
│   └── main.py
├── outputs/
├── models/
├── scripts/
│   ├── check_imports.py
│   └── wheelhouse.py
├── tests/
├── requirements.txt
├── requirements-barcode.txt
└── README.md
```

---

## Testing

BotModels owns the only Python test environment. The reviewed offline CPU
selection (#4168) covers all 13 tracked `tests/test_*.py` files (103 test
definitions: 11 unittest modules and 2 pytest modules) from the repository
root with pytest's combined unittest+pytest collection.

```bash
bash botmodels/scripts/prepare_test_env.sh /tmp/botmodels-test-venv
cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml \
  --no-default-features --features tools --bin check-botmodels-tests -- \
  --python /tmp/botmodels-test-venv/bin/python --profile cpu --group all
```

The runner is also available as `--list`, `--self-test` (planted failure and
unavailable optional dependency reporting) and `--verify-ci`. It never loads a
model checkpoint: it forces `CUDA_VISIBLE_DEVICES=""`, `DEVICE=cpu`, `MODE=min`,
Hugging Face/Transformers offline flags, `PIP_NO_INDEX=1`, temporary output/cache
directories, and a per-file 45 s / 2048 MiB budget. Results publish only
sanitized per-file `selected`, `collected`, `passed`, `failed`, `errored`,
`skipped` and `deselected` counts plus reasons. A new test file, a missing
mandatory case, a collection error, zero selected tests or an entirely skipped
required group fails the check. Only the optional Tesseract CLI case may skip,
with the reason `local Tesseract is absent`; it does not hide the mocked OCR
unit case.

The reviewed manifest is `tests/offline-profile.json` and the test-only
dependencies are in `requirements-test.txt` (pinned CPython 3.12 CPU profile,
including `torch==2.16.0+cpu` from the same CPU index used by
`botmodels/scripts/wheelhouse.py`). Shipped `requirements.txt` stays free of pytest and
model test dependencies. Inventory of the 13 files:

| File | Style | Definitions | Offline profile | Imports/fixtures |
| --- | --- | ---: | --- | --- |
| `tests/test_backends.py` | unittest | 8 | pure-offline | backend base/errors, dummy backends |
| `tests/test_gpu_gate.py` | unittest | 5 | pure-offline | patched CPU/CUDA gate, backend registry |
| `tests/test_max_body_size.py` | unittest | 7 | pure-offline | ASGI fakes, no network |
| `tests/test_media_capabilities.py` | unittest | 5 | pure-offline | patched pyzbar/libzbar probes |
| `tests/test_model_sources.py` | unittest | 6 | pure-offline | temp dirs, model source resolution |
| `tests/test_mode.py` | unittest | 19 | pure-offline | patched hardware profile |
| `tests/test_music_service.py` | unittest | 4 | pure-offline | pydantic request/result parsing |
| `tests/test_ocr_service.py` | pytest | 2 | optional-native | mocked OCR + optional Tesseract CLI skip |
| `tests/test_outputs_auth.py` | unittest | 8 | in-process-fixture | FastAPI `TestClient`, temp outputs |
| `tests/test_resource_limits.py` | pytest | 6 | pure-offline | ASGI `UploadFile`, bounded endpoint helpers |
| `tests/test_security_defaults.py` | unittest | 21 | pure-offline | settings/startup policy patches |
| `tests/test_speech_routes.py` | unittest | 5 | in-process-fixture | FastAPI `TestClient`, fake speech service |
| `tests/test_wheelhouse.py` | unittest | 7 | pure-offline | dry-run planner, temp wheel names |

The existing synthetic cases already cover ordinary accepted work and small
test-configured limits (`test_read_upload_accepts_small_body`,
`test_declared_body_within_cap_passes`), controlled refusal
(`test_read_upload_rejects_oversized_body`,
`test_chunked_body_over_cap_is_rejected_without_reaching_handler`,
`test_cpu_refuses_gpu_backend_before_loading`), cleanup followed by a small
successful operation (`test_error_recorded_and_cleared_by_reset`,
temporary-upload cleanup in `test_totext_passes_a_real_file_to_the_service`)
and truthful unavailable-capability state (`test_media_capabilities.py`).

CI runs this selection as the independent check `BotModels offline CPU tests
(#4168)` on GitHub (`.github/workflows/ci.yml`) and Forgejo/ALM
(`.forgejo/workflows/botmodels.yml`); dependency auditing and platform
packaging checks remain separate.

`pytest tests/` remains the direct developer invocation inside an already
prepared test environment.

---

## Security

1. **Always use HTTPS in production**
2. Use strong, unique API keys (at least 32 characters; startup rejects weak,
   empty or placeholder values)
3. Keep the default loopback bind and restrict network access to the service;
   `0.0.0.0`/`::` is an explicit opt-in that requires a generated key
4. Consider running on a separate GPU server
5. Monitor resource usage and set appropriate limits
6. Request bodies are capped at 58 MiB at the ASGI layer for both declared and
   chunked (`Transfer-Encoding: chunked`) uploads, so an unbounded body is
   refused before Starlette spools it to disk

---

## Documentation

For complete documentation, guides, and API references:

- **[docs.generalbots.org](https://docs.generalbots.org)** - Full online documentation
- **[BotBook](../botbook)** - Local comprehensive guide with tutorials and examples
- **[General Bots Repository](https://github.com/generalbots/generalbots)** - Main project repository

---

## Requirements

- Python 3.10+
- CUDA-capable GPU (recommended, 8GB+ VRAM)
- 16GB+ RAM

---

## Resources

### Education

- [Computer Vision Course](https://pjreddie.com/courses/computer-vision/)
- [Adversarial VQA Paper](https://arxiv.org/abs/2106.00245)
- [LLM Visualization](https://bbycroft.net/llm)

### References

- [VizWiz VQA PyTorch](https://github.com/DenisDsh/VizWiz-VQA-PyTorch)
- [Diffusers Library](https://github.com/huggingface/diffusers)
- [OpenAI Whisper](https://github.com/openai/whisper)
- [BLIP2](https://huggingface.co/Salesforce/blip2-opt-2.7b)

### Community

- [AI for Mankind](https://github.com/aiformankind)
- [ManaAI](https://manaai.cn/)

---

## Remember

- **Inference Only**: No business state, just predictions
- **Modern Models**: Use HuggingFace Transformers, Diffusers
- **Type Safety**: All functions must have type hints
- **Lazy Loading**: Don't load models at import time
- **GPU Detection**: Graceful fallback to CPU
- **Version 1.0.0** - Do not change without approval
- **GIT WORKFLOW** - ALWAYS push to ALL repositories (github, pragmatismo)

---

## License

See LICENSE file for details.# trigger
