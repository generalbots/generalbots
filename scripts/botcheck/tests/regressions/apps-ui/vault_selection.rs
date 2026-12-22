//! Late metadata, step-up and reveal results must belong to the current drawer.

use rquickjs::{Context, Runtime};

#[test]
fn review_plans_require_a_matching_account_and_omit_credential_labels() {
    let plans = include_str!("../../../../../botui/ui/suite/vault/modules/06_review_plan.js");
    let view = include_str!("../../../../../botui/ui/suite/vault/modules/07_review_plan_render.js");
    assert!(plans.contains("isolation.userIdOf(scope) !== String(session.user_id)"));
    assert!(plans.contains("key !== state().reviewOwner"));
    assert!(plans.contains("JSON.stringify([workspace, String(recordId), cycleId])"));
    assert!(!view.contains("label: row.label"));
    assert!(!view.contains("owner: row.owner"));
}

const STATE: &str = include_str!("../../../../../botui/ui/suite/vault/modules/01_state.js");
const EVENTS: &str = include_str!("../../../../../botui/ui/suite/vault/modules/03_events.js");
const SECRET: &str = include_str!("../../../../../botui/ui/suite/vault/modules/04_secret_access.js");

#[test]
fn changing_the_selection_invalidates_pending_reveals() -> Result<(), String> {
    let runtime = Runtime::new().map_err(|e| e.to_string())?;
    let context = Context::full(&runtime).map_err(|e| e.to_string())?;
    let run = |source: &str| -> Result<String, String> {
        let value = context
            .with(|ctx| ctx.eval::<String, _>(format!("{source}\n;String(result)")))
            .map_err(|e| e.to_string())?;
        while runtime.is_job_pending() {
            runtime.execute_pending_job().map_err(|e| e.to_string())?;
        }
        Ok(value)
    };
    run("let result = ''; const window = {}, document = {hidden: false};")?;
    run(STATE)?;
    run(EVENTS)?;
    run(SECRET)?;
    run(r#"
        const V = window.Vault, s = V.state;
        const item = {id:'a', can_reveal:true, secret_present:true};
        V.renderDrawer = V.renderHealth = V.renderList = V.notify = () => {};
        V.focusSelection = () => {};
        V.filterValues = () => ({});
        V.loadHealth = async () => ({});
        V.loadItems = () => new Promise(resolve => { metadata = resolve; });
        V.promptStepUp = async () => 'test';
        V.stepUp = () => new Promise(resolve => { grant = resolve; });
        V.reveal = () => new Promise(resolve => { reveals++; finish = resolve; });
        let metadata, grant, finish, reveals = 0;
        V.selectItem('a');
        V.revealItem(item);
    "#)?;
    run("V.selectItem('b'); V.selectItem('a'); grant({token:'expired'});")?;
    assert_eq!(run("result = [s.stepUp, reveals].join('|');")?, "|0");
    run("V.revealItem(item);")?;
    run("grant({token:'valid'});")?;
    assert_eq!(run("result = reveals;")?, "1");
    run("V.refresh(); const old = metadata; V.refresh(); metadata({items:[{id:'b'}]});")?;
    run("old({items:[item]}); finish({fields:{value:'test'}});")?;
    assert_eq!(
        run("result = [s.items[0].id,s.selectedId,s.revealed,s.loading].join('|');")?,
        "b|||false"
    );
    run("V.selectItem('a'); V.revealItem(item);")?;
    run("window.__GB_SESSION__ = {user_id:'another'}; grant({token:'expired'});")?;
    assert_eq!(run("result = [s.stepUp, reveals].join('|');")?, "|1");
    run("V.refresh(); V.state = V.emptyState(); metadata({items:[item]});")?;
    assert_eq!(run("result = V.state.items.length;")?, "0");
    run("const localStorage = {getItem: () => 'true'};")?;
    assert_eq!(run("result = V.isAdmin();")?, "false");
    run("window.__GB_SESSION__ = {is_authenticated:true,role:'owner'};")?;
    assert_eq!(run("result = V.isAdmin();")?, "true");
    Ok(())
}
