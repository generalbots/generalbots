//! Executes reviewed suite regressions using the original shared UI harness.

mod fixtures;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod vibe_stop_dev_vm;
#[cfg(test)]
mod vibe_stop_dev_vm_cases;
#[cfg(test)]
mod vibe_stop_dev_vm_setup;

use self::fixtures::Fixtures;
use rquickjs::{CatchResultExt, Context, Ctx, Exception, Function, Persistent, Runtime};
use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;

const BOOTSTRAP: &str = include_str!("ui/shared-ui.js");
const HARNESS_PATH: &str = "/botcheck-suite/tests/shared_ui_harness.js";
const MAX_JOBS: usize = 10_000;

pub fn run(root: &Path, source: &str) -> Result<String, String> {
    let fixtures = Fixtures::new(root)?;
    let harness = fixtures.read(HARNESS_PATH)?;
    let runtime = Runtime::new().map_err(|error| error.to_string())?;
    runtime.set_memory_limit(64 * 1024 * 1024);
    runtime.set_max_stack_size(512 * 1024);

    // Record still-unhandled promise rejections after draining the job queue.
    let rejections = Rc::new(Cell::new(0_usize));
    let tracked = Rc::clone(&rejections);
    runtime.set_host_promise_rejection_tracker(Some(Box::new(move |_, _, _, handled| {
        let count = tracked.get();
        tracked.set(if handled {
            count.saturating_sub(1)
        } else {
            count.saturating_add(1)
        });
    })));

    let context = Context::full(&runtime).map_err(|error| error.to_string())?;
    let verdict = context.with(|ctx| {
        let bootstrap: Function = ctx.eval(BOOTSTRAP).catch(&ctx).map_err(|e| e.to_string())?;
        let read = Function::new(ctx.clone(), move |ctx: Ctx<'_>, path: String| {
            fixtures
                .read(&path)
                .map_err(|error| Exception::throw_message(&ctx, &error))
        })
        .catch(&ctx)
        .map_err(|e| e.to_string())?;
        let verdict: Function = bootstrap
            .call((harness.as_str(), source, read))
            .catch(&ctx)
            .map_err(|e| e.to_string())?;
        Ok::<_, String>(Persistent::save(&ctx, verdict))
    })?;

    for _ in 0..MAX_JOBS {
        match runtime.execute_pending_job() {
            Ok(true) => {}
            Ok(false) => {
                if rejections.get() != 0 {
                    return Err("unhandled promise rejection in shared UI case".to_owned());
                }
                return context.with(|ctx| {
                    verdict
                        .restore(&ctx)
                        .and_then(|function| function.call(()))
                        .catch(&ctx)
                        .map_err(|e| e.to_string())
                });
            }
            Err(error) => {
                return Err(error
                    .0
                    .with(|ctx| format!("shared UI promise job: {:?}", ctx.catch())));
            }
        }
    }
    Err("shared UI case exceeded the promise job limit".to_owned())
}
