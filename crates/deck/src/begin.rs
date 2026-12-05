//! The deck's beginning, in the order the Python's `serve` (8536) has it: the deck made whole (`Deck()`: every part
//! loaded), the sessions looked at once (`DECK.collect()`: "the loop keeps trying; the page says what went wrong"),
//! then the loops (the threads started one after another), then the listener (`srv.serve_forever()`).
//!
//! Here the parts are plugins that load one after another, and the web side is the fifth of them: left to itself it
//! would let requests in while the parts above it are not there yet (their routes and actions unknown: "404" to a
//! page that only asked too early), and every loop would begin by itself, most of them before the sessions were ever
//! looked at. So the program loads the parts **held** (`held()`): a held part binds its port and makes itself ready,
//! but starts no loop and lets no request in until it hears `Begin`. The program sends `Begin` once every part is
//! loaded and `first_look` has had its look.
//!
//! A part loaded with no config (a test of one part by itself) begins at once; one loaded quietly (`part::quietly`,
//! for `sturnus check`) never begins.

use std::rc::Rc;
use std::sync::Arc;

use serde_json::{Value, json};
use sturnus_base::{py, tx};
use sturnus_kernel::{Context, Event, Inject, KernelError, LocalBoxFuture, Plugin};
use tokio::sync::watch;

use crate::api::{self, Sessions};

/// The deck is whole and its sessions have been looked at once: the loops begin and requests are let in.
pub struct Begin;

impl Event for Begin {
    type Reply = ();
}

/// The config the program gives each part of a deck it is about to run: `ctx.plugin(&plugin, begin::held())`.
pub fn held() -> Value {
    json!({"held": true})
}

/// Whether this plugin was loaded held: it waits for `Begin`.
pub fn is_held(ctx: &Context) -> bool {
    py::truthy(py::get(&ctx.fiber().config(), "held"))
}

/// What a loop or a listener waits on before it begins.
pub struct Begun(watch::Receiver<bool>);

impl Begun {
    /// Until it is time to begin: true. False when the plugin went before that (nothing is to begin).
    pub async fn wait(mut self) -> bool {
        self.0.wait_for(|begun| *begun).await.is_ok()
    }
}

/// For this plugin: when to begin. At once unless it was loaded held; then when `Begin` is heard.
pub fn begun(ctx: &Context) -> Result<Begun, KernelError> {
    let held = is_held(ctx);
    let (said, heard) = watch::channel(!held);
    if held {
        ctx.listen::<Begin>(move |_| {
            let _ = said.send(true);
        })?;
    }
    Ok(Begun(heard))
}

/// The first look at the sessions, before any loop begins: `try: DECK.collect()` / `except Exception as e:
/// DECK.note(tx(f'收集出错：{e!r}', f'Collecting failed: {e!r}'), False)`. A look that fails does not stop the deck.
pub fn first(sessions: &dyn Sessions) {
    if let Err(e) = sessions.collect() {
        let e = crate::util::repr_of(&e);
        sessions.note(
            tx(
                &format!("收集出错：{e}"),
                &format!("Collecting failed: {e}"),
            ),
            false,
        );
    }
}

struct FirstLook;

impl Plugin for FirstLook {
    fn name(&self) -> &str {
        "begin"
    }

    fn inject(&self) -> Inject {
        Inject::new([api::SESSIONS])
    }

    fn apply(&self, ctx: Context, _config: Value) -> LocalBoxFuture<anyhow::Result<()>> {
        Box::pin(async move {
            let sessions = (*ctx.get::<Arc<dyn Sessions>>(api::SESSIONS)?).clone();
            // (a look reads the machine's processes and terminals: on a worker thread, as the loop's own are)
            if let Err(e) = tokio::task::spawn_blocking(move || first(&*sessions)).await {
                // (a look that panicked: said in the log; the loop keeps trying)
                tracing::error!("the first look at the sessions: {e}");
            }
            Ok(())
        })
    }
}

/// The first look as a plugin, loaded after the parts and waited for: then `Begin` is sent.
pub fn first_look() -> Rc<dyn Plugin> {
    Rc::new(FirstLook)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::time::Duration;

    use sturnus_kernel::plugin_fn;

    use super::*;

    fn runtime() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_time()
            .build()
            .unwrap()
    }

    /// A plugin with one loop that counts its passes.
    fn looper(passes: Arc<AtomicU32>) -> Rc<dyn Plugin> {
        plugin_fn("looper", Inject::default(), move |ctx, _| {
            let passes = passes.clone();
            crate::part::looping(ctx, "test", move || {
                passes.fetch_add(1, Ordering::SeqCst);
                0.01
            })?;
            Ok(())
        })
    }

    #[test]
    fn a_held_part_starts_no_loop_until_begin_is_heard() {
        let passes = Arc::new(AtomicU32::new(0));
        let seen = passes.clone();
        runtime().block_on(sturnus_kernel::run(|root| async move {
            let fiber = root.plugin(&looper(passes), held()).unwrap();
            fiber.settled().await.unwrap();
            tokio::time::sleep(Duration::from_millis(300)).await;
            assert_eq!(seen.load(Ordering::SeqCst), 0, "a pass before Begin");
            root.emit(&Begin).unwrap();
            tokio::time::sleep(Duration::from_millis(300)).await;
            assert!(seen.load(Ordering::SeqCst) >= 2, "no pass after Begin");
            // (heard twice: still one loop)
            root.emit(&Begin).unwrap();
            fiber.dispose().await;
            tokio::time::sleep(Duration::from_millis(100)).await;
            let at_end = seen.load(Ordering::SeqCst);
            tokio::time::sleep(Duration::from_millis(200)).await;
            assert_eq!(seen.load(Ordering::SeqCst), at_end);
        }));
    }

    #[test]
    fn a_part_loaded_by_itself_begins_at_once_and_a_quiet_one_never() {
        let (alone, quiet) = (Arc::new(AtomicU32::new(0)), Arc::new(AtomicU32::new(0)));
        let (a, q) = (alone.clone(), quiet.clone());
        runtime().block_on(sturnus_kernel::run(|root| async move {
            let one = root.plugin(&looper(alone), Value::Null).unwrap();
            let two = root.plugin(&looper(quiet), crate::part::quietly()).unwrap();
            one.settled().await.unwrap();
            two.settled().await.unwrap();
            tokio::time::sleep(Duration::from_millis(300)).await;
            root.emit(&Begin).unwrap();
            tokio::time::sleep(Duration::from_millis(200)).await;
            assert!(a.load(Ordering::SeqCst) >= 2);
            assert_eq!(q.load(Ordering::SeqCst), 0);
        }));
    }

    #[test]
    fn a_held_part_that_goes_before_begin_begins_nothing() {
        let passes = Arc::new(AtomicU32::new(0));
        let seen = passes.clone();
        runtime().block_on(sturnus_kernel::run(|root| async move {
            let fiber = root.plugin(&looper(passes), held()).unwrap();
            fiber.settled().await.unwrap();
            fiber.dispose().await;
            root.emit(&Begin).unwrap();
            tokio::time::sleep(Duration::from_millis(300)).await;
            assert_eq!(seen.load(Ordering::SeqCst), 0);
        }));
    }
}
