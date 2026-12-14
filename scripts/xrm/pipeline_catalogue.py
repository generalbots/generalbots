"""The default XRM phase catalogue.

Mirrors the GB Desktop sources:

* ``botserver/crates/botxrm/src/pipeline_defaults.rs`` — one default pipeline
  per canonical category (`DEFAULT_PIPELINES`);
* ``botserver/crates/botxrm/src/stages.rs`` — the six legacy global stages
  (`GLOBAL_STAGES`).

Keeping the data in one small module lets the integrity rules and the contract
tests import it without loading the rest of the repair logic.
"""

from __future__ import annotations

from dataclasses import dataclass


@dataclass(frozen=True)
class Phase:
    key: str
    label: str
    probability: int
    is_won: bool = False
    is_lost: bool = False


def _phase(key: str, label: str, probability: int) -> Phase:
    return Phase(key, label, probability)


def _won(key: str, label: str) -> Phase:
    return Phase(key, label, 100, is_won=True)


def _lost(key: str, label: str) -> Phase:
    return Phase(key, label, 0, is_lost=True)


# Kept aligned with `DEFAULT_PIPELINES` in Rust.
DEFAULT_PIPELINES: dict[str, tuple[Phase, ...]] = {
    "investor_fund": (
        _phase("researching", "Researching", 10), _phase("contacted", "Contacted", 20),
        _phase("intro", "Intro", 30), _phase("first_meeting", "First meeting", 45),
        _phase("due_diligence", "Due diligence", 60), _phase("term_sheet", "Term sheet", 80),
        _won("committed", "Committed"), _lost("passed", "Passed"),
    ),
    "investor_angel": (
        _phase("target", "Target", 10), _phase("intro", "Intro", 30),
        _phase("pitch", "Pitch", 50), _phase("diligence", "Diligence", 70),
        _won("committed", "Committed"), _lost("passed", "Passed"),
    ),
    "accelerator": (
        _phase("target", "Target", 10), _phase("applied", "Applied", 25),
        _phase("screening", "Screening", 40), _phase("interview", "Interview", 55),
        _phase("offer", "Offer", 80), _won("accepted", "Accepted"), _lost("rejected", "Rejected"),
    ),
    "partner": (
        _phase("prospect", "Prospect", 10), _phase("intro", "Intro", 20),
        _phase("evaluation", "Evaluation", 35), _phase("pilot", "Pilot", 50),
        _phase("agreement", "Agreement", 75), _won("active", "Active"),
        _phase("paused", "Paused", 50), _lost("ended", "Ended"),
    ),
    "customer": (
        _phase("lead", "Lead", 10), _phase("qualified", "Qualified", 25),
        _phase("proposal", "Proposal", 50), _phase("negotiation", "Negotiation", 75),
        _won("won", "Won"), _lost("lost", "Lost"), _phase("renewal", "Renewal", 60),
    ),
    "media": (
        _phase("target", "Target", 10), _phase("pitch", "Pitch", 35),
        _phase("accepted", "Accepted", 60), _phase("interview", "Interview", 80),
        _won("published", "Published"), _lost("declined", "Declined"),
    ),
    "program": (
        _phase("target", "Target", 10), _phase("eligibility", "Eligibility", 20),
        _phase("applied", "Applied", 35), _phase("screening", "Screening", 50),
        _phase("interview", "Interview", 65), _won("awarded", "Awarded"),
        _lost("rejected", "Rejected"),
    ),
    "platform": (
        _phase("target", "Target", 10), _phase("submitted", "Submitted", 40),
        _won("listed", "Listed"), _lost("rejected", "Rejected"), _phase("stale", "Stale", 10),
    ),
    "lead": (
        _phase("new", "New", 10), _phase("contacted", "Contacted", 30),
        _phase("qualified", "Qualified", 60), _won("converted", "Converted"),
        _lost("disqualified", "Disqualified"),
    ),
    "vendor": (
        _phase("prospect", "Prospect", 10), _phase("evaluation", "Evaluation", 40),
        _phase("contract", "Contract", 70), _won("active", "Active"),
        _lost("terminated", "Terminated"),
    ),
    "other": (
        _phase("new", "New", 10), _phase("in_progress", "In progress", 50),
        _won("done", "Done"), _lost("archived", "Archived"),
    ),
}

# The six legacy global stages seeded by `stages.rs` for branches with deals.
GLOBAL_STAGES: tuple[Phase, ...] = (
    Phase("new", "new", 10),
    Phase("qualified", "qualified", 25),
    Phase("proposal", "proposal", 50),
    Phase("negotiation", "negotiation", 75),
    Phase("won", "won", 100, is_won=True),
    Phase("lost", "lost", 0, is_lost=True),
)
