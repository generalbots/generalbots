use super::*;

fn creation_context(at_limit: bool) -> CreationContext {
    let branch_id = Uuid::new_v4();
    CreationContext {
        seller: SellerSummary {
            id: None,
            name: "Seller".into(),
        },
        organization: OrganizationSummary {
            id: Uuid::new_v4(),
            name: "Org".into(),
            slug: "org".into(),
        },
        branch: BranchSummary {
            id: branch_id,
            name: "main".into(),
            slug: "main".into(),
        },
        workspace: WorkspaceSummary {
            id: Some(Uuid::new_v4()),
            name: "Workspace".into(),
            branch_id,
        },
        capability: CreationCapability {
            can_create: true,
            role: "owner".into(),
            owner_action: None,
        },
        plan: PlanSummary {
            id: "free".into(),
            display_name: "Free".into(),
        },
        allowance: BotAllowance {
            plan_id: "free".into(),
            limit: Some(1),
            used: u64::from(at_limit),
            pending: 0,
            remaining: Some(u64::from(!at_limit)),
            at_limit,
        },
        recommended_template: "core/default.gbai".into(),
        templates: vec![TemplateOption {
            id: "core/default.gbai".into(),
            label: "Default".into(),
            recommended: true,
        }],
        comparison: None,
        creation_id: Uuid::new_v4(),
    }
}

#[test]
fn sheet_disables_create_when_bot_quota_is_exhausted() {
    let exhausted = render_sheet(&creation_context(true));
    assert!(exhausted.contains("<button type=\"submit\" disabled data-i18n=\"cloud-create-bot\">"));

    let available = render_sheet(&creation_context(false));
    assert!(available.contains("<button type=\"submit\" data-i18n=\"cloud-create-bot\">"));
    assert!(!available.contains("<button type=\"submit\" disabled"));
}

#[test]
fn translated_labels_leave_destination_slots_and_price_intact() {
    let mut context = creation_context(true);
    context.organization.name = "A & B".into();
    context.comparison = crate::bot_create::quota::standard_comparison_for("free");
    let sheet = render_sheet(&context);
    let offer = context.comparison.as_ref().expect("standard comparison");
    let price = format!(
        "{} {:.2}",
        offer.currency.to_ascii_uppercase(),
        offer.price_cents as f64 / 100.0
    );
    assert!(sheet.contains(&price));
    assert!(sheet.contains("<bdi>A &amp; B</bdi>"));
    assert!(sheet.contains("Used</span> 1 / 1"));
    assert!(sheet.contains("Remaining bot allowance</span> 0"));
    assert!(sheet.contains("Bot limit</span> 5"));
    assert!(sheet.contains("data-bot-address-preview hidden"));
    assert!(!sheet.contains("id=\"bot-allowance\" data-i18n"));
}

#[test]
fn workspace_fallback_scopes_drafts_by_branch_without_submitting_a_branch_as_workspace() {
    let mut context = creation_context(false);
    context.workspace.id = None;
    let sheet = render_sheet(&context);
    assert!(sheet.contains(&format!(
        "data-bot-draft-scope=\"branch-{}\"",
        context.branch.id
    )));
    assert!(sheet.contains("name=\"workspace_id\" value=\"\""));
}
