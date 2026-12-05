//! What the tests share: a kernel on this thread with the clock stopped, moved on by hand.
#![allow(dead_code)]

use std::cell::{Cell, RefCell};
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::task::{Poll, Waker};
use std::time::Duration;

use serde_json::Value;
use sturnus_kernel::{Context, Fiber, Inject, LocalBoxFuture, Plugin, ValidationError};

/// How long a test may wait on the stopped clock. The clock moves on by itself only when nothing else can run, so a
/// test that waits for something that never comes reaches this at once, and fails instead of hanging.
const LIMIT: Duration = Duration::from_secs(24 * 3600);

/// Run a test on a thread of its own kernel, with the clock stopped (as the fake timers of Cordis's tests).
pub fn kernel<F: Future<Output = ()>>(test: impl FnOnce() -> F) {
    install_capture();
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .start_paused(true)
        .build()
        .unwrap();
    let local = tokio::task::LocalSet::new();
    local.block_on(&rt, async {
        if tokio::time::timeout(LIMIT, test()).await.is_err() {
            panic!("the test hangs: it waits for something that never comes");
        }
    });
}

/// Let everything that can run now run.
pub async fn settle() {
    for _ in 0..50 {
        tokio::task::yield_now().await;
    }
}

/// Move the clock on, and let what that sets off run.
pub async fn advance(ms: u64) {
    settle().await;
    tokio::time::advance(Duration::from_millis(ms)).await;
    settle().await;
}

pub async fn sleep(ms: u64) {
    tokio::time::sleep(Duration::from_millis(ms)).await;
}

/// Start a future as JavaScript starts an async function: it runs now, up to where it first waits, and the rest runs
/// on by itself. What comes back is its outcome, to be waited for (the promise the call returns).
pub fn start<F>(future: F) -> tokio::task::JoinHandle<F::Output>
where
    F: Future + 'static,
    F::Output: 'static,
{
    let mut future: Pin<Box<F>> = Box::pin(future);
    match future
        .as_mut()
        .poll(&mut std::task::Context::from_waker(Waker::noop()))
    {
        Poll::Ready(out) => tokio::task::spawn_local(async move { out }),
        Poll::Pending => tokio::task::spawn_local(future),
    }
}

/// Wait until a fiber is settled; why it failed, as an error.
pub async fn settled(fiber: &Fiber) -> anyhow::Result<()> {
    fiber.settled().await.map_err(|e| anyhow::anyhow!("{e:#}"))
}

/// Why a fiber settled as failed (it must have).
pub async fn failure(fiber: &Fiber) -> String {
    match fiber.settled().await {
        Ok(()) => panic!("expected {fiber:?} to fail"),
        Err(e) => format!("{e:#}"),
    }
}

/// A list things are noted in, in the order they happen.
#[derive(Clone, Default)]
pub struct Log(Rc<RefCell<Vec<String>>>);

impl Log {
    pub fn push(&self, what: impl Into<String>) {
        self.0.borrow_mut().push(what.into());
    }

    pub fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.0.borrow_mut())
    }

    pub fn all(&self) -> Vec<String> {
        self.0.borrow().clone()
    }
}

/// What a mocked function was called with, in order (`mock.fn().mock.calls`).
pub struct Seen<T>(Rc<RefCell<Vec<T>>>);

impl<T> Clone for Seen<T> {
    fn clone(&self) -> Self {
        Seen(self.0.clone())
    }
}

impl<T> Default for Seen<T> {
    fn default() -> Self {
        Seen(Rc::new(RefCell::new(Vec::new())))
    }
}

impl<T: Clone> Seen<T> {
    pub fn push(&self, value: T) {
        self.0.borrow_mut().push(value);
    }

    pub fn all(&self) -> Vec<T> {
        self.0.borrow().clone()
    }

    pub fn len(&self) -> usize {
        self.0.borrow().len()
    }

    pub fn clear(&self) {
        self.0.borrow_mut().clear();
    }
}

/// How many times something was called.
#[derive(Clone, Default)]
pub struct Count(Rc<Cell<usize>>);

impl Count {
    pub fn hit(&self) {
        self.0.set(self.0.get() + 1);
    }

    pub fn get(&self) -> usize {
        self.0.get()
    }

    pub fn reset(&self) {
        self.0.set(0);
    }
}

/// Something that happens once and can be waited for by any number (`Promise.withResolvers<void>()`).
#[derive(Clone, Default)]
pub struct Latch(Rc<LatchInner>);

#[derive(Default)]
pub struct LatchInner {
    open: Cell<bool>,
    notify: tokio::sync::Notify,
}

impl Latch {
    pub fn open(&self) {
        self.0.open.set(true);
        self.0.notify.notify_waiters();
    }

    pub fn is_open(&self) -> bool {
        self.0.open.get()
    }

    pub async fn wait(&self) {
        loop {
            let notified = self.0.notify.notified();
            if self.0.open.get() {
                return;
            }
            notified.await;
        }
    }
}

/// One message the kernel logged.
#[derive(Clone, Debug)]
pub struct Record {
    pub level: tracing::Level,
    pub message: String,
    /// The fiber it was logged for, by name, when it says.
    pub fiber: Option<String>,
}

/// What the kernel logs on this thread (Cordis: `captureLogs(ctx)`; the kernel logs through `tracing`).
#[derive(Clone, Default)]
pub struct Logs(Arc<Mutex<Vec<Record>>>);

impl Logs {
    pub fn all(&self) -> Vec<Record> {
        self.0.lock().unwrap().clone()
    }

    /// The messages logged as errors.
    pub fn errors(&self) -> Vec<String> {
        self.all()
            .into_iter()
            .filter(|r| r.level == tracing::Level::ERROR)
            .map(|r| r.message)
            .collect()
    }
}

/// The one subscriber of the test process: it hands what is logged to the `Logs` of the thread it is logged on, if
/// that thread collects any. (A subscriber per test, set with `set_default`, loses messages: `tracing` caches whether
/// a place in the code logs at all for every thread, and a test thread without one can cache "never" while another
/// sets its own up.)
struct Capture;

thread_local! {
    static SINK: RefCell<Option<Logs>> = const { RefCell::new(None) };
}

static INSTALL: std::sync::Once = std::sync::Once::new();

/// Set up the one subscriber, before anything of the kernel runs on any test thread.
fn install_capture() {
    INSTALL.call_once(|| {
        tracing::subscriber::set_global_default(Capture)
            .expect("nothing else sets a subscriber in these tests");
    });
}

struct Fields {
    message: String,
    fiber: Option<String>,
}

impl tracing::field::Visit for Fields {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        match field.name() {
            "message" => self.message = format!("{value:?}"),
            "fiber" => self.fiber = Some(format!("{value:?}")),
            _ => {}
        }
    }

    fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
        match field.name() {
            "message" => self.message = value.to_string(),
            "fiber" => self.fiber = Some(value.to_string()),
            _ => {}
        }
    }
}

impl tracing::Subscriber for Capture {
    fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
        true
    }

    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }

    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}

    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}

    fn event(&self, event: &tracing::Event<'_>) {
        let mut fields = Fields {
            message: String::new(),
            fiber: None,
        };
        event.record(&mut fields);
        let record = Record {
            level: *event.metadata().level(),
            message: fields.message,
            fiber: fields.fiber,
        };
        let _ = SINK.try_with(|sink| {
            if let Some(logs) = &*sink.borrow() {
                logs.0.lock().unwrap().push(record);
            }
        });
    }

    fn enter(&self, _: &tracing::span::Id) {}

    fn exit(&self, _: &tracing::span::Id) {}
}

/// While it lives, what is logged on its thread is collected.
pub struct CaptureGuard(Option<Logs>);

impl Drop for CaptureGuard {
    fn drop(&mut self) {
        let previous = self.0.take();
        let _ = SINK.try_with(|sink| *sink.borrow_mut() = previous);
    }
}

/// Collect what the kernel logs on this thread while the guard lives.
pub fn capture_logs() -> (Logs, CaptureGuard) {
    install_capture();
    let logs = Logs::default();
    let previous = SINK.with(|sink| sink.borrow_mut().replace(logs.clone()));
    (logs, CaptureGuard(previous))
}

type Check = dyn Fn(Value) -> Result<Value, ValidationError>;
type Apply = dyn Fn(Context, Value) -> LocalBoxFuture<anyhow::Result<()>>;

/// A plugin as Cordis's tests write a component with a `Config`: what it checks its config with, and its setting up.
pub struct Checked {
    name: String,
    inject: Inject,
    check: Box<Check>,
    apply: Box<Apply>,
}

impl Plugin for Checked {
    fn name(&self) -> &str {
        &self.name
    }

    fn inject(&self) -> Inject {
        self.inject.clone()
    }

    fn config(&self, config: Value) -> Result<Value, ValidationError> {
        (self.check)(config)
    }

    fn apply(&self, ctx: Context, config: Value) -> LocalBoxFuture<anyhow::Result<()>> {
        (self.apply)(ctx, config)
    }
}

/// A plugin whose config is checked by `check` before `apply` is given it.
pub fn checked(
    name: &str,
    inject: Inject,
    check: impl Fn(Value) -> Result<Value, ValidationError> + 'static,
    apply: impl Fn(Context, Value) -> LocalBoxFuture<anyhow::Result<()>> + 'static,
) -> Rc<dyn Plugin> {
    Rc::new(Checked {
        name: name.to_string(),
        inject,
        check: Box::new(check),
        apply: Box::new(apply),
    })
}
