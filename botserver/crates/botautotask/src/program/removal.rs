//! #3224 — removing a goal program only when no other run references it.
//!
//! Deleting a goal deletes its runs, but a program generated for that goal can
//! still be executing for another goal: the same `.gbdialog` tool may be bound
//! by several `goal_runs` rows (the repository is shared bot state, not
//! per-goal state). The removal is therefore a decision, not a blanket delete:
//!
//! 1. count the runs that reference the program outside the goal being
//!    deleted ([`ProgramReferences`]);
//! 2. any reference keeps the file ([`RemovalDecision::Keep`]) and the remove
//!    seam is never called;
//! 3. only an unreferenced program is removed, and a repository adapter that
//!    cannot delete reports [`Removal::Unsupported`] instead of pretending.

use uuid::Uuid;

use super::{ProgramName, ProgramNameError};
use crate::types::AutoTaskState;

/// Counts the runs of other goals that still bind a program.
pub trait ProgramReferences {
    /// Objective ids, other than `excluding_objective`, whose runs reference
    /// `name` in this bot. Empty when the program is safe to remove.
    fn referencing_objectives(
        &self,
        bot_id: Uuid,
        name: &ProgramName,
        excluding_objective: Uuid,
    ) -> Result<Vec<Uuid>, String>;
}

/// Removes one committed source file.
pub trait ProgramRemover {
    /// Deletes `file_name` from the bot's repository, returning true when the
    /// file was removed (or was already gone).
    fn remove_program(&self, bot_id: Uuid, file_name: &str) -> Result<bool, String>;
}

/// What the reference count says about a program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemovalDecision {
    /// Other runs still bind the program; the file must stay.
    Keep { objectives: Vec<Uuid> },
    /// No other run binds the program.
    Remove,
}

/// Decides whether the program may be deleted with the goal.
pub fn plan_removal(
    references: &dyn ProgramReferences,
    bot_id: Uuid,
    name: &ProgramName,
    deleting_objective: Uuid,
) -> Result<RemovalDecision, String> {
    let objectives = references
        .referencing_objectives(bot_id, name, deleting_objective)
        .map_err(|e| format!("reference count for {}: {e}", name.as_str()))?;
    if objectives.is_empty() {
        Ok(RemovalDecision::Remove)
    } else {
        Ok(RemovalDecision::Keep { objectives })
    }
}

/// Result of a removal attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Removal {
    /// The file was removed from the repository.
    Removed { relative_path: String },
    /// Other goals still reference the program; nothing was touched.
    Kept { objectives: Vec<Uuid> },
    /// The program is unreferenced but the adapter cannot delete repo files.
    Unsupported { relative_path: String },
}

/// Removes `name` only when no other goal references it.
pub fn remove_with(
    remover: &dyn ProgramRemover,
    references: &dyn ProgramReferences,
    bot_id: Uuid,
    name: &ProgramName,
    deleting_objective: Uuid,
) -> Result<Removal, String> {
    match plan_removal(references, bot_id, name, deleting_objective)? {
        RemovalDecision::Keep { objectives } => Ok(Removal::Kept { objectives }),
        RemovalDecision::Remove => {
            let file_name = name.file_name();
            match remover.remove_program(bot_id, &file_name) {
                Ok(true) => Ok(Removal::Removed {
                    relative_path: name.relative_path(),
                }),
                Ok(false) => Ok(Removal::Unsupported {
                    relative_path: name.relative_path(),
                }),
                Err(error) => Err(format!("remove {}: {error}", name.as_str())),
            }
        }
    }
}

/// [`ProgramRemover`] over the bot's git source facade. The facade may not
/// support deletion (it returns `Ok(false)`), in which case the file is kept
/// and the caller reports [`Removal::Unsupported`] — never a silent success.
pub struct SourceOpsRemover<'a> {
    sources: &'a dyn crate::types::BotSourceOps,
}

impl<'a> SourceOpsRemover<'a> {
    #[must_use]
    pub fn new(sources: &'a dyn crate::types::BotSourceOps) -> Self {
        Self { sources }
    }
}

impl ProgramRemover for SourceOpsRemover<'_> {
    fn remove_program(&self, bot_id: Uuid, file_name: &str) -> Result<bool, String> {
        self.sources
            .remove_source(bot_id, file_name)
            .map_err(|e| e.to_string())
    }
}

/// Parses a stored `program_ref` for a removal decision.
pub fn parse_for_removal(raw: &str, bot_name: &str) -> Result<ProgramName, ProgramNameError> {
    ProgramName::parse_for_bot(raw, bot_name)
}

/// Host entry point: removes an unreferenced goal program through the state's
/// repository facade. A bot without a git project keeps the file.
pub fn remove_if_unreferenced(
    state: &dyn AutoTaskState,
    references: &dyn ProgramReferences,
    bot_id: Uuid,
    name: &ProgramName,
    deleting_objective: Uuid,
) -> Result<Removal, String> {
    let Some(sources) = state.source_ops() else {
        // Without a repository there is nothing to delete, but a referenced
        // program must still report the goals that keep it.
        return match plan_removal(references, bot_id, name, deleting_objective)? {
            RemovalDecision::Keep { objectives } => Ok(Removal::Kept { objectives }),
            RemovalDecision::Remove => Ok(Removal::Unsupported {
                relative_path: name.relative_path(),
            }),
        };
    };
    remove_with(&SourceOpsRemover::new(sources), references, bot_id, name, deleting_objective)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct FixedRefs {
        objectives: Vec<Uuid>,
    }

    impl ProgramReferences for FixedRefs {
        fn referencing_objectives(
            &self,
            _bot_id: Uuid,
            _name: &ProgramName,
            _excluding_objective: Uuid,
        ) -> Result<Vec<Uuid>, String> {
            Ok(self.objectives.clone())
        }
    }

    #[derive(Default)]
    struct CountingRemover {
        removed: RefCell<Vec<String>>,
        supported: bool,
    }

    impl ProgramRemover for CountingRemover {
        fn remove_program(&self, _bot_id: Uuid, file_name: &str) -> Result<bool, String> {
            self.removed.borrow_mut().push(file_name.to_string());
            Ok(self.supported)
        }
    }

    fn name(raw: &str) -> ProgramName {
        match ProgramName::parse(raw) {
            Ok(name) => name,
            Err(error) => panic!("test name {raw} is invalid: {error}"),
        }
    }

    #[test]
    fn a_referenced_program_is_kept_and_never_deleted() {
        let other_goal = Uuid::new_v4();
        let refs = FixedRefs {
            objectives: vec![other_goal],
        };
        let remover = CountingRemover {
            supported: true,
            ..CountingRemover::default()
        };
        let restock = name("tool:restock");
        let deleting = Uuid::new_v4();
        let result = remove_with(&remover, &refs, Uuid::new_v4(), &restock, deleting);
        assert_eq!(result, Ok(Removal::Kept { objectives: vec![other_goal] }));
        assert!(remover.removed.borrow().is_empty());
    }

    #[test]
    fn an_unreferenced_program_is_removed() {
        let refs = FixedRefs { objectives: Vec::new() };
        let remover = CountingRemover {
            supported: true,
            ..CountingRemover::default()
        };
        let restock = name("tool:restock");
        let result = remove_with(&remover, &refs, Uuid::new_v4(), &restock, Uuid::new_v4());
        assert_eq!(
            result,
            Ok(Removal::Removed {
                relative_path: "restock.bas".to_string()
            })
        );
        assert_eq!(remover.removed.borrow().as_slice(), ["restock.bas"]);
    }

    #[test]
    fn an_adapter_without_delete_support_reports_unsupported() {
        let refs = FixedRefs { objectives: Vec::new() };
        let remover = CountingRemover::default();
        let restock = name("tool:restock");
        let result = remove_with(&remover, &refs, Uuid::new_v4(), &restock, Uuid::new_v4());
        assert_eq!(
            result,
            Ok(Removal::Unsupported {
                relative_path: "restock.bas".to_string()
            })
        );
    }

    #[test]
    fn the_reference_count_excludes_the_goal_being_deleted() {
        // The store query takes the excluding objective; this fake proves the
        // decision trusts it instead of counting the caller's own runs.
        struct AssertingRefs {
            expected: Uuid,
        }
        impl ProgramReferences for AssertingRefs {
            fn referencing_objectives(
                &self,
                _bot_id: Uuid,
                _name: &ProgramName,
                excluding_objective: Uuid,
            ) -> Result<Vec<Uuid>, String> {
                assert_eq!(excluding_objective, self.expected);
                Ok(Vec::new())
            }
        }
        let deleting = Uuid::new_v4();
        let restock = name("tool:restock");
        let decision = plan_removal(
            &AssertingRefs { expected: deleting },
            Uuid::new_v4(),
            &restock,
            deleting,
        );
        assert_eq!(decision, Ok(RemovalDecision::Remove));
    }
}
