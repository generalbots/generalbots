//! Deterministic in-memory model of the #4430 workspace page delete contract.
//!
//! `delete_page` in `handlers_pages.rs` locks and resolves the page inside one
//! Diesel transaction, checks branch scope, membership and delete permission,
//! refuses cross-workspace or nested children, removes comments, versions and
//! direct children, deletes the parent checking for exactly one affected row,
//! and commits (returning the affected workspace) only on success. This
//! fixture mirrors that contract so rollback, scope isolation, concurrent
//! removal and safe retry can be exercised without a database.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Caller {
    pub user_id: &'static str,
    pub branch_id: &'static str,
    pub anonymous: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkspaceRow {
    pub id: &'static str,
    pub branch_id: &'static str,
    pub created_by: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemberRow {
    pub workspace_id: &'static str,
    pub user_id: &'static str,
    pub role: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageRow {
    pub id: &'static str,
    pub workspace_id: &'static str,
    pub parent_id: Option<&'static str>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommentRow {
    pub id: &'static str,
    pub workspace_id: &'static str,
    pub page_id: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VersionRow {
    pub id: &'static str,
    pub page_id: &'static str,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeleteFixture {
    pub workspaces: Vec<WorkspaceRow>,
    pub members: Vec<MemberRow>,
    pub pages: Vec<PageRow>,
    pub comments: Vec<CommentRow>,
    pub versions: Vec<VersionRow>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeleteFailure {
    PageNotFound,
    WorkspaceNotFound,
    PermissionDenied,
    InvalidOperation(&'static str),
    DbError,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    None,
    FailAfterDependents,
    StaleParent,
}

fn role_can_delete(role: &str) -> bool {
    matches!(role, "owner" | "admin")
}

impl DeleteFixture {
    pub fn delete_page(
        &mut self,
        page_id: &'static str,
        caller: Caller,
        fault: Fault,
    ) -> Result<&'static str, DeleteFailure> {
        if caller.anonymous {
            return Err(DeleteFailure::PermissionDenied);
        }
        let mut tx = self.clone();
        let workspace_id = tx.delete_page_inner(page_id, caller, fault)?;
        *self = tx;
        Ok(workspace_id)
    }

    fn delete_page_inner(
        &mut self,
        page_id: &'static str,
        caller: Caller,
        fault: Fault,
    ) -> Result<&'static str, DeleteFailure> {
        let page = self
            .pages
            .iter()
            .find(|page| page.id == page_id)
            .cloned()
            .ok_or(DeleteFailure::PageNotFound)?;
        let workspace = self
            .workspaces
            .iter()
            .find(|workspace| workspace.id == page.workspace_id)
            .cloned()
            .ok_or(DeleteFailure::WorkspaceNotFound)?;
        if workspace.branch_id != caller.branch_id {
            return Err(DeleteFailure::PermissionDenied);
        }
        let role = match self
            .members
            .iter()
            .find(|member| member.workspace_id == workspace.id && member.user_id == caller.user_id)
        {
            Some(member) => member.role,
            None if workspace.created_by == caller.user_id => "owner",
            None => return Err(DeleteFailure::PermissionDenied),
        };
        if !role_can_delete(role) {
            return Err(DeleteFailure::PermissionDenied);
        }
        if self
            .pages
            .iter()
            .any(|page| page.parent_id == Some(page_id) && page.workspace_id != workspace.id)
        {
            return Err(DeleteFailure::InvalidOperation(
                "Page deletion crosses workspace boundary",
            ));
        }
        let child_ids: Vec<&'static str> = self
            .pages
            .iter()
            .filter(|page| page.workspace_id == workspace.id && page.parent_id == Some(page_id))
            .map(|page| page.id)
            .collect();
        if !child_ids.is_empty()
            && self.pages.iter().any(|page| {
                matches!(page.parent_id, Some(parent) if child_ids.contains(&parent))
            })
        {
            return Err(DeleteFailure::InvalidOperation(
                "Cannot delete a page with nested subpages",
            ));
        }

        let mut affected_page_ids = child_ids.clone();
        affected_page_ids.push(page_id);
        self.comments.retain(|comment| {
            !(comment.workspace_id == workspace.id
                && affected_page_ids.contains(&comment.page_id))
        });
        self.versions
            .retain(|version| !affected_page_ids.contains(&version.page_id));
        if !child_ids.is_empty() {
            self.pages.retain(|page| {
                !(page.workspace_id == workspace.id && child_ids.contains(&page.id))
            });
        }
        if fault == Fault::FailAfterDependents {
            return Err(DeleteFailure::DbError);
        }
        if fault == Fault::StaleParent {
            return Err(DeleteFailure::PageNotFound);
        }
        let deleted = self
            .pages
            .iter()
            .filter(|page| page.workspace_id == workspace.id && page.id == page_id)
            .count();
        if deleted != 1 {
            return Err(DeleteFailure::PageNotFound);
        }
        self.pages
            .retain(|page| !(page.workspace_id == workspace.id && page.id == page_id));
        Ok(workspace.id)
    }
}

pub const OWNER: Caller = Caller {
    user_id: "owner-1",
    branch_id: "branch-1",
    anonymous: false,
};
pub const VIEWER: Caller = Caller {
    user_id: "viewer-1",
    branch_id: "branch-1",
    anonymous: false,
};
pub const FOREIGN_OWNER: Caller = Caller {
    user_id: "owner-2",
    branch_id: "branch-1",
    anonymous: false,
};
pub const WRONG_BRANCH: Caller = Caller {
    user_id: "owner-1",
    branch_id: "branch-2",
    anonymous: false,
};
pub const ANONYMOUS: Caller = Caller {
    user_id: "owner-1",
    branch_id: "branch-1",
    anonymous: true,
};

pub fn sample_store() -> DeleteFixture {
    DeleteFixture {
        workspaces: vec![
            WorkspaceRow {
                id: "ws-1",
                branch_id: "branch-1",
                created_by: "owner-1",
            },
            WorkspaceRow {
                id: "ws-2",
                branch_id: "branch-1",
                created_by: "owner-2",
            },
        ],
        members: vec![
            MemberRow {
                workspace_id: "ws-1",
                user_id: "owner-1",
                role: "owner",
            },
            MemberRow {
                workspace_id: "ws-1",
                user_id: "viewer-1",
                role: "viewer",
            },
            MemberRow {
                workspace_id: "ws-2",
                user_id: "owner-2",
                role: "owner",
            },
        ],
        pages: vec![
            PageRow {
                id: "target-parent",
                workspace_id: "ws-1",
                parent_id: None,
            },
            PageRow {
                id: "target-child",
                workspace_id: "ws-1",
                parent_id: Some("target-parent"),
            },
            PageRow {
                id: "sibling",
                workspace_id: "ws-1",
                parent_id: None,
            },
            PageRow {
                id: "other-parent",
                workspace_id: "ws-2",
                parent_id: None,
            },
            PageRow {
                id: "other-child",
                workspace_id: "ws-2",
                parent_id: Some("other-parent"),
            },
        ],
        comments: vec![
            CommentRow {
                id: "c-parent",
                workspace_id: "ws-1",
                page_id: "target-parent",
            },
            CommentRow {
                id: "c-child",
                workspace_id: "ws-1",
                page_id: "target-child",
            },
            CommentRow {
                id: "c-sibling",
                workspace_id: "ws-1",
                page_id: "sibling",
            },
            CommentRow {
                id: "c-other",
                workspace_id: "ws-2",
                page_id: "other-parent",
            },
        ],
        versions: vec![
            VersionRow {
                id: "v-parent",
                page_id: "target-parent",
            },
            VersionRow {
                id: "v-child",
                page_id: "target-child",
            },
            VersionRow {
                id: "v-sibling",
                page_id: "sibling",
            },
            VersionRow {
                id: "v-other",
                page_id: "other-parent",
            },
        ],
    }
}
