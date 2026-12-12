"""Canonical XRM category taxonomy and legacy ``kind``/``contact_type`` mapping.

The legacy XRM stores unrelated relationship types in a single table.  This
module is the single place that turns those legacy labels into the shared GB
taxonomy.  It is pure Python (no I/O) so it can be reused by importers and
tests without touching a database.
"""

from __future__ import annotations

import re
import unicodedata

# Order is the public taxonomy order used by reports and the UI.
CANONICAL_CATEGORIES = (
    "investor_fund",
    "investor_angel",
    "accelerator",
    "partner",
    "customer",
    "media",
    "program",
    "platform",
    "lead",
    "vendor",
    "other",
)

# Everything that can produce an account (leads are a separate entity).
ORG_CATEGORIES = tuple(c for c in CANONICAL_CATEGORIES if c != "lead")

# Legacy labels, already slugged by :func:`slug`.  Values are canonical names.
_ALIASES = {
    # Fund / venture capital
    "fund": "investor_fund",
    "funds": "investor_fund",
    "fundo": "investor_fund",
    "fundos": "investor_fund",
    "vc": "investor_fund",
    "vcs": "investor_fund",
    "venture": "investor_fund",
    "ventures": "investor_fund",
    "venture_capital": "investor_fund",
    "venturecapital": "investor_fund",
    "private_equity": "investor_fund",
    "privateequity": "investor_fund",
    "investor_fund": "investor_fund",
    # Angel
    "angel": "investor_angel",
    "angels": "investor_angel",
    "angel_investor": "investor_angel",
    "angelinvestor": "investor_angel",
    "business_angel": "investor_angel",
    "investor_angel": "investor_angel",
    "anjo": "investor_angel",
    "anjos": "investor_angel",
    # Accelerator / incubator
    "accelerator": "accelerator",
    "accelerators": "accelerator",
    "acceleration": "accelerator",
    "incubator": "accelerator",
    "incubation": "accelerator",
    # Partner / reseller
    "partner": "partner",
    "partners": "partner",
    "partnership": "partner",
    "channel_partner": "partner",
    "reseller": "partner",
    "alliance": "partner",
    # Customer / client
    "customer": "customer",
    "customers": "customer",
    "client": "customer",
    "clients": "customer",
    "cliente": "customer",
    "clientes": "customer",
    "buyer": "customer",
    # Media / press
    "media": "media",
    "press": "media",
    "journalist": "media",
    "journalism": "media",
    "news": "media",
    "imprensa": "media",
    # Program / cohort
    "program": "program",
    "programme": "program",
    "programs": "program",
    "programmes": "program",
    "cohort": "program",
    "programa": "program",
    # Platform / marketplace
    "platform": "platform",
    "platforms": "platform",
    "marketplace": "platform",
    "plataforma": "platform",
    # Lead / prospect
    "lead": "lead",
    "leads": "lead",
    "prospect": "lead",
    "prospects": "lead",
    "opportunity": "lead",
    "oportunidade": "lead",
    # Vendor / supplier
    "vendor": "vendor",
    "vendors": "vendor",
    "supplier": "vendor",
    "suppliers": "vendor",
    "provider": "vendor",
    "fornecedor": "vendor",
    # Explicit other
    "other": "other",
    "others": "other",
    "misc": "other",
    "miscellaneous": "other",
    "unknown": "other",
    "outro": "other",
}

_INVESTOR_KINDS = {"investor", "investors", "investment", "investimento", "investimentos"}
_FUND_TYPES = {"fund", "funds", "fundo", "fundos", "vc", "vcs", "venture", "venture_capital", "private_equity"}
_ANGEL_TYPES = {"angel", "angels", "anjo", "anjos", "business_angel", "angel_investor"}


def slug(value: object) -> str:
    """Lowercase and collapse any label into ``[a-z0-9_]`` form."""
    text = unicodedata.normalize("NFKD", str(value or ""))
    text = "".join(ch for ch in text if not unicodedata.combining(ch))
    text = text.casefold().replace("&", " and ")
    return re.sub(r"_+", "_", re.sub(r"[^a-z0-9]+", "_", text)).strip("_")


def normalize_name(name: object) -> str:
    """Normalise a display name for the fallback name+category identity.

    Case, accents, punctuation and repeated whitespace are removed.  The
    result is deliberately lossy: it is only an identity hint, never a
    replacement for ``legacy_id`` and never derived from e-mail.
    """
    text = unicodedata.normalize("NFKD", str(name or ""))
    text = "".join(ch for ch in text if not unicodedata.combining(ch))
    text = text.casefold().replace("&", " and ")
    text = re.sub(r"[^a-z0-9]+", " ", text)
    return re.sub(r"\s+", " ", text).strip()


def identity_key(name: object, category: str) -> str:
    """Return the normalised name+category fallback key."""
    return f"{normalize_name(name)}|{slug(category)}"


def is_canonical(category: object) -> bool:
    """True when ``category`` is one of :data:`CANONICAL_CATEGORIES`."""
    return category in CANONICAL_CATEGORIES


def map_category(kind: object = "", contact_type: object = "") -> str:
    """Map legacy ``kind`` and ``contact_type`` to a canonical category.

    Precedence, in order:

    1. An explicit ``kind == lead`` wins: leads are their own entity.
    2. A specific ``contact_type`` (``fund``/``angel``/...) wins.
    3. A specific ``kind`` (``vendor``/``media``/...) wins.
    4. ``investor`` combined with a fund/angel contact type is refined.
    5. Anything unrecognised becomes ``other``.
    """
    kind_slug = slug(kind)
    type_slug = slug(contact_type)

    if kind_slug == "lead":
        return "lead"

    type_category = _ALIASES.get(type_slug)
    kind_category = _ALIASES.get(kind_slug)

    # A generic investor row is refined by its contact type.
    if kind_slug in _INVESTOR_KINDS:
        if type_slug in _ANGEL_TYPES:
            return "investor_angel"
        if type_slug in _FUND_TYPES:
            return "investor_fund"

    if type_category:
        return type_category
    if kind_category:
        return kind_category
    return "other"
