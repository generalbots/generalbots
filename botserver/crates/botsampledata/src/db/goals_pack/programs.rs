//! The AutoTask half of the pack (#3229): which goal runs which program.
//!
//! A goal run executes a bot program, never a goals-private script: the run
//! stores `program_ref = "tool:{name}"` and that name resolves to
//! `{bot}.gbdialog/{name}.bas` in the bot's git-owned repository (#3224). The
//! pack ships those programs as bot material in
//! `bottemplates/clothing-retailer/`, and this module is the contract between
//! the two halves: one program per launch focus, the key result its checkpoint
//! writes, and the cadence that key result declares.
//!
//! Two rules the table encodes:
//!
//! * **The schedule lives on the run, never in the program** (#3225). A
//!   `SET SCHEDULE` inside a pack program would add a second scheduler
//!   competing with the goal run, so the cron below is what the run stores and
//!   the programs stay plain.
//! * **A program writes a forward-scored key result.** A run marks itself
//!   complete when `value >= target`, so an inverse key result (hours at zero,
//!   target 0) would close at its first successful checkpoint. The restock
//!   program therefore writes "Low-stock alerts resolved same day" and the
//!   campaign program writes "Approved campaign posts"; the inverse readings of
//!   the pack stay human check-ins.

use super::{Focus, GoalPack};

/// One launch goal and the program its run executes at each checkpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PackProgram {
    /// Launch focus the program advances; the pack ships one program per focus.
    pub(crate) focus: Focus,
    /// `goal_runs.program_ref` — always the `tool:{name}` form (#3224).
    pub(crate) program_ref: &'static str,
    /// Title of the key result the checkpoint writes. It must exist in the
    /// focus objective, and its cadence owns the cron below.
    pub(crate) key_result: &'static str,
    /// Cron the *run* holds (`minute hour day-of-month month day-of-week`).
    pub(crate) cron: &'static str,
    /// Time zone the run evaluates the cron in.
    pub(crate) time_zone: &'static str,
}

/// The pack's bindings, one per launch focus, in `Focus::all()` order.
pub(crate) const PACK_PROGRAMS: [PackProgram; 3] = [
    PackProgram {
        focus: Focus::SellThrough,
        program_ref: "tool:sell-through-weekly",
        key_result: "Summer collection sell-through",
        cron: "0 8 * * 1",
        time_zone: "America/Sao_Paulo",
    },
    PackProgram {
        focus: Focus::Restock,
        program_ref: "tool:low-stock-monitor",
        key_result: "Low-stock alerts resolved same day",
        cron: "30 7 * * *",
        time_zone: "America/Sao_Paulo",
    },
    PackProgram {
        focus: Focus::CampaignReach,
        program_ref: "tool:social-queue-draft",
        key_result: "Approved campaign posts",
        cron: "0 16 * * 5",
        time_zone: "America/Sao_Paulo",
    },
];

impl PackProgram {
    /// Tool name inside the reference (`tool:sell-through-weekly` becomes
    /// `sell-through-weekly`).
    pub(crate) fn tool_name(&self) -> Option<&'static str> {
        self.program_ref.strip_prefix("tool:")
    }
}

/// Proves the shipped table still matches the shipped pack: exactly one program
/// per focus, the key result it writes exists, and the cron is the one the key
/// result's cadence announces.
///
/// Pure, so the seed refuses an inconsistent pack before writing a single row
/// and the offline test asserts the same contract without a database.
pub(crate) fn validate_programs(pack: &GoalPack) -> Result<(), String> {
    for focus in Focus::all() {
        let bound = PACK_PROGRAMS
            .iter()
            .filter(|program| program.focus == focus)
            .count();
        if bound != 1 {
            return Err(format!(
                "focus {} carries {bound} AutoTask programs; the pack ships exactly one",
                focus.label()
            ));
        }
    }

    for program in &PACK_PROGRAMS {
        let objective = pack
            .objectives
            .iter()
            .find(|objective| objective.focus == program.focus)
            .ok_or_else(|| {
                format!(
                    "program {} is bound to focus {}, which has no objective in the pack",
                    program.program_ref,
                    program.focus.label()
                )
            })?;

        let key_result = objective
            .key_results
            .iter()
            .find(|key_result| key_result.title == program.key_result)
            .ok_or_else(|| {
                format!(
                    "program {} writes key result '{}', which the {} objective does not carry",
                    program.program_ref,
                    program.key_result,
                    program.focus.label()
                )
            })?;

        let name = program.tool_name().unwrap_or_default();
        if name.is_empty() || name.starts_with("..") || name.contains('/') {
            return Err(format!(
                "program reference '{}' is not a flat tool: reference",
                program.program_ref
            ));
        }

        if !is_cron(&program.cron) {
            return Err(format!(
                "program {} carries the cron '{}', which is not a five-field schedule",
                program.program_ref, program.cron
            ));
        }

        if program.cron != key_result.cadence.cron() {
            return Err(format!(
                "program {} runs '{}', but key result '{}' is {} ({}); the run must keep the cadence the key result announces",
                program.program_ref,
                program.cron,
                key_result.title,
                key_result.cadence.human(),
                key_result.cadence.cron()
            ));
        }

        if program.time_zone.trim().is_empty() {
            return Err(format!(
                "program {} has no time zone, so the cron is evaluated in an implicit one",
                program.program_ref
            ));
        }
    }

    Ok(())
}

/// A five-field cron whose fields are the characters a schedule can contain.
fn is_cron(cron: &str) -> bool {
    let fields: Vec<&str> = cron.split_whitespace().collect();
    fields.len() == 5
        && fields.iter().all(|field| {
            !field.is_empty()
                && field
                    .chars()
                    .all(|character| character.is_ascii_digit() || "*/,-".contains(character))
        })
}
