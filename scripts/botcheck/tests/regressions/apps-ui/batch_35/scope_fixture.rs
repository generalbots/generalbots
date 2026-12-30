const ORG_A: &str = "org-a";
const ORG_B: &str = "org-b";
const BRANCH_A1: &str = "branch-a1";
const BRANCH_A2: &str = "branch-a2";
const BRANCH_B1: &str = "branch-b1";

#[derive(Clone, Copy)]
struct Record {
    id: &'static str,
    scope: &'static str,
    org: Option<&'static str>,
    branch: Option<&'static str>,
    bot: Option<&'static str>,
    owner: Option<&'static str>,
    public: bool,
}

fn records() -> Vec<Record> {
    let row = |id: &'static str, scope: &'static str, org: Option<&'static str>, branch: Option<&'static str>, bot: Option<&'static str>, owner: Option<&'static str>, public: bool| Record { id, scope, org, branch, bot, owner, public };
    vec![
        row("bank-a1-1", "branch", Some(ORG_A), Some(BRANCH_A1), Some("bot-a1"), None, false),
        row("bank-a1-2", "branch", Some(ORG_A), Some(BRANCH_A1), Some("bot-a1"), None, false),
        row("bank-a1-3", "branch", Some(ORG_A), Some(BRANCH_A1), Some("bot-a1"), None, false),
        row("bank-a2-1", "branch", Some(ORG_A), Some(BRANCH_A2), Some("bot-a2"), None, false),
        row("bank-a2-2", "branch", Some(ORG_A), Some(BRANCH_A2), Some("bot-a2"), None, false),
        row("bank-b1-1", "branch", Some(ORG_B), Some(BRANCH_B1), Some("bot-b1"), None, false),
        row("doc-u1", "user", Some(ORG_A), Some(BRANCH_A1), None, Some("u1"), false),
        row("doc-u2", "user", Some(ORG_A), Some(BRANCH_A1), None, Some("u2"), false),
        row("doc-u3", "user", Some(ORG_B), Some(BRANCH_B1), None, Some("u3"), false),
        row("cal-bot-a1", "bot", Some(ORG_A), Some(BRANCH_A1), Some("bot-a1"), None, false),
        row("cal-bot-b1", "bot", Some(ORG_B), Some(BRANCH_B1), Some("bot-b1"), None, false),
        row("plan-org-a", "organization", Some(ORG_A), None, None, None, false),
        row("plan-org-b", "organization", Some(ORG_B), None, None, None, false),
        row("catalog-free", "shared catalog", None, None, None, None, true),
        row("mystery", "unclassified", Some(ORG_A), Some(BRANCH_A1), None, None, false),
    ]
}

#[derive(Clone)]
struct Member {
    id: &'static str,
    org: &'static str,
}

#[derive(Clone)]
struct Context {
    user: String,
    org: String,
    branch: Option<String>,
    bot: Option<String>,
}

fn context_for(user: Option<&Member>, selected: Option<&str>, approved: &[&str], bot: Option<&str>) -> Option<Context> {
    let user = user?;
    if user.id.is_empty() || user.org.is_empty() {
        return None;
    }
    if let Some(branch) = selected {
        if !approved.contains(&branch) {
            return None;
        }
    }
    Some(Context {
        user: user.id.to_string(),
        org: user.org.to_string(),
        branch: selected.map(str::to_string),
        bot: bot.map(str::to_string),
    })
}

fn visible(record: &Record, context: Option<&Context>) -> bool {
    let Some(context) = context else { return false; };
    match record.scope {
        "user" => record.owner == Some(context.user.as_str()) && record.org == Some(context.org.as_str()),
        "bot" => record.bot == context.bot.as_deref() && record.org == Some(context.org.as_str()),
        "branch" => record.org == Some(context.org.as_str()) && record.branch == context.branch.as_deref(),
        "organization" => record.org == Some(context.org.as_str()),
        "shared catalog" => record.public,
        _ => false,
    }
}

fn filtered(records: &[Record], context: Option<&Context>, scoped: Option<&str>) -> Vec<Record> {
    records
        .iter()
        .copied()
        .filter(|record| visible(record, context) && scoped.map_or(true, |scope| record.scope == scope))
        .collect()
}

fn ids(rows: &[Record]) -> String {
    rows.iter().map(|record| record.id).collect::<Vec<_>>().join(",")
}

fn page<'a>(rows: &'a [Record], size: usize, number: usize) -> &'a [Record] {
    let start = (number - 1) * size;
    if start >= rows.len() {
        return &[];
    }
    let end = (start + size).min(rows.len());
    &rows[start..end]
}

#[derive(Debug, PartialEq, Eq)]
struct Target {
    ok: bool,
    reason: Option<&'static str>,
    destination: Option<String>,
}

fn write_target(record: &Record, context: Option<&Context>, requested_branch: Option<&str>) -> Target {
    let Some(context) = context else {
        return Target { ok: false, reason: Some("not visible"), destination: None };
    };
    if record.scope == "unclassified" {
        return Target { ok: false, reason: Some("unclassified"), destination: None };
    }
    if !visible(record, Some(context)) {
        return Target { ok: false, reason: Some("not visible"), destination: None };
    }
    if record.scope == "shared catalog" {
        return Target { ok: false, reason: Some("read-only catalog"), destination: None };
    }
    if record.scope == "branch" {
        if let Some(requested) = requested_branch {
            if Some(requested) != context.branch.as_deref() {
                return Target { ok: false, reason: Some("destination mismatch"), destination: None };
            }
        }
        return Target { ok: true, reason: None, destination: context.branch.clone() };
    }
    if record.scope == "user" {
        return Target { ok: true, reason: None, destination: Some(format!("user:{}", context.user)) };
    }
    if record.scope == "bot" {
        return Target { ok: true, reason: None, destination: Some(format!("bot:{}", context.bot.clone().unwrap_or_default())) };
    }
    Target { ok: true, reason: None, destination: Some(format!("org:{}", context.org)) }
}

#[derive(Debug, PartialEq, Eq)]
struct Recheck {
    allowed: bool,
    reason: Option<&'static str>,
    destination: Option<String>,
}

fn recheck(job_owner: &str, job_org: &str, job_branch: Option<&str>, context: Option<&Context>) -> Recheck {
    let Some(context) = context else {
        return Recheck { allowed: false, reason: Some("missing context"), destination: None };
    };
    if job_owner != context.user {
        return Recheck { allowed: false, reason: Some("owner changed"), destination: None };
    }
    if job_org != context.org {
        return Recheck { allowed: false, reason: Some("organization changed"), destination: None };
    }
    if let Some(branch) = job_branch {
        if Some(branch) != context.branch.as_deref() {
            return Recheck { allowed: false, reason: Some("branch changed"), destination: None };
        }
    }
    Recheck { allowed: true, reason: None, destination: job_branch.map(str::to_string) }
}

fn fixture_contexts() -> (Context, Context, Context, Context, Context) {
    let member_a1 = Member { id: "u1", org: ORG_A };
    let member_a1_other = Member { id: "u2", org: ORG_A };
    let member_b1 = Member { id: "u3", org: ORG_B };
    let foreign = Member { id: "u1", org: ORG_B };
    let Some(ctx_a1) = context_for(Some(&member_a1), Some(BRANCH_A1), &[BRANCH_A1, BRANCH_A2], Some("bot-a1")) else {
        assert!(false, "ctx a1");
        loop {}
    };
    let Some(ctx_a2) = context_for(Some(&member_a1), Some(BRANCH_A2), &[BRANCH_A1, BRANCH_A2], Some("bot-a2")) else {
        assert!(false, "ctx a2");
        loop {}
    };
    let Some(ctx_u2) = context_for(Some(&member_a1_other), Some(BRANCH_A1), &[BRANCH_A1], Some("bot-a1")) else {
        assert!(false, "ctx u2");
        loop {}
    };
    let Some(ctx_b1) = context_for(Some(&member_b1), Some(BRANCH_B1), &[BRANCH_B1], Some("bot-b1")) else {
        assert!(false, "ctx b1");
        loop {}
    };
    let Some(ctx_foreign) = context_for(Some(&foreign), Some(BRANCH_B1), &[BRANCH_B1], Some("bot-b1")) else {
        assert!(false, "ctx foreign");
        loop {}
    };
    (ctx_a1, ctx_a2, ctx_u2, ctx_b1, ctx_foreign)
}

#[test]
fn fixture_visibility_counts_and_pagination_follow_scope() {
    let rows = records();
    let (ctx_a1, ctx_a2, ctx_u2, ctx_b1, _) = fixture_contexts();
    assert_eq!(filtered(&rows, Some(&ctx_a1), Some("branch")).len(), 3);
    assert_eq!(filtered(&rows, Some(&ctx_a2), Some("branch")).len(), 2);
    assert_eq!(filtered(&rows, Some(&ctx_b1), Some("branch")).len(), 1);
    let a1_branch = filtered(&rows, Some(&ctx_a1), Some("branch"));
    assert!(a1_branch.iter().all(|record| record.org == Some(ORG_A)));
    assert_eq!(page(&a1_branch, 2, 1).len(), 2);
    assert_eq!(ids(page(&a1_branch, 2, 2)), "bank-a1-3");
    let a2_branch = filtered(&rows, Some(&ctx_a2), Some("branch"));
    assert!(page(&a2_branch, 2, 2).is_empty());
    assert_eq!(ids(&filtered(&rows, Some(&ctx_u2), Some("user"))), "doc-u2");
    assert_eq!(ids(&filtered(&rows, Some(&ctx_a1), Some("user"))), "doc-u1");
    assert_eq!(ids(&filtered(&rows, Some(&ctx_b1), Some("user"))), "doc-u3");
    assert_eq!(ids(&filtered(&rows, Some(&ctx_a1), Some("organization"))), "plan-org-a");
    assert_eq!(ids(&filtered(&rows, Some(&ctx_b1), Some("organization"))), "plan-org-b");
    assert_eq!(ids(&filtered(&rows, Some(&ctx_a1), Some("bot"))), "cal-bot-a1");
    assert_eq!(filtered(&rows, Some(&ctx_a1), Some("shared catalog")).len(), 1);
    assert!(filtered(&rows, Some(&ctx_a1), Some("unclassified")).is_empty());
    let member_a1 = Member { id: "u1", org: ORG_A };
    assert!(context_for(Some(&member_a1), Some(BRANCH_B1), &[BRANCH_A1, BRANCH_A2], Some("bot-a1")).is_none());
    assert!(context_for(None, Some(BRANCH_A1), &[BRANCH_A1], None).is_none());
}

#[test]
fn fixture_writes_and_delayed_rechecks_stay_inside_verified_scope() {
    let rows = records();
    let (ctx_a1, ctx_a2, ctx_u2, _, ctx_foreign) = fixture_contexts();
    assert_eq!(write_target(&rows[3], Some(&ctx_a2), Some(BRANCH_A2)).destination.as_deref(), Some(BRANCH_A2));
    let mismatch = write_target(&rows[3], Some(&ctx_a2), Some(BRANCH_A1));
    assert!(!mismatch.ok && mismatch.reason == Some("destination mismatch"));
    assert_eq!(write_target(&rows[6], Some(&ctx_a1), None).destination.as_deref(), Some("user:u1"));
    let invisible = write_target(&rows[6], Some(&ctx_u2), None);
    assert!(!invisible.ok && invisible.reason == Some("not visible"));
    assert_eq!(write_target(&rows[11], Some(&ctx_a1), None).destination.as_deref(), Some("org:org-a"));
    let catalog = write_target(&rows[13], Some(&ctx_a1), None);
    assert!(!catalog.ok && catalog.reason == Some("read-only catalog"));
    let unclassified = write_target(&rows[14], Some(&ctx_a1), None);
    assert!(!unclassified.ok && unclassified.reason == Some("unclassified"));

    let job_owner = "u1";
    let job_org = ORG_A;
    let job_branch = Some(BRANCH_A1);
    assert!(recheck(job_owner, job_org, job_branch, Some(&ctx_a1)).allowed);
    let switched = recheck(job_owner, job_org, job_branch, Some(&ctx_a2));
    assert_eq!(switched.reason, Some("branch changed"));
    assert_eq!(switched.destination, None);
    assert_eq!(recheck(job_owner, job_org, job_branch, Some(&ctx_u2)).reason, Some("owner changed"));
    assert_eq!(recheck(job_owner, job_org, job_branch, Some(&ctx_foreign)).reason, Some("organization changed"));
    assert!(!recheck(job_owner, job_org, job_branch, None).allowed);
    assert_eq!(recheck(job_owner, job_org, job_branch, Some(&ctx_a1)).destination.as_deref(), Some(BRANCH_A1));
}

#[test]
fn scope_grants_control_detail_export_and_mutations_after_revocation() {
    let rows = records();
    let (owner, switched, collaborator, foreign, _) = fixture_contexts();
    let member = Member { id: "u2", org: ORG_A };
    let revoked = context_for(Some(&member), Some(BRANCH_A1), &[BRANCH_A2], None);
    assert!(revoked.is_none());
    let cases = [
        (Some(&owner), "bank-a1-1,bank-a1-2,bank-a1-3", true),
        (Some(&collaborator), "bank-a1-1,bank-a1-2,bank-a1-3", true),
        (Some(&switched), "bank-a2-1,bank-a2-2", false),
        (Some(&foreign), "bank-b1-1", false),
        (revoked.as_ref(), "", false),
    ];
    let mut revisions = vec![0; rows.len()];
    for (context, expected, can_edit) in cases {
        let listed = filtered(&rows, context, Some("branch"));
        assert_eq!(ids(&listed), expected);
        let exported = (1..=2).flat_map(|n| page(&listed, 2, n).iter().copied()).collect::<Vec<_>>();
        assert_eq!(ids(&exported), expected);
        let target = &rows[0];
        assert_eq!(visible(target, context), can_edit);
        let before = revisions.clone();
        if write_target(target, context, Some(BRANCH_A1)).ok {
            revisions[0] += 1;
        }
        assert_eq!(revisions[0], before[0] + i32::from(can_edit));
        assert_eq!(revisions[1..], before[1..]);
    }
    assert!(!recheck("u2", ORG_A, Some(BRANCH_A1), revoked.as_ref()).allowed);
}
