//! A plugin kernel: contexts, fibers, services and events.
//!
//! This is a port of the core of Cordis (github.com/cordiverse/cordis, MIT, by Shigma and contributors) to Rust: what
//! it does and in which order is Cordis's, read at commit 60f62e3; what serves only JavaScript's property access
//! (accessors, mixins, traceable shadows, decorators) is left out. It knows nothing of what is built on it.
//!
//! Everything is a plugin put into a context (`Context::plugin`). A plugin says which services it needs; its fiber is
//! loaded while they are there, loaded anew when one is replaced, and everything it set up through its context
//! (services it provides, listeners, effects, plugins put inside it) is undone when it unloads, those that depend on
//! it first.
//!
//! The kernel lives on one thread (it must be used within a tokio `LocalSet`): contexts and fibers are not `Send`.
//! Services are (`Arc<T: Send + Sync>`), and are what crosses threads. See `run` for the usual way to start one.

mod context;
mod disposer;
mod error;
mod events;
mod fiber;
mod reflect;
mod registry;
mod util;

pub use context::{Context, IsolateLabel};
pub use disposer::{Disposer, EffectMeta, LocalBoxFuture};
pub use error::{Issue, KernelError, ValidationError};
pub use events::{
    Event, EventOptions, Flow, ListenersFailed, PluginEvent, ReplaceEvent, ServiceEvent,
    StatusEvent,
};
pub use fiber::{
    CommitHook, ConfigHook, DisposeHook, Fiber, FiberOptions, FiberState, UpdateHook, UpdateNext,
    Updated,
};
pub use reflect::{ServiceCheck, ServiceValue};
pub use registry::{FnPlugin, Inject, Plugin, Runtime, plugin_async, plugin_fn};

/// A kernel run to its end on this thread: `main` is given the root context, and when it returns everything that was
/// put into the kernel is undone. The worker threads of the runtime this is called in do the work plugins spawn.
pub async fn run<F, T>(main: impl FnOnce(Context) -> F) -> T
where
    F: std::future::Future<Output = T>,
{
    let local = tokio::task::LocalSet::new();
    local
        .run_until(async move {
            let ctx = Context::new();
            let out = main(ctx.clone()).await;
            ctx.fiber().dispose().await;
            out
        })
        .await
}
