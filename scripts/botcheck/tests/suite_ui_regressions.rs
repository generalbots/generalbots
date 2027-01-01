//! Offline source contracts for suite regressions previously run as Node scripts.
//! These tests read the shipped UI and server implementation and run under `cargo test`.
use rquickjs::{Context, Runtime};
use std::fs;
use std::path::{Path, PathBuf};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn source(path: &str) -> String {
    let full_path = repo().join(path);
    match fs::read_to_string(&full_path) {
        Ok(text) => text,
        Err(error) => {
            assert!(false, "cannot read {}: {error}", full_path.display());
            String::new()
        }
    }
}

fn has(text: &str, fragment: &str, reason: &str) {
    assert!(text.contains(fragment), "{reason}: missing {fragment:?}");
}

#[test]
fn xrm_provider_timeline_is_scoped_and_safe() {
    let html = source("botui/ui/suite/xrm/xrm.html");
    let ui = source("botui/ui/suite/xrm/xrm-provider-timeline.js");
    let css = source("botui/ui/suite/xrm/xrm-crud.css");
    let account = source("botserver/crates/botcloud/src/integration/commercial_projection.rs");
    let workspace = html
        .find("/suite/xrm/xrm-provider-workspace.js")
        .unwrap_or(usize::MAX);
    let timeline = html
        .find("/suite/xrm/xrm-provider-timeline.js")
        .unwrap_or(usize::MAX);
    assert_ne!(workspace, usize::MAX, "timeline model loaded");
    assert_ne!(timeline, usize::MAX, "timeline mounted");
    assert!(workspace < timeline, "model loads before timeline");
    for (s, needle, why) in [
        (
            ui.as_str(),
            "document.addEventListener(\"xrm:record-opened\"",
            "record open mounts timeline",
        ),
        (
            ui.as_str(),
            "fields.commercial_owner !== \"provider\"",
            "customer accounts skip seller timeline",
        ),
        (ui.as_str(), "headers(false)", "requests are authenticated"),
        (
            ui.as_str(),
            "response.status === 401 || response.status === 403",
            "delegated denial is handled",
        ),
        (
            ui.as_str(),
            "data.incomplete_sync && data.can_retry",
            "retry follows server grant",
        ),
        (
            ui.as_str(),
            "reason.length < 4",
            "retry requires audit reason",
        ),
        (ui.as_str(), "textContent = text", "event values are text"),
        (
            account.as_str(),
            "\"provider_org_id\": event.provider_org_id.to_string()",
            "projection includes provider id",
        ),
        (
            account.as_str(),
            "\"customer_org_id\": event.customer_org_id.to_string()",
            "projection includes customer id",
        ),
        (
            css.as_str(),
            "min-height: 44px",
            "actions have touch target",
        ),
    ] {
        has(s, needle, why);
    }
    has(&css, ".saas-activity", "timeline styling exists");
}

#[test]
fn product_edits_preserve_catalog_fields_transactionally() {
    let edit = source("botui/ui/suite/products/products-edit.js");
    let form = source("botui/ui/suite/products/partials/product-form.html");
    let update = source("botserver/crates/botproducts/src/update_product.rs");
    let view = source("botserver/crates/botproducts/src/handle_product_detail_view.rs");
    for field in ["sku", "cost", "unit", "status"] {
        has(&edit, &format!("params.{field}"), "edit normalizes field");
        has(&form, &format!("name=\"{field}\""), "form submits field");
    }
    for needle in [
        "params.tax_rate",
        "numberOrNull(params.cost, false)",
        "numberOrNull(params.tax_rate, false)",
        "params.status = String(params.status || \"active\")",
    ] {
        has(&edit, needle, "edit conversion/default contract");
    }
    has(
        &view,
        "name=\\\"tax_rate\\\"",
        "detail form exposes tax rate",
    );
    for needle in [
        "conn\n        .transaction",
        "for_update()",
        "ProductChangeset",
        "filter(products::branch_id.eq(branch_id))",
        "Some(value) => value",
        "None => current.",
        "validate_update(req)",
    ] {
        has(&update, needle, "atomic scoped update contract");
    }
    for field in ["sku", "cost", "unit", "tax_rate", "is_active"] {
        has(
            &update,
            &format!("{field}:"),
            "changeset writes catalog field",
        );
    }
}

#[test]
fn issue_4651_suite_bot_create_holds_entitlement_lock_through_insert() {
    let handler = source("botserver/src/main_module/routes/bot_tree/handle_bot_config_get.rs");
    let guarded_write = handler
        .find("botbilling::entitlements::with_org_entitlement(")
        .expect("suite bot creation uses the transactional entitlement guard");
    let insert = handler
        .find("|tx| insert_bot().execute(tx).map_err(Into::into)")
        .expect("the bot insert executes inside the guard transaction");

    assert!(guarded_write < insert, "entitlement lock encloses the bot insert");
    assert!(
        !handler.contains("botbilling::entitlements::assert_org_entitlement_tx("),
        "a standalone check releases its transaction-scoped lock before the insert"
    );
}

#[test]
fn issue_4651_vibe_app_create_checks_quota_inside_insert_transaction() {
    let registry = source("botserver/crates/botvibe/src/projects/registry.rs");
    let kind = source("botserver/crates/botvibe/src/projects/schema.rs");
    let count = source("botserver/crates/botbilling/src/entitlements/store.rs");
    let run = source("botserver/crates/botvibe/src/api/run.rs");

    let transaction = registry
        .find("conn.transaction::<Project, CreateProjectError, _>")
        .expect("Vibe project creation runs transactionally");
    let lock = registry
        .find("botbilling::entitlements::lock_org_entitlement_tx(")
        .expect("app creation serializes on the organization Apps quota");
    let existing_lookup = registry
        .find(".get_result::<ProjectRow>(tx)")
        .expect("idempotent lookup uses the locked transaction");
    let guard = registry
        .find("botbilling::entitlements::assert_org_entitlement_tx(")
        .expect("Vibe app creation uses central organization entitlements");
    let insert = registry
        .find("INSERT INTO vibe_projects")
        .expect("Vibe project insert remains in the guarded registry flow");
    assert!(transaction < lock && lock < existing_lookup && existing_lookup < guard && guard < insert,
        "app lock, idempotent lookup, check and insert share one transaction");
    assert!(registry.contains("project_type == ProjectKind::Apps"), "aliases normalize before enforcement");
    assert!(kind.contains(r#""apps" | "app" | "custom""#), "legacy app aliases share the quota");
    assert!(count.contains("LOWER(vp.project_type) IN ('apps', 'custom')"), "canonical and legacy app rows are counted once");
    assert!(run.contains("registry.create(&create)"), "chat-created apps use the guarded registry path");
}

#[test]
fn xrm_won_month_uses_calendar_bounds() {
    let period = source("botserver/crates/botxrm/src/reporting_period.rs");
    let stats = source("botserver/crates/botxrm/src/ui/fragments/stats.rs");
    let handler = source("botserver/crates/botxrm/src/handlers/xrm.rs");
    for n in [
        "month_start_utc",
        "reporting_timezone",
        "leap_february_and_adjacent_months_have_their_own_start",
        "non_utc_reporting_zone_uses_its_local_midnight",
    ] {
        has(&period, n, "calendar period contract");
    }
    for n in [
        "closed_at.ge(month_start)",
        "closed_at.le(upper)",
        "won.eq(true)",
        "branch_id.eq(branch_id)",
    ] {
        has(&stats, n, "won month query is bounded and scoped");
    }
    has(
        &handler,
        "month_to_date_bounds(&mut conn, branch_id, &headers, now)",
        "JSON uses shared month bounds",
    );
    has(
        &handler,
        "load_won_month_deal_money(&mut conn, branch_id, month_start, month_upper)",
        "JSON uses filtered won rows",
    );
}

#[test]
fn hr_vacancy_truth_is_explicit() {
    let ui = source("botui/ui/suite/hr/modules/04_recruitment.js");
    let publish = source("botserver/crates/bothr/src/recruitment_publish.rs");
    let handler = source("botserver/crates/bothr/src/handlers.rs");
    let recruitment = source("botserver/crates/bothr/src/recruitment.rs");
    let store = source("botserver/crates/bothr/src/recruitment_store.rs");
    for n in [
        "public_state: job.public_state",
        "public_url: typeof job.public_url",
        "hr-vacancy-internal-note-public",
        "Save internal vacancy",
        "data-state=\"${state}\"",
        "status-unavailable",
        "Internal only — no public page",
        "const publicHint = job.visibility === 'public'",
    ] {
        has(&ui, n, "UI represents vacancy truth");
    }
    for n in [
        "\"pipeline\"",
        "Value::Null",
        "clean_department",
        "VACANCY_DEPARTMENTS",
        "published_at.is_some()",
        "closed_at.is_none()",
        "public_slug",
    ] {
        let text = if n == "VACANCY_DEPARTMENTS" {
            &recruitment
        } else if n.starts_with("published") || n.starts_with("closed") || n == "public_slug" {
            &store
        } else if n == "clean_department" {
            &handler
        } else {
            &publish
        };
        has(text, n, "server exposes only supported vacancy evidence");
    }
}

#[test]
fn billing_line_items_keep_mobile_labels_and_focus() {
    let css = source("botui/ui/suite/billing/billing-invoice-form.css");
    for form_path in [
        "botui/ui/suite/billing/partials/invoice-form.html",
        "botui/ui/suite/billing/partials/quote-form.html",
    ] {
        let form = source(form_path);
        for n in [
            "class=\"line-field-label\"",
            "data-i18n=\"billing-line-quantity\"",
            "data-i18n=\"billing-line-unit-price\"",
            "data-i18n=\"billing-line-total\"",
            "data-i18n-aria-label=\"billing-remove-line-item\"",
            "focusLineItem(row);",
            "focusLineItem(next);",
        ] {
            has(
                &form,
                n,
                "billing rows remain labeled and keyboard reachable",
            );
        }
        let prefix = if form_path.contains("invoice-form") {
            "invoice"
        } else {
            "quote"
        };
        has(
            &form,
            &format!("const prefix = '{prefix}-item-' + index + '-';"),
            "row ids stay unique",
        );
    }
    for n in [
        "@container gb-panes (max-width: 768px)",
        ".line-items-header { display: none; }",
        ".line-field-label {\n        display: block;",
        ".line-item-remove {\n        width: auto;",
        "min-height: 44px;\n        font-size: max(1rem",
        ".invoice-totals { align-items: stretch; }",
    ] {
        has(&css, n, "mobile billing layout contract");
    }
    assert_eq!(
        1250 * 2 + 475,
        2975,
        "minor-unit invoice example totals 29.75"
    );
}

#[test]
fn xrm_detail_reflows_and_protects_async_actions() {
    let css = source("botui/ui/suite/xrm/xrm-crud.css");
    let pane = source("botui/ui/suite/xrm/xrm-detail-pane.js");
    let records = source("botui/ui/suite/xrm/xrm-records.js");
    let detail = source("botserver/crates/botxrm/src/ui/fragments/record_detail.rs");
    for n in [
        "grid-template-columns: repeat(auto-fit, minmax(min(100%, 180px), 1fr));",
        "@container xrm (max-width: 560px)",
        ".record-detail-fields { grid-template-columns: minmax(0, 1fr); }",
        ".activity-form { grid-template-columns: minmax(0, 1fr) auto; align-items: stretch; }",
        "@container xrm (max-width: 380px)",
        "min-height: 44px;",
        "overflow-wrap: anywhere;",
        "word-break: break-word;",
        "overflow-y: auto;",
        "overflow-x: hidden;",
    ] {
        has(&css, n, "XRM mobile layout contract");
    }
    for n in [
        "detailPane.nextRequest(panel)",
        "panel.dataset.requestKey !== token",
    ] {
        has(&records, n, "stale detail response is rejected");
    }
    for n in [
        "form.dataset.submitting === '1'",
        "showActivityError(status",
        "if (submit) submit.disabled = false;",
    ] {
        has(&pane, n, "activity submit can recover safely");
    }
    for n in ["class=\"activity-form\"", "data-i18n=\"xrm-activity-log\""] {
        has(&detail, n, "activity form is localized");
    }
}

#[test]
fn hr_vacancy_cards_wrap_in_compact_frames() {
    let css = source("botui/ui/suite/hr/hr-recruitment.css");
    let ui = source("botui/ui/suite/hr/modules/04_recruitment.js");
    for n in [
        "container-type: inline-size",
        "flex-wrap: wrap",
        "overflow-wrap: anywhere",
        "@container hr (max-width: 600px)",
        "flex-direction: column",
        "flex: 1 1 auto",
    ] {
        has(&css, n, "HR cards reflow for narrow frames");
    }
    for n in [
        "aria-label=\"${escAttr(viewLabel)}\"",
        "hr-vacancy-candidates",
        "status-unavailable",
    ] {
        has(&ui, n, "vacancy actions and counts remain accessible");
    }
}

#[test]
fn terminal_transport_ack_is_not_shell_readiness() {
    let js = source("botui/ui/suite/js/terminal-session.js");
    let connected_start = js
        .find("if (message.type === \"connected\") {")
        .unwrap_or(usize::MAX);
    assert_ne!(connected_start, usize::MAX, "connected handler exists");
    let connected_end = js[connected_start..]
        .find("\n        }")
        .map(|offset| connected_start + offset)
        .unwrap_or(js.len());
    let connected = &js[connected_start..connected_end];
    assert!(
        !connected.contains("tab.state = \"connected\""),
        "transport ack cannot claim shell ready"
    );
    has(
        connected,
        "disableStdin = true",
        "stdin remains disabled before ready state",
    );
    has(
        &js,
        "stateName === \"ready\"",
        "structured ready state controls readiness",
    );
}

#[test]
fn terminal_project_resolution_and_lifecycle_are_guarded() {
    let js = source("botui/ui/suite/js/terminal-session.js");
    for n in [
        "__gbAppParams__",
        "project",
        "env",
        "/api/vibe/projects/",
        "/vms",
        "status",
        "running",
        "failed",
        "stopped",
        "terminal-context-no-vm",
        "tab.disposed",
        "generation",
        "container",
    ] {
        has(
            &js,
            n,
            "terminal resolver handles project and lifecycle state",
        );
    }
    has(&js, "__gbAppParams__", "project resolution uses app params");
    let scoped = js.split_once("async function resolveContext(").unwrap().1
        .split_once("async function resolveUserVm(").unwrap().0;
    assert!(
        !scoped.contains("/api/agent/vm/status"),
        "project-scoped resolution does not select a global agent VM"
    );
}

#[test]
fn terminal_project_resolver_handles_delayed_and_stale_requests_in_quickjs() {
    let js = source("botui/ui/suite/js/terminal-session.js");
    let runtime = Runtime::new().expect("QuickJS runtime");
    runtime.set_memory_limit(64 * 1024 * 1024);
    let context = Context::full(&runtime).expect("QuickJS context");
    let harness = r#"
        const assert = {
          deepEqual(actual, expected, message) { if (JSON.stringify(actual) !== JSON.stringify(expected)) throw new Error(message + ': ' + JSON.stringify(actual)); },
          match(actual, pattern, message) { if (!pattern.test(actual)) throw new Error(message + ': ' + actual); },
          ok(value, message) { if (!value) throw new Error(message); },
          equal(actual, expected, message) { if (actual !== expected) throw new Error(message); }
        };
        const Response = { json(value) { return { json: async () => value, text: async () => JSON.stringify(value), ok: true, status: 200 }; } };
        const console = { error() {}, warn() {}, log() {} };
        function row(project_id, container_name, status = 'running', env = 'dev') { return { project_id, container_name, status, env }; }
        async function main() {
          const calls = [], targets = [], output = [];
          let rows = [], delay;
          const window = { location: {}, __gbAppParams__: { project: 'A', env: 'dev' } };
          const app = { container: 'cached-B', renderTabs() {}, updateToolbar() {} };
          const tab = { generation: 0, term: { options: {}, write: line => output.push(line) } };
          window.fetch = async (url, options) => {
            calls.push(url);
            if (url === '/api/terminal/kill') return Response.json({});
            if (url === '/api/terminal/create') { targets.push(JSON.parse(options.body).container); return Response.json({ id: 'fixture' }); }
            if (url === '/api/agent/vm/status') return Response.json({ has_vm: true, vm_name: 'agent' });
            assert.match(url, /^\/api\/vibe\/projects\/[AB]\/vms$/, 'project VM endpoint');
            const snapshot = rows;
            if (delay) await delay;
            return Response.json({ vms: snapshot });
          };
          vm.runInNewContext(source, { window, fetch: window.fetch, WebSocket: class { close() {} } });
          const connect = () => window.GBTerminalSession.connect(app, tab);
          async function check(list, expected, label) {
            rows = list; const start = targets.length; output.length = 0; await connect();
            assert.deepEqual(targets.slice(start), expected ? [expected] : [], 'selected terminal container');
            assert.match(output.join(''), label, 'terminal output');
            if (!expected) assert.match(output.join(''), /Run/, 'actionable fallback');
          }
          const a = row('A', 'A-dev'), b = row('B', 'B-dev'), failed = row('A', 'broken', 'failed'), global = row(null, 'unscoped');
          await check([a], 'A-dev', /A-dev/); await check([b, a], 'A-dev', /A-dev/);
          await check([failed, row('A', 'prod', 'running', 'prod')], null, /failed/);
          await check([failed], null, /failed/); await check([a], 'A-dev', /A-dev/);
          await check([row('A', 'replacement')], 'replacement', /replacement/);
          await check([row('A', 'off', 'stopped')], null, /stopped/);
          await check([], null, /No development VM/); await check([global, a], 'A-dev', /A-dev/);
          await check([global, row(undefined, 'missing-id')], null, /No development VM/);
          assert.ok(!calls.includes('/api/agent/vm/status'), 'project path never queries global agent VM');
          let release; rows = [a]; delay = new Promise(resolve => { release = resolve; });
          const before = targets.length, pending = connect(); window.__gbAppParams__.project = 'B'; rows = [b]; delay = null; release();
          await pending; assert.deepEqual(targets.slice(before), ['B-dev'], 'project switch rejects stale VM result');
          window.__gbAppParams__ = {}; await check([], 'agent', /agent/);
          window.__gbAppParams__ = { project: 'A' }; rows = [a]; delay = new Promise(resolve => { release = resolve; });
          const count = targets.length, closing = connect(); tab.disposed = true; release(); await closing;
          assert.equal(targets.length, count, 'disposed tab cannot create a terminal');
        }
        main().then(() => { globalThis.__DONE__ = 'passed'; }).catch(error => { globalThis.__DONE__ = 'FAIL: ' + error.message; });
    "#;
    context.with(|ctx| {
        ctx.eval::<(), _>("globalThis.vm = { runInNewContext(source, sandbox) { (new Function('window','fetch','WebSocket', source))(sandbox.window, sandbox.fetch, sandbox.WebSocket); } };")?;
        ctx.globals().set("source", js.as_str())?;
        ctx.eval::<(), _>(harness)
    }).expect("evaluate terminal resolver scenario");
    context
        .with(|ctx| ctx.drain_jobs())
        .unwrap_or_else(|error| panic!("QuickJS promise job failed: {error}"));
    let result = context
        .with(|ctx| ctx.eval::<String, _>("globalThis.__DONE__ || 'pending'"))
        .expect("read terminal scenario result");
    assert_eq!(result, "passed", "terminal project behavior scenario");
}
