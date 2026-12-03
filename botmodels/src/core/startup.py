"""Startup finalization for BotModels.

Resolves the model tier from BOTMODELS_MODE (or hardware detection) exactly
once, records it on the settings object, and exposes the payload for
/api/health. The resolved tier is immutable for the process lifetime: switching
tiers mid-run would unload models from under in-flight requests.
"""

from typing import Optional

from .config import api_key_problem, is_loopback_host, resolve_bind_host, settings
from .hardware import HardwareProfile
from .logging import get_logger
from .mode import InvalidModeError, backends_for, resolve_mode, summary

logger = get_logger("startup")

_finalized = False
_cached_hw: Optional[HardwareProfile] = None


def validate_security() -> None:
    """Refuse to start with a missing, placeholder or weak API key.

    Runs before any model is loaded so a misconfiguration fails immediately and
    visibly instead of serving paid inference to the network. Raises a plain
    ``RuntimeError`` with the remediation in the message; there is no fallback
    key. ``make dev``/restart.sh export ``starter`` for loopback runs only.
    """
    host = resolve_bind_host()
    problem = api_key_problem(settings.api_key, host)
    if problem is not None:
        raise RuntimeError(f"BotModels refuses to start: {problem}")
    logger.info(
        "API key policy satisfied",
        bind_host=host,
        loopback=is_loopback_host(host),
    )


def finalize_mode() -> None:
    """Resolve and freeze the model tier. Idempotent.

    Raises InvalidModeError if BOTMODELS_MODE is not auto/min/max, so a typo
    fails at startup instead of silently degrading.
    """
    global _finalized
    if _finalized:
        return

    global _cached_hw

    mode, source, hw = resolve_mode(settings.mode)

    settings.resolved_mode = mode
    settings.mode_source = source
    _cached_hw = hw
    _finalized = True

    if not settings.device:
        settings.device = hw.device

    logger.info(
        "Model tier resolved",
        mode=mode,
        source=source,
        device=settings.device,
        backends=backends_for(mode),
    )


def is_finalized() -> bool:
    return _finalized


def health_summary() -> dict:
    """Mode payload for /api/health. Safe to call before finalization."""
    if not _finalized or settings.resolved_mode is None:
        return {
            "mode": None,
            "mode_source": settings.mode_source,
            "detail": "mode not resolved yet",
        }

    if _cached_hw is None:
        return {
            "mode": settings.resolved_mode,
            "mode_source": settings.mode_source,
            "detail": "hardware profile unavailable",
        }
    payload = summary(settings.resolved_mode, settings.mode_source, _cached_hw)
    payload["gpu_available"] = settings.gpu_available
    payload["duplex"] = {
        "endpoint": "/v1/audio/duplex",
        "barge_in": True,
    }
    return payload


__all__ = [
    "InvalidModeError",
    "finalize_mode",
    "health_summary",
    "is_finalized",
    "validate_security",
]