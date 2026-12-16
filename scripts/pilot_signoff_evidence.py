#!/usr/bin/env python3
"""Private, build-pinned pilot security sign-off evidence (#3773).

The January 2027 pilot may only admit users after every required lane has
measured evidence for the **exact** launch build. This script does three
things, all offline and standard-library only:

1. ``--collect`` pins raw lane records to one candidate artifact digest and
   config revision, hashes each private artifact and writes a restricted
   evidence bundle. Evidence from another build is rejected instead of being
   silently mixed in.
2. verification records PASS, FAIL or MISSING for all five lanes owned by
   #3773. A pass is only eligible when its digest/config match the candidate,
   the private evidence reference and approver are present, and the lane
   review has not expired. Missing, failed, mismatched or expired proof blocks
   the lane.
3. ``--public-out`` emits the sanitized release record: build identifier,
   lane statuses, decision, owner and opaque ``restricted://pilot/...``
   references only. Raw findings, organization names, documents, traces and
   private references never leave the restricted bundle.

The decision is a conjunction, not a vote: ``go`` requires every lane to pass
on the candidate build and a current review decision. ``expired`` means the
candidate review lapsed; ``no_go`` covers every other blocked lane.

Usage
-----
    python3 scripts/pilot_signoff_evidence.py --collect \
        --candidate candidate.json --evidence evidence/*.json \
        --private-out /restricted/pilot/bundle.json
    python3 scripts/pilot_signoff_evidence.py \
        --private /restricted/pilot/bundle.json \
        --public-out /restricted/pilot/public.json --today 2026-12-14
    python3 scripts/pilot_signoff_evidence.py \
        --private security/assurance/pilot-signoff.example.json \
        --today 2026-12-14 --json
    python3 scripts/pilot_signoff_evidence.py --self-test

Exit codes: 0 go/collection ok, 1 blocked or missing evidence, 2 unreadable or
invalid input.
"""

from __future__ import annotations

import sys

try:  # Imported as a module (tests, ``python3 -m scripts...``).
    from . import pilot_signoff as _impl
except ImportError:  # Executed directly: scripts/ is sys.path[0].
    import pilot_signoff as _impl  # type: ignore[no-redef]

__all__ = list(_impl.__all__)
globals().update({name: getattr(_impl, name) for name in _impl.__all__})

if __name__ == "__main__":
    sys.exit(_impl.main())
