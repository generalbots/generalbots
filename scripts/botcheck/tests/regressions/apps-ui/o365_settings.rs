//! Exercise account and OneDrive settings with delayed replies in QuickJS.

use rquickjs::{Context, Runtime};

const APP: &str = include_str!("../../../../../botui/ui/suite/o365/o365.js");
const HARNESS: &str = r#"
const account = {}, badge = {style: {}}, lastSync = {}, sync = {}, disconnect = {};
const frequency = {options: [{value: "15"}, {value: "30"}]};
const nodes = {
    "settings-account": account, "settings-status": badge,
    "settings-sync": lastSync, "sync-onedrive": frequency
};
const document = {
    getElementById: id => nodes[id] || null,
    querySelector: selector => selector.includes("sync-now") ? sync :
        selector.includes("disconnect") ? disconnect : null,
    querySelectorAll: () => [],
    addEventListener() {}
};
const connected = {connected: true, account: "Work", last_sync: "2026-05-01T12:00:00Z"};
const services = {services: [{service: "onedrive", state: "connected", sync_minutes: 15}]};
let settings = {ok: true, data: connected}, serviceData = services;
const gbFormatDateTime = () => "Last week";
const GBModal = {confirm: (question, yes) => yes()};
const window = {GBAppKit: {
    apiCallDetailed: () => settings,
    apiCall(app, url) {
        if (url.endsWith("/services")) return serviceData;
        if (url.endsWith("/disconnect")) {
            settings = {ok: true, data: null};
            serviceData = {services: [{service: "onedrive", state: "not_connected"}]};
            return {connected: false};
        }
        return [];
    },
    showFeedback() {}
}};
let finishSettings, finishServices;
"#;

#[test]
fn disconnect_clears_account_and_ignores_delayed_refresh() -> Result<(), String> {
    let runtime = Runtime::new().map_err(|e| e.to_string())?;
    let context = Context::full(&runtime).map_err(|e| e.to_string())?;
    let run = |source: &str| -> Result<(), String> {
        context
            .with(|ctx| ctx.eval::<(), _>(source))
            .map_err(|e| e.to_string())?;
        while runtime.is_job_pending() {
            runtime.execute_pending_job().map_err(|e| e.to_string())?;
        }
        Ok(())
    };
    let snapshot = || {
        context
            .with(|ctx| {
                ctx.eval::<String, _>(
                    "[account.textContent,badge.style.display,disconnect.disabled,lastSync.textContent,
                      sync.disabled,frequency.disabled,frequency.value].join('|')",
                )
            })
            .map_err(|e| e.to_string())
    };
    run(HARNESS)?;
    run(APP)?;
    let active = "Work|inline-block|false|Last week|false|false|15";
    assert_eq!(snapshot()?, active);
    run("settings = {ok:false}; window._o365.loadAll()")?;
    assert_eq!(snapshot()?, active, "a network error is not a disconnect");
    run("settings = new Promise(resolve => { finishSettings = resolve; });
         serviceData = new Promise(resolve => { finishServices = resolve; });
         window._o365.loadAll();
         window._o365.disconnectAccount()")?;
    run("finishSettings({ok:true, data:connected}); finishServices(services)")?;
    assert_eq!(snapshot()?, "Not connected|none|true|Never|true|true|15");
    run("serviceData = {services:[{service:'onedrive', state:'error', sync_minutes:30}]};
         window._o365.loadAll()")?;
    assert!(snapshot()?.ends_with("|false|false|30"), "allow sync retries");
    Ok(())
}
