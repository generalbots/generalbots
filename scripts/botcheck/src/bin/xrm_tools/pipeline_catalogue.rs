//! The default XRM phase catalogue (pipeline_catalogue.py).

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Phase {
    pub key: &'static str,
    pub label: &'static str,
    pub probability: i64,
    pub is_won: bool,
    pub is_lost: bool,
}

const fn phase(key: &'static str, label: &'static str, probability: i64) -> Phase {
    Phase { key, label, probability, is_won: false, is_lost: false }
}

const fn won(key: &'static str, label: &'static str) -> Phase {
    Phase { key, label, probability: 100, is_won: true, is_lost: false }
}

const fn lost(key: &'static str, label: &'static str) -> Phase {
    Phase { key, label, probability: 0, is_won: false, is_lost: true }
}

const INVESTOR_FUND: [Phase; 8] = [
    phase("researching", "Researching", 10),
    phase("contacted", "Contacted", 20),
    phase("intro", "Intro", 30),
    phase("first_meeting", "First meeting", 45),
    phase("due_diligence", "Due diligence", 60),
    phase("term_sheet", "Term sheet", 80),
    won("committed", "Committed"),
    lost("passed", "Passed"),
];
const INVESTOR_ANGEL: [Phase; 6] = [
    phase("target", "Target", 10),
    phase("intro", "Intro", 30),
    phase("pitch", "Pitch", 50),
    phase("diligence", "Diligence", 70),
    won("committed", "Committed"),
    lost("passed", "Passed"),
];
const ACCELERATOR: [Phase; 7] = [
    phase("target", "Target", 10),
    phase("applied", "Applied", 25),
    phase("screening", "Screening", 40),
    phase("interview", "Interview", 55),
    phase("offer", "Offer", 80),
    won("accepted", "Accepted"),
    lost("rejected", "Rejected"),
];
const PARTNER: [Phase; 8] = [
    phase("prospect", "Prospect", 10),
    phase("intro", "Intro", 20),
    phase("evaluation", "Evaluation", 35),
    phase("pilot", "Pilot", 50),
    phase("agreement", "Agreement", 75),
    won("active", "Active"),
    phase("paused", "Paused", 50),
    lost("ended", "Ended"),
];
const CUSTOMER: [Phase; 7] = [
    phase("lead", "Lead", 10),
    phase("qualified", "Qualified", 25),
    phase("proposal", "Proposal", 50),
    phase("negotiation", "Negotiation", 75),
    won("won", "Won"),
    lost("lost", "Lost"),
    phase("renewal", "Renewal", 60),
];
const MEDIA: [Phase; 6] = [
    phase("target", "Target", 10),
    phase("pitch", "Pitch", 35),
    phase("accepted", "Accepted", 60),
    phase("interview", "Interview", 80),
    won("published", "Published"),
    lost("declined", "Declined"),
];
const PROGRAM: [Phase; 7] = [
    phase("target", "Target", 10),
    phase("eligibility", "Eligibility", 20),
    phase("applied", "Applied", 35),
    phase("screening", "Screening", 50),
    phase("interview", "Interview", 65),
    won("awarded", "Awarded"),
    lost("rejected", "Rejected"),
];
const PLATFORM: [Phase; 5] = [
    phase("target", "Target", 10),
    phase("submitted", "Submitted", 40),
    won("listed", "Listed"),
    lost("rejected", "Rejected"),
    phase("stale", "Stale", 10),
];
const LEAD: [Phase; 5] = [
    phase("new", "New", 10),
    phase("contacted", "Contacted", 30),
    phase("qualified", "Qualified", 60),
    won("converted", "Converted"),
    lost("disqualified", "Disqualified"),
];
const VENDOR: [Phase; 5] = [
    phase("prospect", "Prospect", 10),
    phase("evaluation", "Evaluation", 40),
    phase("contract", "Contract", 70),
    won("active", "Active"),
    lost("terminated", "Terminated"),
];
const OTHER: [Phase; 4] = [
    phase("new", "New", 10),
    phase("in_progress", "In progress", 50),
    won("done", "Done"),
    lost("archived", "Archived"),
];

pub const GLOBAL_STAGES: [Phase; 6] = [
    phase("new", "new", 10),
    phase("qualified", "qualified", 25),
    phase("proposal", "proposal", 50),
    phase("negotiation", "negotiation", 75),
    won("won", "won"),
    lost("lost", "lost"),
];

pub fn default_pipelines(category: &str) -> Option<&'static [Phase]> {
    match category {
        "investor_fund" => Some(&INVESTOR_FUND),
        "investor_angel" => Some(&INVESTOR_ANGEL),
        "accelerator" => Some(&ACCELERATOR),
        "partner" => Some(&PARTNER),
        "customer" => Some(&CUSTOMER),
        "media" => Some(&MEDIA),
        "program" => Some(&PROGRAM),
        "platform" => Some(&PLATFORM),
        "lead" => Some(&LEAD),
        "vendor" => Some(&VENDOR),
        "other" => Some(&OTHER),
        _ => None,
    }
}
