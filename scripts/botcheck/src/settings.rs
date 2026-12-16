mod inputs;

use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};

use rquickjs::{Array, Context, Ctx, Function, Object, Persistent, Runtime};

use self::inputs::{Inputs, MODULES, TEST};

const MEMORY_LIMIT: usize = 32 * 1024 * 1024;
const TIME_LIMIT: Duration = Duration::from_secs(5);
const MAX_JOBS: usize = 10_000;
const MAX_IMMEDIATES: usize = 256;
const SHIM: &str = include_str!("settings/node_shim.js");

pub fn run(root: &Path) -> Result<String, String> {
    execute(&Inputs::load(root)?)
}

fn execute(inputs: &Inputs) -> Result<String, String> {
    let runtime = Runtime::new().map_err(js_error("could not create the Settings runtime"))?;
    runtime.set_memory_limit(MEMORY_LIMIT);
    let deadline = Instant::now() + TIME_LIMIT;
    runtime.set_interrupt_handler(Some(Box::new(move || Instant::now() >= deadline)));

    // QuickJS notifies once on an unhandled rejection and again if a handler is attached.
    let rejections = Rc::new(Cell::new(0_i64));
    let outstanding = Rc::clone(&rejections);
    runtime.set_host_promise_rejection_tracker(Some(Box::new(move |_, _, _, handled| {
        outstanding.set(outstanding.get() + if handled { -1 } else { 1 });
    })));

    let context =
        Context::full(&runtime).map_err(js_error("could not create the Settings context"))?;
    let session = context.with(|ctx| start(&ctx, inputs))?;

    // An immediate callback runs only after all Promise jobs from the preceding turn.
    let mut jobs = 0;
    for _ in 0..MAX_IMMEDIATES {
        while runtime.is_job_pending() {
            if jobs >= MAX_JOBS || Instant::now() >= deadline {
                return Err("Settings did not settle within its Promise job budget".into());
            }
            runtime
                .execute_pending_job()
                .map_err(|_| "Settings raised an exception in a Promise job".to_owned())?;
            jobs += 1;
        }
        let ran_immediate = context.with(|ctx| -> rquickjs::Result<bool> {
            let step: Function = session.clone().restore(&ctx)?.get("step")?;
            step.call(())
        });
        if !ran_immediate.map_err(js_error("Settings raised an exception in an immediate job"))? {
            if rejections.get() != 0 {
                return Err("Settings left an unhandled Promise rejection".into());
            }
            return context.with(|ctx| finish(&ctx, session));
        }
    }
    Err("Settings exceeded its deferred callback budget".into())
}

fn start(ctx: &Ctx<'_>, inputs: &Inputs) -> Result<Persistent<Object<'static>>, String> {
    let files = Object::new(ctx.clone()).map_err(js_error("could not allocate Settings inputs"))?;
    for (name, contents) in &inputs.files {
        files
            .set(name.as_str(), contents.as_str())
            .map_err(js_error("could not load a Settings input"))?;
    }
    let filenames =
        Array::new(ctx.clone()).map_err(js_error("could not allocate Settings filenames"))?;
    for (index, name) in inputs.settings_names.iter().enumerate() {
        filenames
            .set(index, name.as_str())
            .map_err(js_error("could not load a Settings filename"))?;
    }

    // Compile only the two shipped scripts selected by the Node test. Their stub
    // browser bindings are local parameters, with no access to the Node adapters.
    let modules =
        Object::new(ctx.clone()).map_err(js_error("could not allocate Settings modules"))?;
    for name in MODULES {
        let source = inputs.source(name)?;
        let wrapper = format!(
            "(function (window, document, localStorage, sessionStorage, fetch, URL, \
             Promise, JSON, Error, String, Number, Math, console) {{\n{source}\n}})"
        );
        let module: Function = ctx
            .eval(wrapper)
            .map_err(js_error("could not compile a shipped Settings module"))?;
        modules
            .set(name, module)
            .map_err(js_error("could not register a shipped Settings module"))?;
    }
    let test = inputs.source(TEST)?;
    let test: Function = ctx
        .eval(format!(
            "(function (require, __filename, __dirname, console, process, setImmediate, URL) \
             {{\n{test}\n}})"
        ))
        .map_err(js_error("could not compile the Settings webtest"))?;
    let shim: Function = ctx
        .eval(SHIM)
        .map_err(js_error("could not compile the Settings test adapters"))?;
    let session: Object = shim
        .call((files, filenames, modules, TEST, test))
        .map_err(js_error("Settings crashed while starting the webtest"))?;
    Ok(Persistent::save(ctx, session))
}

fn finish(ctx: &Ctx<'_>, session: Persistent<Object<'static>>) -> Result<String, String> {
    let result = || -> rquickjs::Result<(bool, bool, u32, u32)> {
        let report: Function = session.restore(ctx)?.get("report")?;
        let result: Object = report.call(())?;
        Ok((
            result.get("crashed")?,
            result.get("complete")?,
            result.get("passed")?,
            result.get("failed")?,
        ))
    };
    let (crashed, complete, passed, failed) =
        result().map_err(js_error("could not read the Settings result"))?;
    if crashed {
        return Err("Settings webtest crashed".into());
    }
    if !complete {
        return Err("Settings webtest did not report completion".into());
    }
    let total = passed + failed;
    if total == 0 {
        return Err("Settings webtest ran no assertions".into());
    }
    if failed > 0 {
        return Err(format!(
            "Settings model/key webtest: {failed} of {total} assertions failed"
        ));
    }
    Ok(format!(
        "Settings model/key webtest: {passed} assertions passed"
    ))
}

// The Node test's diagnostics may contain request bodies and key values.
fn js_error(message: &'static str) -> impl FnOnce(rquickjs::Error) -> String {
    move |_| message.to_owned()
}

#[cfg(test)]
mod tests;
