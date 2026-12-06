#!/usr/bin/env python3
"""Regenerate BotBook's suite artwork from the product itself (#3276).

The book embeds 96 SVGs under ``botbook/src/assets/suite``: one launcher grid,
13 code-path flows, a desktop layout and system diagram, and 80 app screens.
Each one is derived here — registry metadata, the app's own markup, the English
locale catalogs and ``DESIGN-SYSTEM.md`` tokens. Nothing is drawn by hand.

    python3 scripts/gen_botbook_svgs.py --write    # regenerate the assets
    python3 scripts/gen_botbook_svgs.py --check    # fail on stale/orphaned/invented art
    python3 scripts/gen_botbook_svgs.py --list     # provenance table
"""

from __future__ import annotations

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from botbook_svgs.cli import main  # noqa: E402

if __name__ == "__main__":
    sys.exit(main())
