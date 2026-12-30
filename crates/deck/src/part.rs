//! What every part's plugin does the same way: routes and actions that go when the plugin goes, and loops as the
//! Python's threads are (`threading.Thread(target=self.x_loop, daemon=True)`).

use std::sync::Arc;
use std::time::Duration;

use sturnus_base::py;
use sturnus_kernel::{Context, KernelError};

use crate::web::{Action, Counter, Route, Web};

/// The config a part's plugin is given when the program wants the deck made and not run (`sturnus check`: the
/// Python's `Deck()` with no `serve()` around it): `ctx.plugin(&plugin, part::quietly())`.
pub fn quietly() -> serde_json::Value {
    serde_json::json!({"quiet": true})
}

/// Whether this plugin was loaded quietly: its services, routes and actions are there to be asked, but no loop of
/// its begins and nothing is listened on.
pub fn quiet(ctx: &Context) -> bool {
    py::truthy(py::get(&ctx.fiber().config(), "quiet"))
}

/// A route of this plugin's, for the paths that begin with PREFIX (`Web::route`): taken off when the plugin unloads.
pub fn route(
    ctx: &Context,
    web: &Arc<Web>,
    order: u32,
    method: &'static str,
    prefix: &str,
    route: Route,
) -> Result<(), KernelError> {
    let (web, id) = (web.clone(), web.route(order, method, prefix, route));
    ctx.defer(move || web.remove(id)).map(|_| ())
}

/// A route of this plugin's for one path exactly (`Web::route_exact`): taken off when the plugin unloads.
pub fn route_exact(
    ctx: &Context,
    web: &Arc<Web>,
    order: u32,
    method: &'static str,
    path: &str,
    route: Route,
) -> Result<(), KernelError> {
    let (web, id) = (web.clone(), web.route_exact(order, method, path, route));
    ctx.defer(move || web.remove(id)).map(|_| ())
}

/// An action of this plugin's (`POST /api/<what>`): taken off when the plugin unloads.
pub fn action(
    ctx: &Context,
    web: &Arc<Web>,
    what: &str,
    action: Action,
) -> Result<(), KernelError> {
    let (web, id) = (web.clone(), web.action(what, action));
    ctx.defer(move || web.remove(id)).map(|_| ())
}

/// A counter of this plugin's of what is used (`Web::counter`): taken off when the plugin unloads.
pub fn counter(ctx: &Context, web: &Arc<Web>, counter: Counter) -> Result<(), KernelError> {
    let (web, id) = (web.clone(), web.counter(counter));
    ctx.defer(move || web.remove(id)).map(|_| ())
}

/// A loop of the Python's: STEP on a worker thread, then as many seconds of rest as it gives back, and so on until
/// the plugin unloads (a step under way is let finish; none begins after). A step that panics is said in the log and
/// the loop goes on after two seconds: one bad pass does not end it, as the Python's loops catch what a pass raises.
/// In a plugin loaded quietly (`quiet`) no loop begins; in one loaded held (`begin::held`) the first pass waits for
/// the deck to be whole (`begin::Begin`), as the Python starts its threads after its first look at the sessions.
pub fn looping(
    ctx: &Context,
    name: &'static str,
    step: impl Fn() -> f64 + Send + Sync + 'static,
) -> Result<(), KernelError> {
    if quiet(ctx) {
        return Ok(());
    }
    let step = Arc::new(step);
    let begun = crate::begin::begun(ctx)?;
    ctx.spawn(async move {
        if !begun.wait().await {
            return;
        }
        loop {
            let step = step.clone();
            let pass = move || {
                let _at = sturnus_base::pace::on(format!("loop {name}"));
                step()
            };
            let rest = match tokio::task::spawn_blocking(pass).await {
                Ok(rest) => rest,
                Err(e) if e.is_panic() => {
                    tracing::error!("the loop {name}: a pass panicked");
                    2.0
                }
                Err(_) => return, // (the runtime is shutting down)
            };
            tokio::time::sleep(Duration::try_from_secs_f64(rest).unwrap_or(Duration::ZERO)).await;
        }
    })
    .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    use serde_json::Value;
    use sturnus_kernel::{Inject, plugin_fn};

    #[test]
    fn a_loop_goes_on_past_a_bad_pass_and_ends_with_its_plugin() {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_time()
            .build()
            .unwrap();
        let passes = Arc::new(AtomicU32::new(0));
        let seen = passes.clone();
        rt.block_on(sturnus_kernel::run(|root| async move {
            let plugin = plugin_fn("looper", Inject::default(), move |ctx, _| {
                let passes = passes.clone();
                looping(ctx, "test", move || {
                    if passes.fetch_add(1, Ordering::SeqCst) == 1 {
                        panic!("a bad pass");
                    }
                    0.01
                })?;
                Ok(())
            });
            let fiber = root.plugin(&plugin, Value::Null).unwrap();
            fiber.settled().await.unwrap();
            // (the second pass panics: two seconds later the loop goes on)
            tokio::time::sleep(Duration::from_millis(2600)).await;
            let so_far = seen.load(Ordering::SeqCst);
            assert!(
                so_far >= 3,
                "{so_far} passes: the loop ended at the bad one"
            );
            fiber.dispose().await;
            tokio::time::sleep(Duration::from_millis(100)).await;
            let at_end = seen.load(Ordering::SeqCst);
            tokio::time::sleep(Duration::from_millis(300)).await;
            assert_eq!(
                seen.load(Ordering::SeqCst),
                at_end,
                "the loop went on after its plugin"
            );
        }));
    }
}
