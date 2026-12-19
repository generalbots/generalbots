use super::app_fixtures::{
    Branch, Kyc, Learn, PricingRule, Retail, StockRow, DENIED_TEXT, KYC_DENIED, KYC_EMPTY,
    PRICING_DESC, PRICING_EMPTY, RETAIL_EMPTY,
};
use super::dom_states::{self, Node, Spec};
use super::fraud_fixture::{Fraud, FraudEvent, Transaction};
use super::support::{locale_keys, require_match, require_text, suite, LOCALES};

const STATE_KEYS: &[&str] = &[
    "gb-state-loading",
    "gb-state-empty-title",
    "gb-state-empty-desc",
    "gb-state-error-title",
    "gb-state-error-desc",
    "gb-state-retry",
    "gb-state-filtered-title",
    "gb-state-filtered-desc",
    "gb-state-clear-filters",
    "fraud-access-denied",
    "fraud-access-denied-desc",
];

#[test]
fn shared_states_source_owns_roles_skeletons_and_actions() {
    let source = suite("js/gb-states.js");
    require_text(&source, "var SKELETON_SHAPES", "shared skeleton shapes");
    require_match(&source, r"cards:\s*\{\s*rows:\s*3,\s*lines:\s*2,\s*card:\s*true", "card skeleton shape");
    require_text(&source, "data-gb-states-block", "shared states block attribute");
    require_text(&source, r#"wrap.setAttribute("data-gb-states-block", "loading")"#, "loading block marker");
    require_text(&source, r#"wrap.setAttribute("data-gb-states-block", kind)"#, "kind block marker");
    require_text(&source, r#"wrap.setAttribute("role", "alert")"#, "error alert role");
    require_text(&source, r#"wrap.setAttribute("aria-live", "assertive")"#, "error assertive live");
    require_text(&source, r#"wrap.setAttribute("role", "status")"#, "status role");
    require_text(&source, r#"wrap.setAttribute("aria-live", "polite")"#, "polite live");
    require_text(&source, r#"host.setAttribute("aria-busy", "true")"#, "loading marks host busy");
    require_text(&source, r#"host.removeAttribute("aria-busy")"#, "panels clear host busy");
    require_text(&source, "data-gb-states-cell", "tbody mount cell");
    require_text(&source, r#"t("gb-state-retry", "Try again")"#, "shared retry label");
    require_text(&source, "gb-state-clear-filters", "clear filters action key");
    require_text(&source, "Clear filters", "clear filters label");
    require_text(&source, "empty-state-title", "shared title class");
    require_text(&source, "empty-state-action", "shared action class");

    let gb_icons_check = source.contains("empty-state-message") && source.contains("empty-state-icon");
    assert!(gb_icons_check, "shared panel classes are present");
}

#[test]
fn retail_source_uses_shared_states_for_tables_and_pricing() {
    let states = suite("retail/retail-states.js");
    require_text(&states, "retail-branches-denied", "retail denied key");
    require_text(&states, DENIED_TEXT, "retail denied copy");
    require_text(&states, "global.gbStates", "retail adapter delegates to shared states");
    let retail = suite("retail/retail.js");
    require_text(
        &retail,
        "states.filtered(tbody,{onAction:function(){filterBranch('all');}})",
        "retail filtered state clears branch filter",
    );
    require_text(&retail, "states.loading(document.getElementById('stock-tbody'),'table')", "stock loading shape");
    require_text(&retail, "states.denied(tbody,loadStock,'table')", "stock denied path");
    require_text(&retail, "apiCall('/api/retail/stock'+scopeQuery())", "stock endpoint");
    require_text(&retail, "titleKey:'retail-no-stock'", "retail stock empty key");
    require_text(&retail, "titleFallback:'No stock entries for this branch and period.'", "retail stock empty copy");
    require_text(&retail, "titleKey:'retail-no-pricing-rules'", "pricing empty key");
    require_text(&retail, "titleFallback:'No Pricing Rules'", "pricing empty title");
    require_text(&retail, "descFallback:'Configure price tiers and branch-specific pricing'", "pricing empty description");
    require_text(&retail, "class=\"retail-card\"><h4>", "pricing card markup");
    assert!(!retail.contains(".retail-empty"), "retail app code no longer renders legacy .retail-empty");
    let denied_branch = suite("retail/retail-dashboard.js");
    require_text(&denied_branch, "ctx.states.denied", "dashboard cards share denied state");
}

#[test]
fn fraud_4418_requires_a_readable_report_and_exact_download_identity() {
    let actions = suite("fraud/fraud-actions.js");
    let runtime = rquickjs::Runtime::new().expect("QuickJS runtime");
    let context = rquickjs::Context::full(&runtime).expect("QuickJS context");
    context.with(|ctx| {
        ctx.eval::<(), _>("var window = globalThis;").expect("window");
        ctx.eval::<(), _>(actions.as_str()).expect("Fraud actions");
        let verified = ctx.eval::<bool, _>(r#"
            const valid = GBFraudActions.readableReport;
            const row = {id:"report-a", period:"2026-12", total_transactions:0};
            valid(row) && !valid(null) && !valid({success:true}) &&
            !valid({id:"metadata"}) && !valid({...row, status:"pending"}) &&
            !valid({...row, id:" "}) && !valid({...row, total_transactions:-1})
        "#).expect("report validator");
        assert!(verified, "only an identified, readable summary permits export");
    });
    assert!(!actions.contains("|| rows[0]"), "never substitute an unrelated report");
    require_text(&actions, "String(row.id) === String(reportId)", "exact report download");
    require_text(&actions, "await ctx.loadReports()", "verify generation in the catalog");
    let fraud = suite("fraud/fraud.js");
    require_text(&fraud, "revision !== reportRevision", "older loads cannot replace the current scope");
    require_text(&fraud, "if (!data.length && tableFailure", "retain verified rows on refresh error");
}

#[test]
fn kyc_learn_and_fraud_sources_keep_shared_state_copy() {
    let kyc = suite("kyc/kyc.js");
    require_text(&kyc, "renderLoadingState(grid,'cards')", "kyc loading cards");
    require_text(&kyc, "renderDeniedState(grid,loadVerifications,'cards')", "kyc denied path");
    require_text(&kyc, "xrm-kyc-unavailable", "kyc denied key");
    require_text(&kyc, "KYC data unavailable", "kyc denied copy");
    require_text(&kyc, "titleFallback:'No Verifications'", "kyc empty title");
    require_text(&kyc, "titleFallback:'No documents awaiting signature'", "signature table empty title");
    require_text(&kyc, "titleFallback:'No digital certificates found'", "certificate grid empty title");

    let learn_states = suite("learn/learn-states.js");
    require_text(&learn_states, "learn-app-unavailable", "learn denied key");
    require_text(&learn_states, "Learn content unavailable", "learn denied copy");
    let learn = suite("learn/learn-app.js");
    require_text(&learn, "states.loading(grid, \"cards\")", "learn loading cards");
    require_text(&learn, "states.denied(grid, loadCourses, \"cards\")", "learn denied path");
    require_text(&learn, "titleFallback: \"No Courses Available\"", "learn courses empty title");
    require_text(&learn, "titleFallback: \"No Certifications\"", "learn certs empty title");
    require_text(&learn, "titleFallback: \"No badges earned yet\"", "learn badges empty title");
    require_text(&learn, "class=\"learn-app-card\"", "learn course cards");

    let fraud_states = suite("fraud/fraud-states.js");
    require_text(&fraud_states, "fraud-access-denied", "fraud denied key");
    require_text(&fraud_states, "You do not have permission to view this fraud data.", "fraud denied copy");
    let fraud = suite("fraud/fraud.js");
    require_text(&fraud, "states.loading(document.getElementById(id), shape || 'table')", "fraud loading shape");
    require_text(&fraud, "'No transactions found'", "fraud transactions empty title");
    require_text(&fraud, "'No rules configured'", "fraud rules empty title");
    require_text(&fraud, "'Blocklist is empty'", "fraud blocklist empty title");
    require_text(&fraud, "'No reports generated'", "fraud reports empty title");
    require_text(&fraud, "Signals are unavailable. Flagged transactions could not be loaded.", "fraud signals error copy");
    require_text(&fraud, "states.filtered(container, {", "fraud filtered path");
    require_text(&fraud, "activeFilter.value = '';", "fraud filtered action resets filter");
    let review = suite("fraud/fraud-review.js");
    require_text(&review, "fraud-queue-error", "queue error key");
    require_text(&review, "\"No flagged transactions.\"", "queue empty copy");
    require_text(&review, "data-retry-events", "queue retry marker");
    require_text(&review, "\"{count} awaiting review\"", "queue count copy");
    require_text(&review, "event.risk_score != null || event.action_taken === \"review\"", "queue filters flagged events");
}

#[test]
fn shared_state_copy_exists_in_all_ten_locale_catalogs() {
    for locale in LOCALES {
        let keys = locale_keys(locale);
        for key in STATE_KEYS {
            assert!(
                keys.contains(*key),
                "{locale} catalogs are missing {key}"
            );
        }
    }
}

#[test]
fn rust_shared_renderer_matches_loading_empty_denied_and_filtered_contract() {
    let mut host = Node::new("div");
    dom_states::loading(&mut host, "table");
    dom_states::expect_loading(&host);
    assert_eq!(dom_states::blocks(&host).len(), 1);
    assert_eq!(host.find_all_class("skeleton").len(), 5);

    dom_states::empty(&mut host, &Spec::new().title(RETAIL_EMPTY));
    dom_states::expect_empty(&host, RETAIL_EMPTY);

    dom_states::denied(&mut host, &Spec::new().title(KYC_DENIED));
    assert_eq!(dom_states::expect_denied(&host, KYC_DENIED), "Try again");

    dom_states::filtered(&mut host, &Spec::new());
    assert_eq!(
        dom_states::expect_filtered(&host, "No matching results"),
        "Clear filters"
    );

    let mut table = Node::new("tbody");
    table.set_attr("data-gb-colspan", "4");
    dom_states::loading(&mut table, "table");
    dom_states::expect_loading(&table);
    let Some(cell) = table.descendants()[0].find_attr("data-gb-states-cell") else {
        assert!(false, "tbody mount cell");
        return;
    };
    assert_eq!(cell.attr("colspan"), Some("4"));
}

#[test]
fn retail_fixture_shared_states_loading_empty_filtered_denied_and_pricing() {
    let mut retail = Retail::new();
    retail.load_stock();
    dom_states::expect_loading(&retail.stock_host);
    retail.finish_load_stock();
    dom_states::expect_empty(&retail.stock_host, RETAIL_EMPTY);

    retail.branches = vec![Branch::new("b1", "B1", "Branch One"), Branch::new("b2", "B2", "Branch Two")];
    retail.current_branch = "b1".to_string();
    retail.stock = vec![
        StockRow {
            sku: "SKU-1".to_string(),
            product: "Tea".to_string(),
            branch_id: "b1".to_string(),
            branch_name: "Branch One".to_string(),
            available: 4,
            min: 2,
        },
        StockRow {
            sku: "SKU-2".to_string(),
            product: "Coffee".to_string(),
            branch_id: "b2".to_string(),
            branch_name: "Branch Two".to_string(),
            available: 1,
            min: 2,
        },
    ];
    retail.render_stock();
    assert_eq!(retail.stock[0].available, 4);
    assert_eq!(retail.stock[0].min, 2);
    assert_eq!(dom_states::blocks(&retail.stock_host).len(), 0);
    let rows = retail.stock_host.find_all_attr("data-retail-key");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].attr("data-retail-key"), Some("SKU-1"));

    retail.stock = vec![StockRow {
        sku: "SKU-2".to_string(),
        product: "Coffee".to_string(),
        branch_id: "b2".to_string(),
        branch_name: "Branch Two".to_string(),
        available: 1,
        min: 2,
    }];
    let before_filtered = retail.stock_calls;
    retail.render_stock();
    assert_eq!(
        dom_states::expect_filtered(&retail.stock_host, "No matching results"),
        "Clear filters"
    );
    assert!(retail.stock_host.find_class("retail-empty").is_none());
    retail.filter_branch("all");
    assert_eq!(retail.current_branch, "all");
    dom_states::expect_loading(&retail.stock_host);
    retail.finish_load_stock();
    dom_states::expect_empty(&retail.stock_host, RETAIL_EMPTY);
    assert_eq!(retail.stock_calls, before_filtered + 1);

    let before_denied = retail.stock_calls;
    retail.load_stock();
    retail.stock_denied = true;
    retail.render_stock();
    assert_eq!(dom_states::expect_denied(&retail.stock_host, DENIED_TEXT), "Try again");
    assert_eq!(retail.stock_calls, before_denied + 1);
    retail.stock_denied = false;
    retail.load_stock();
    retail.render_stock();
    assert_eq!(retail.stock_calls, before_denied + 2);

    retail.current_branch = "all".to_string();
    retail.branches = Vec::new();
    retail.pricing_host.push(Node::with_class("div", "retail-empty"));
    retail.render_pricing();
    dom_states::expect_empty(&retail.pricing_host, PRICING_EMPTY);
    let block = dom_states::single_block(&retail.pricing_host);
    assert_eq!(block.attr("aria-live"), Some("polite"));
    let Some(desc) = block.find_class("empty-state-message") else {
        assert!(false, "pricing description");
        return;
    };
    assert_eq!(desc.text.trim(), PRICING_DESC);
    assert!(retail.pricing_host.find_class("retail-empty").is_none());
    assert!(retail.pricing_host.find_tag("h3").is_empty());

    let mut branch = Branch::new("b1", "B1", "Branch One");
    branch.pricing_rules.push(PricingRule {
        name: "Downtown retail margin".to_string(),
        margin: 25,
        min_margin: 10,
        markup: 1.3,
    });
    retail.branches = vec![branch];
    retail.render_pricing();
    assert_eq!(retail.branches[0].pricing_rules[0].margin, 25);
    assert_eq!(retail.branches[0].pricing_rules[0].min_margin, 10);
    assert_eq!(retail.branches[0].pricing_rules[0].markup, 1.3);
    assert_eq!(dom_states::blocks(&retail.pricing_host).len(), 0);
    let cards = retail.pricing_host.find_all_class("retail-card");
    assert_eq!(cards.len(), 1);
    let Some(heading) = cards[0].find_tag("h4").into_iter().next() else {
        assert!(false, "pricing heading");
        return;
    };
    assert_eq!(heading.text.trim(), "Downtown retail margin");
}

#[test]
fn kyc_learn_and_fraud_fixtures_share_loading_empty_denied_and_retry() {
    let mut kyc = Kyc::new();
    kyc.load_verifications();
    dom_states::expect_loading(&kyc.grid);
    kyc.finish_empty_verifications();
    dom_states::expect_empty(&kyc.grid, KYC_EMPTY);
    kyc.render_verifications(1);
    assert_eq!(dom_states::blocks(&kyc.grid).len(), 0);
    assert_eq!(kyc.grid.find_all_class("kyc-card").len(), 1);
    kyc.render_verifications(0);
    dom_states::expect_empty(&kyc.grid, KYC_EMPTY);
    let before = kyc.verification_calls;
    kyc.denied_state();
    assert_eq!(dom_states::expect_denied(&kyc.grid, KYC_DENIED), "Try again");
    kyc.load_verifications();
    assert_eq!(kyc.verification_calls, before + 1);
    kyc.finish_empty_verifications();
    dom_states::expect_empty(&kyc.grid, KYC_EMPTY);
    kyc.load_signatures();
    dom_states::expect_loading(&kyc.signatures);
    kyc.finish_empty_signatures();
    dom_states::expect_empty(&kyc.signatures, "No documents awaiting signature");
    kyc.load_certificates();
    dom_states::expect_loading(&kyc.certificates);
    kyc.finish_empty_certificates();
    dom_states::expect_empty(&kyc.certificates, "No digital certificates found");

    let mut learn = Learn::new();
    learn.finish_initial();
    dom_states::expect_empty(&learn.courses, "No Courses Available");
    dom_states::expect_empty(&learn.certifications, "No Certifications");
    dom_states::expect_empty(&learn.badges, "No badges earned yet");
    learn.load_courses();
    dom_states::expect_loading(&learn.courses);
    learn.finish_courses(1);
    assert_eq!(dom_states::blocks(&learn.courses).len(), 0);
    assert_eq!(learn.courses.find_all_class("learn-app-card").len(), 1);
    let before_courses = learn.course_calls;
    learn.load_courses();
    learn.denied_courses();
    assert_eq!(
        dom_states::expect_denied(&learn.courses, "Learn content unavailable"),
        "Try again"
    );
    assert_eq!(learn.course_calls, before_courses + 1);
    learn.load_courses();
    learn.finish_empty_courses();
    dom_states::expect_empty(&learn.courses, "No Courses Available");
    assert_eq!(learn.course_calls, before_courses + 2);

    let mut fraud = Fraud::new();
    fraud.finish_initial_empty();
    dom_states::expect_empty(&fraud.transactions_host, "No transactions found");
    dom_states::expect_empty(&fraud.rules_host, "No rules configured");
    dom_states::expect_empty(&fraud.blocklist_host, "Blocklist is empty");
    dom_states::expect_empty(&fraud.reports_host, "No reports generated");
    dom_states::expect_empty(&fraud.queue_host, "No flagged transactions.");

    fraud.transactions = vec![
        Transaction { id: "t1".to_string(), status: "review".to_string(), amount: 10 },
        Transaction { id: "t2".to_string(), status: "approved".to_string(), amount: 20 },
    ];
    assert_eq!(fraud.transactions[0].amount, 10);
    let initial_transactions = fraud.transactions.clone();
    fraud.render_transactions(&initial_transactions);
    assert_eq!(fraud.transactions_host.find_tag("tr").len(), 2);
    fraud.apply_filter("blocked");
    assert_eq!(
        dom_states::expect_filtered(&fraud.transactions_host, "No matching results"),
        "Clear filters"
    );
    fraud.clear_filtered_action();
    assert_eq!(fraud.filter_value, "");
    assert_eq!(fraud.transactions_host.find_tag("tr").len(), 2);

    let before_denied = fraud.table_calls;
    fraud.load_transactions();
    fraud.denied_transactions();
    assert_eq!(
        dom_states::expect_denied(
            &fraud.transactions_host,
            "You do not have permission to view this fraud data."
        ),
        "Try again"
    );
    assert_eq!(fraud.table_calls, before_denied + 1);
    fraud.retry_transactions_loading();
    fraud.render_transactions(&[Transaction {
        id: "t1".to_string(),
        status: "review".to_string(),
        amount: 10,
    }]);
    assert_eq!(fraud.transactions_host.find_tag("tr").len(), 1);
    assert_eq!(fraud.table_calls, before_denied + 2);

    let before_error = fraud.event_calls;
    fraud.load_events_error();
    let block = dom_states::single_block(&fraud.queue_host);
    assert_eq!(block.attr("role"), Some("alert"));
    assert_eq!(
        dom_states::title_of(&fraud.queue_host),
        "Signals are unavailable. Flagged transactions could not be loaded."
    );
    assert!(block.find_attr("data-retry-events").is_some());
    assert_eq!(fraud.event_calls, before_error + 1);
    fraud.retry_events(&[
        FraudEvent {
            id: "ev1".to_string(),
            risk_score: Some(80),
            action_taken: Some("review".to_string()),
            triggered_rules: Vec::new(),
        },
        FraudEvent {
            id: "ev2".to_string(),
            risk_score: Some(60),
            action_taken: None,
            triggered_rules: vec!["Velocity".to_string()],
        },
        FraudEvent {
            id: "ev3".to_string(),
            risk_score: None,
            action_taken: Some("allow".to_string()),
            triggered_rules: Vec::new(),
        },
    ]);
    assert_eq!(fraud.queue_host.find_all_attr("data-event-id").len(), 2);
    assert_eq!(fraud.queue_count.text, "2 awaiting review");
    assert_eq!(fraud.event_calls, before_error + 2);
}
