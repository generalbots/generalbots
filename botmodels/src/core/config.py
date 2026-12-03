import sys
from ipaddress import ip_address
from pathlib import Path
from typing import Optional

from pydantic_settings import BaseSettings, SettingsConfigDict

from .mode import Mode, ModeSetting, resolve_mode, summary

# Credential policy (GHSA-vgpv-3cg8-r7jx). The key is the only thing standing
# between the network and paid GPU inference, so a missing, guessable or short
# value must stop the process instead of being accepted.
MIN_API_KEY_LENGTH = 32
PLACEHOLDER_API_KEYS = frozenset(
    {
        "change-me",
        "changeme",
        "change-me-in-production",
        "default",
        "password",
        "secret",
    }
)
# Documented local development key (restart.sh). Loopback binds only.
LOOPBACK_DEV_API_KEY = "starter"
LOOPBACK_HOSTS = frozenset({"localhost", "127.0.0.1", "::1"})
GENERATE_KEY_HINT = (
    "generate one with: python3 -c \"import secrets; print(secrets.token_hex(32))\""
)


def normalize_host(host: str) -> str:
    """Lower-case a bind host, stripping IPv6 brackets and whitespace."""
    value = (host or "").strip().lower()
    if value.startswith("[") and value.endswith("]"):
        value = value[1:-1]
    return value


def is_loopback_host(host: str) -> bool:
    """True only for a bind that cannot receive remote connections.

    ``0.0.0.0`` and ``::`` are wildcard binds, so they are *not* loopback.
    """
    value = normalize_host(host)
    if value in LOOPBACK_HOSTS:
        return True
    try:
        return ip_address(value).is_loopback
    except ValueError:
        return False


def api_key_credential_problem(api_key: str) -> Optional[str]:
    """Return why ``api_key`` is unusable as a credential, or None when usable.

    Host-independent on purpose: the HTTP/WS dependencies use this to fail
    closed, while :func:`api_key_problem` adds the bind-host rule at startup.
    ``starter`` is the exception because restart.sh sets it for local runs.
    """
    value = (api_key or "").strip()
    if not value:
        return f"API_KEY is not set ({GENERATE_KEY_HINT})"
    if value == LOOPBACK_DEV_API_KEY:
        return None
    if value.lower() in PLACEHOLDER_API_KEYS:
        return f"API_KEY is a known placeholder ({value!r}); {GENERATE_KEY_HINT}"
    if len(value) < MIN_API_KEY_LENGTH:
        return (
            f"API_KEY is shorter than the required {MIN_API_KEY_LENGTH} characters; "
            f"{GENERATE_KEY_HINT}"
        )
    return None


def api_key_problem(api_key: str, host: str) -> Optional[str]:
    """Full startup policy: credential rules plus the remote-bind rule."""
    problem = api_key_credential_problem(api_key)
    if problem is not None:
        return problem
    value = (api_key or "").strip()
    if value == LOOPBACK_DEV_API_KEY and not is_loopback_host(host):
        return (
            f"the development API key {LOOPBACK_DEV_API_KEY!r} is allowed only on a "
            f"loopback bind, not on HOST={host!r}; {GENERATE_KEY_HINT}"
        )
    return None


class Settings(BaseSettings):
    model_config = SettingsConfigDict(
        env_file=".env",
        env_file_encoding="utf-8",
        case_sensitive=False,
        extra="ignore",
    )

    env: str = "development"
    # Loopback by default: exposing the inference API must be an explicit choice.
    host: str = "127.0.0.1"
    port: int = 8085
    log_level: str = "INFO"
    api_v1_prefix: str = "/api"
    project_name: str = "BotModels API"
    version: str = "2.1.0"
    # No usable default: startup refuses an empty/placeholder key instead of
    # shipping a well-known credential.
    api_key: str = ""
    commit: str = "unknown"

    # Model tier: "auto" detects hardware, "min"/"max" force a tier.
    mode: ModeSetting = "auto"

    # Resolved at startup by finalize_mode(); read-only afterwards.
    resolved_mode: Optional[Mode] = None
    mode_source: str = "unresolved"

    # Comma-separated browser origins. Empty means same-origin only.
    allowed_origins: str = ""

    # Remote providers for speech. Opt-in only: min mode never calls these.
    allow_remote_speech: bool = False
    groq_api_key: Optional[str] = None
    openai_api_key: Optional[str] = None

    # Image generation
    image_model_path: str = "./models/stable-diffusion-v1-5"
    image_steps: int = 4
    image_width: int = 512
    image_height: int = 512

    # Video generation
    video_model_path: str = "./models/zeroscope-v2"
    video_frames: int = 24
    video_fps: int = 8
    video_steps: int = 50
    video_width: int = 320
    video_height: int = 576

    # Vision / captioning (BLIP2 in min mode)
    vision_model_path: str = "./models/blip2"

    # Real-time audio model for speech-to-speech
    realtime_audio_model_path: str = "./models/realtime_audio"

    # Speech models (min tier defaults)
    stt_model_path: str = "./models/stt"
    tts_model_path: str = "./models/tts"

    # ACE-Step 1.5 music generation API
    acestep_api_url: str = "http://127.0.0.1:8001"
    acestep_api_key: Optional[str] = None
    acestep_request_timeout: float = 30.0
    acestep_audio_timeout: float = 300.0

    # OCR model (max tier: PaddleOCR-VL)
    ocr_model_path: str = "./models/paddleocr-vl"

    # Device override; empty means "use whatever the tier resolved to".
    device: str = ""

    output_dir: Path = Path("./outputs")

    @property
    def is_production(self) -> bool:
        return self.env == "production"

    @property
    def gpu_available(self) -> bool:
        """Whether the resolved device is an accelerator.

        The max-tier backends set ``requires_gpu``; the base load path refuses
        them on CPU with a clear 503 instead of attempting a multi-gigabyte
        load that cannot fit. ``mps`` is an Apple GPU and counts as available.
        """
        device = (self.device or "").strip().lower()
        return device.startswith("cuda") or device == "mps"


settings = Settings()
settings.output_dir.mkdir(parents=True, exist_ok=True)


def resolve_bind_host() -> str:
    """The host uvicorn will actually bind.

    ``uvicorn src.main:app --host ...`` overrides ``settings.host`` on the
    command line, so startup validation has to read the CLI flag too before it
    can tell a loopback bind from a remote one.
    """
    argv = sys.argv[1:]
    for index, arg in enumerate(argv):
        if arg == "--host" and index + 1 < len(argv):
            return argv[index + 1]
        if arg.startswith("--host="):
            return arg.split("=", 1)[1]
    return settings.host


(settings.output_dir / "images").mkdir(exist_ok=True)
(settings.output_dir / "videos").mkdir(exist_ok=True)
(settings.output_dir / "audio").mkdir(exist_ok=True)