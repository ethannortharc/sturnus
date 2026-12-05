//! Cordis's `tests/service-dispose.spec.ts` (describe "Service disposal"), case by case. A component that returns a
//! disposer defers it on its fiber; `await setImmediate()` is `settle()`, everything that can run now run.

mod common;

use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use common::{Count, Latch, capture_logs, kernel, settle, settled, start};
use serde_json::Value;
use sturnus_kernel::{
    Context, Disposer, Event, Fiber, Flow, Inject, LocalBoxFuture, Plugin, plugin_async, plugin_fn,
};

/// What happened, in order; written to by a service, so usable from any thread.
#[derive(Clone, Default)]
struct Timeline(Arc<Mutex<Vec<String>>>);

impl Timeline {
    fn push(&self, what: impl Into<String>) {
        self.0.lock().unwrap().push(what.into());
    }

    fn all(&self) -> Vec<String> {
        self.0.lock().unwrap().clone()
    }
}

/// The service of `fixture()`: it says, when read, whether its provider has closed it.
struct Provided {
    timeline: Timeline,
    closed: Arc<AtomicBool>,
}

impl Provided {
    fn read(&self) {
        let state = if self.closed.load(Ordering::SeqCst) {
            "closed"
        } else {
            "open"
        };
        self.timeline.push(format!("consumer read: {state}"));
    }
}

struct Fixture {
    root: Context,
    /// The service class `Provider`: provides `foo`, and its `[Service.init]` opens it and gives back what closes it.
    provider: Rc<dyn Plugin>,
    gate: Latch,
    timeline: Timeline,
    closed: Arc<AtomicBool>,
}

impl Fixture {
    fn is_closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }
}

fn fixture() -> Fixture {
    let root = Context::new();
    let timeline = Timeline::default();
    let closed = Arc::new(AtomicBool::new(false));
    let (t, c) = (timeline.clone(), closed.clone());
    let provider = plugin_fn("Provider", Inject::default(), move |ctx, _| {
        ctx.provide(
            "foo",
            Arc::new(Provided {
                timeline: t.clone(),
                closed: c.clone(),
            }),
        )?;
        c.store(false, Ordering::SeqCst);
        let (t, c) = (t.clone(), c.clone());
        ctx.defer(move || {
            c.store(true, Ordering::SeqCst);
            t.push("provider closed");
        })?;
        Ok(())
    });
    Fixture {
        root,
        provider,
        gate: Latch::default(),
        timeline,
        closed,
    }
}

/// `ctx.foo.read()`; what went wrong, if it does, goes to the timeline instead.
fn read(ctx: &Context, timeline: &Timeline) {
    match ctx.get::<Provided>("foo") {
        Ok(provided) => provided.read(),
        Err(e) => timeline.push(format!("consumer read failed: {e}")),
    }
}

/// A disposer that waits for `gate`, then reads `foo` from `ctx` (`async () => { await gate.promise; ctx.foo.read() }`).
fn read_after(ctx: &Context, gate: &Latch, timeline: &Timeline) -> Disposer {
    let (c, g, t) = (ctx.clone(), gate.clone(), timeline.clone());
    Disposer::new_async(move || async move {
        g.wait().await;
        read(&c, &t);
    })
}

/// Start `future` now, and say when it is done.
fn tracked(
    future: impl std::future::Future<Output = ()> + 'static,
) -> (Rc<Cell<bool>>, tokio::task::JoinHandle<()>) {
    let done = Rc::new(Cell::new(false));
    let d = done.clone();
    let task = start(async move {
        future.await;
        d.set(true);
    });
    (done, task)
}

/// The value `{ outer: ctx.foo }`.
struct Outer(#[allow(dead_code)] Arc<i32>);

fn releases_an_injected_binding_after_providing_the_same_name_in_another_realm(
    action: &'static str,
) {
    kernel(|| async move {
        let root = Context::new();
        let provider = root
            .plugin(
                &plugin_fn("", Inject::default(), |ctx, _| {
                    ctx.provide("foo", Arc::new(1))?;
                    Ok(())
                }),
                Value::Null,
            )
            .unwrap();
        settled(&provider).await.unwrap();
        let consumer = root
            .inject(Inject::new(["foo"]), |ctx| {
                let outer = ctx.get::<i32>("foo")?;
                ctx.isolate("foo").provide("foo", Arc::new(Outer(outer)))?;
                Ok(())
            })
            .unwrap();
        settled(&consumer).await.unwrap();
        let (r, p, c) = (root.clone(), provider.clone(), consumer.clone());
        let (disposed, task) = tracked(async move {
            match action {
                "root" => r.fiber().dispose().await,
                "provider" => p.dispose().await,
                _ => {
                    c.dispose().await;
                    p.dispose().await;
                }
            }
        });
        settle().await;
        assert!(disposed.get());
        task.await.unwrap();
        root.fiber().dispose().await;
    });
}

#[test]
fn releases_an_injected_binding_after_providing_the_same_name_in_another_realm_consumer() {
    releases_an_injected_binding_after_providing_the_same_name_in_another_realm("consumer");
}

#[test]
fn releases_an_injected_binding_after_providing_the_same_name_in_another_realm_provider() {
    releases_an_injected_binding_after_providing_the_same_name_in_another_realm("provider");
}

#[test]
fn releases_an_injected_binding_after_providing_the_same_name_in_another_realm_root() {
    releases_an_injected_binding_after_providing_the_same_name_in_another_realm("root");
}

fn noop() -> Rc<dyn Plugin> {
    plugin_fn("", Inject::default(), |_, _| Ok(()))
}

#[test]
fn waits_for_a_disposing_consumer_that_has_already_left_the_registry() {
    kernel(|| async {
        let root = Context::new();
        let gate = Latch::default();
        let timeline = Timeline::default();
        let provider = root.plugin(&noop(), Value::Null).unwrap();
        settled(&provider).await.unwrap();
        let withdraw = provider
            .ctx()
            .unwrap()
            .provide("foo", Arc::new(()))
            .unwrap();
        let (g, t) = (gate.clone(), timeline.clone());
        let consumer = root
            .inject(Inject::new(["foo"]), move |ctx| {
                let (g, t) = (g.clone(), t.clone());
                ctx.fiber().defer(Disposer::new_async(move || async move {
                    g.wait().await;
                    t.push("consumer finished");
                }))?;
                Ok(())
            })
            .unwrap();
        settled(&consumer).await.unwrap();
        let c = consumer.clone();
        let disposing = start(async move { c.dispose().await });
        let t = timeline.clone();
        let (withdrawn, withdrawing) = tracked(async move {
            withdraw.dispose().await;
            t.push("withdraw completed");
        });
        settle().await;
        let withdrawn_during_cleanup = withdrawn.get();
        gate.open();
        disposing.await.unwrap();
        withdrawing.await.unwrap();
        assert!(!withdrawn_during_cleanup);
        assert_eq!(timeline.all(), ["consumer finished", "withdraw completed"]);
        root.fiber().dispose().await;
    });
}

#[test]
fn withdraws_one_binding_without_waiting_for_another_binding_from_the_same_provider() {
    kernel(|| async {
        let root = Context::new();
        let gate = Latch::default();
        let provider = root.plugin(&noop(), Value::Null).unwrap();
        settled(&provider).await.unwrap();
        let withdraw = provider
            .ctx()
            .unwrap()
            .provide("foo", Arc::new(()))
            .unwrap();
        provider
            .ctx()
            .unwrap()
            .provide("bar", Arc::new(()))
            .unwrap();
        let first = root.inject(Inject::new(["foo"]), |_| Ok(())).unwrap();
        settled(&first).await.unwrap();
        let g = gate.clone();
        let second = root
            .inject(Inject::new(["bar"]), move |ctx| {
                let g = g.clone();
                ctx.fiber()
                    .defer(Disposer::new_async(move || async move { g.wait().await }))?;
                Ok(())
            })
            .unwrap();
        settled(&second).await.unwrap();
        let s = second.clone();
        let disposing = start(async move { s.dispose().await });
        let (withdrawn, withdrawing) = tracked(async move { withdraw.dispose().await });
        settle().await;
        let withdrawn_during_other_cleanup = withdrawn.get();
        gate.open();
        disposing.await.unwrap();
        withdrawing.await.unwrap();
        assert!(withdrawn_during_other_cleanup);
        first.dispose().await;
        root.fiber().dispose().await;
    });
}

fn retains_resources_during_consumer_cleanup(action: &'static str) {
    kernel(|| async move {
        let fx = fixture();
        let root = fx.root.clone();
        let provider = root.plugin(&fx.provider, Value::Null).unwrap();
        settled(&provider).await.unwrap();
        let (g, t) = (fx.gate.clone(), fx.timeline.clone());
        let consumer = root
            .inject(Inject::new(["foo"]), move |ctx| {
                let dispose = read_after(ctx, &g, &t);
                ctx.effect("anonymous", move || Ok(Some(dispose)))?;
                Ok(())
            })
            .unwrap();
        settled(&consumer).await.unwrap();
        let (r, p, c) = (root.clone(), provider.clone(), consumer.clone());
        let task: LocalBoxFuture<()> = match action {
            "root" => Box::pin(async move { r.fiber().dispose().await }),
            "restart" => {
                provider.restart().unwrap();
                Box::pin(async move {
                    let _ = p.settled().await;
                })
            }
            "consumer first" => Box::pin(async move {
                futures::future::join(c.dispose(), p.dispose()).await;
            }),
            "provider first" => Box::pin(async move {
                futures::future::join(p.dispose(), c.dispose()).await;
            }),
            _ => Box::pin(async move { p.dispose().await }),
        };
        let task = start(task);
        settle().await;
        let closed_during_drain = fx.is_closed();
        fx.gate.open();
        task.await.unwrap();
        assert!(!closed_during_drain);
        assert_eq!(
            fx.timeline.all(),
            ["consumer read: open", "provider closed"]
        );
        if action == "restart" {
            settled(&consumer).await.unwrap();
            assert!(consumer.ctx().unwrap().get::<Provided>("foo").is_ok());
        }
        root.fiber().dispose().await;
    });
}

#[test]
fn retains_resources_during_consumer_cleanup_provider() {
    retains_resources_during_consumer_cleanup("provider");
}

#[test]
fn retains_resources_during_consumer_cleanup_root() {
    retains_resources_during_consumer_cleanup("root");
}

#[test]
fn retains_resources_during_consumer_cleanup_provider_first() {
    retains_resources_during_consumer_cleanup("provider first");
}

#[test]
fn retains_resources_during_consumer_cleanup_consumer_first() {
    retains_resources_during_consumer_cleanup("consumer first");
}

#[test]
fn retains_resources_during_consumer_cleanup_restart() {
    retains_resources_during_consumer_cleanup("restart");
}

#[test]
fn retains_transitive_dependencies_while_a_consumer_providing_another_service_drains() {
    kernel(|| async {
        let fx = fixture();
        let root = fx.root.clone();
        let fibers: Rc<std::cell::RefCell<Vec<Fiber>>> = Rc::default();
        let (f, provider, g, t) = (
            fibers.clone(),
            fx.provider.clone(),
            fx.gate.clone(),
            fx.timeline.clone(),
        );
        let owner = root
            .plugin(
                &plugin_fn("", Inject::default(), move |ctx, _| {
                    f.borrow_mut().push(ctx.plugin(&provider, Value::Null)?);
                    let t1 = t.clone();
                    f.borrow_mut()
                        .push(ctx.inject(Inject::new(["foo"]), move |ctx| {
                            ctx.provide("bar", Arc::new(()))?;
                            let (c, t) = (ctx.clone(), t1.clone());
                            ctx.defer(move || read(&c, &t))?;
                            Ok(())
                        })?);
                    let (g, t2) = (g.clone(), t.clone());
                    f.borrow_mut()
                        .push(ctx.inject(Inject::new(["bar"]), move |ctx| {
                            let (g, t) = (g.clone(), t2.clone());
                            ctx.fiber().defer(Disposer::new_async(move || async move {
                                t.push("consumer draining");
                                g.wait().await;
                                t.push("consumer finished");
                            }))?;
                            Ok(())
                        })?);
                    Ok(())
                }),
                Value::Null,
            )
            .unwrap();
        settled(&owner).await.unwrap();
        let all = fibers.borrow().clone();
        for fiber in &all {
            settled(fiber).await.unwrap();
        }
        let o = owner.clone();
        let task = start(async move { o.dispose().await });
        settle().await;
        let closed_during_drain = fx.is_closed();
        fx.gate.open();
        task.await.unwrap();
        assert!(!closed_during_drain);
        assert_eq!(
            fx.timeline.all(),
            [
                "consumer draining",
                "consumer finished",
                "consumer read: open",
                "provider closed"
            ]
        );
    });
}

#[test]
fn releases_dependencies_after_a_cleanup_error() {
    // (a disposer has no error to give back: one that fails panics, and the kernel logs it)
    let (logs, _guard) = capture_logs();
    kernel(|| async {
        let fx = fixture();
        let root = fx.root.clone();
        settled(&root.plugin(&fx.provider, Value::Null).unwrap())
            .await
            .unwrap();
        let t = fx.timeline.clone();
        settled(
            &root
                .inject(Inject::new(["foo"]), move |ctx| {
                    let (c, t) = (ctx.clone(), t.clone());
                    ctx.defer(move || {
                        read(&c, &t);
                        panic!("cleanup failed");
                    })?;
                    Ok(())
                })
                .unwrap(),
        )
        .await
        .unwrap();
        root.fiber().dispose().await;
        assert_eq!(
            fx.timeline.all(),
            ["consumer read: open", "provider closed"]
        );
        assert!(
            logs.errors()
                .contains(&"a disposer panicked: cleanup failed".to_string())
        );
    });
}

struct CustomEvent;
impl Event for CustomEvent {
    type Reply = ();
}

#[test]
fn keeps_provider_listeners_alive_through_the_final_consumer_event() {
    kernel(|| async {
        let root = Context::new();
        let received = Count::default();
        let r = received.clone();
        settled(
            &root
                .plugin(
                    &plugin_fn("", Inject::default(), move |ctx, _| {
                        ctx.provide("foo", Arc::new(()))?;
                        let r = r.clone();
                        ctx.on(move |_: &CustomEvent| {
                            r.hit();
                            Ok(Flow::Pass)
                        })?;
                        Ok(())
                    }),
                    Value::Null,
                )
                .unwrap(),
        )
        .await
        .unwrap();
        settled(
            &root
                .inject(Inject::new(["foo"]), |ctx| {
                    let c = ctx.clone();
                    ctx.fiber().defer(Disposer::new_async(move || async move {
                        settle().await;
                        c.emit(&CustomEvent).unwrap();
                    }))?;
                    Ok(())
                })
                .unwrap(),
        )
        .await
        .unwrap();
        root.fiber().dispose().await;
        assert_eq!(received.get(), 1);
    });
}

#[test]
fn allows_unrelated_providers_and_sibling_effects_to_clean_up_concurrently() {
    kernel(|| async {
        let fx = fixture();
        let root = fx.root.clone();
        let independent = Count::default();
        let sibling = Count::default();
        settled(&root.plugin(&fx.provider, Value::Null).unwrap())
            .await
            .unwrap();
        let i = independent.clone();
        settled(
            &root
                .plugin(
                    &plugin_fn("", Inject::default(), move |ctx, _| {
                        ctx.provide("bar", Arc::new(()))?;
                        let i = i.clone();
                        ctx.defer(move || i.hit())?;
                        Ok(())
                    }),
                    Value::Null,
                )
                .unwrap(),
        )
        .await
        .unwrap();
        let (g, t, s) = (fx.gate.clone(), fx.timeline.clone(), sibling.clone());
        settled(
            &root
                .inject(Inject::new(["foo"]), move |ctx| {
                    let dispose = read_after(ctx, &g, &t);
                    ctx.effect("anonymous", move || Ok(Some(dispose)))?;
                    let s = s.clone();
                    ctx.effect("anonymous", move || {
                        Ok(Some(Disposer::new(move || s.hit())))
                    })?;
                    Ok(())
                })
                .unwrap(),
        )
        .await
        .unwrap();
        let r = root.clone();
        let task = start(async move { r.fiber().dispose().await });
        settle().await;
        let during_drain = (fx.is_closed(), independent.get(), sibling.get());
        fx.gate.open();
        task.await.unwrap();
        assert_eq!(during_drain, (false, 1, 1));
    });
}

#[test]
fn retains_an_ancestor_injection_until_its_child_finishes_cleanup() {
    kernel(|| async {
        let fx = fixture();
        let root = fx.root.clone();
        settled(&root.plugin(&fx.provider, Value::Null).unwrap())
            .await
            .unwrap();
        let child: Rc<std::cell::RefCell<Option<Fiber>>> = Rc::default();
        let (ch, g, t) = (child.clone(), fx.gate.clone(), fx.timeline.clone());
        settled(
            &root
                .inject(Inject::new(["foo"]), move |ctx| {
                    let (g, t) = (g.clone(), t.clone());
                    let inner = plugin_fn("", Inject::default(), move |ctx, _| {
                        ctx.fiber().defer(read_after(ctx, &g, &t))?;
                        Ok(())
                    });
                    *ch.borrow_mut() = Some(ctx.plugin(&inner, Value::Null)?);
                    Ok(())
                })
                .unwrap(),
        )
        .await
        .unwrap();
        let child = child.borrow().clone().unwrap();
        settled(&child).await.unwrap();
        let r = root.clone();
        let task = start(async move { r.fiber().dispose().await });
        settle().await;
        let closed_during_drain = fx.is_closed();
        fx.gate.open();
        task.await.unwrap();
        assert!(!closed_during_drain);
        assert_eq!(
            fx.timeline.all(),
            ["consumer read: open", "provider closed"]
        );
    });
}

#[test]
fn waits_for_a_child_that_explicitly_injects_its_parent_service() {
    kernel(|| async {
        let fx = fixture();
        let root = fx.root.clone();
        let provider = root.plugin(&fx.provider, Value::Null).unwrap();
        settled(&provider).await.unwrap();
        let (g, t) = (fx.gate.clone(), fx.timeline.clone());
        settled(
            &provider
                .ctx()
                .unwrap()
                .inject(Inject::new(["foo"]), move |ctx| {
                    ctx.fiber().defer(read_after(ctx, &g, &t))?;
                    Ok(())
                })
                .unwrap(),
        )
        .await
        .unwrap();
        let p = provider.clone();
        let task = start(async move { p.dispose().await });
        settle().await;
        let closed_during_drain = fx.is_closed();
        fx.gate.open();
        task.await.unwrap();
        assert!(!closed_during_drain);
        assert_eq!(
            fx.timeline.all(),
            ["consumer read: open", "provider closed"]
        );
    });
}

/// A service that counts its reads (`{ read }`, `read = vi.fn()`).
struct Reader(Arc<AtomicUsize>);

fn tracks_same_name_services_in_separate_isolation_realms(root_shutdown: bool) {
    kernel(|| async move {
        let root = Context::new();
        let gate = Latch::default();
        let closed = Count::default();
        let read = Arc::new(AtomicUsize::new(0));
        // (Cordis isolates `foo` with the label `first` in two places: the provider providing from
        // `ctx.isolate('foo', first)`, and the consumer put in `root.isolate('foo', first)`. A label cannot be given
        // here, so both are put in one isolated context, the realm `first`; the realm `second` is the provider's own)
        let first = root.isolate("foo");
        let (cl, rd) = (closed.clone(), read.clone());
        let provider = first
            .plugin(
                &plugin_fn("", Inject::default(), move |ctx, _| {
                    ctx.provide("foo", Arc::new(Reader(rd.clone())))?;
                    ctx.isolate("foo").provide("foo", Arc::new(()))?;
                    let cl = cl.clone();
                    ctx.defer(move || cl.hit())?;
                    Ok(())
                }),
                Value::Null,
            )
            .unwrap();
        settled(&provider).await.unwrap();
        let draining = Rc::new(Cell::new(false));
        let (d, g) = (draining.clone(), gate.clone());
        let consumer = first
            .inject(Inject::new(["foo"]), move |ctx| {
                let (c, d, g) = (ctx.clone(), d.clone(), g.clone());
                ctx.fiber().defer(Disposer::new_async(move || async move {
                    d.set(true);
                    g.wait().await;
                    c.get::<Reader>("foo")
                        .unwrap()
                        .0
                        .fetch_add(1, Ordering::SeqCst);
                }))?;
                Ok(())
            })
            .unwrap();
        settled(&consumer).await.unwrap();
        let (r, p) = (root.clone(), provider.clone());
        let task: LocalBoxFuture<()> = if root_shutdown {
            Box::pin(async move { r.fiber().dispose().await })
        } else {
            Box::pin(async move { p.dispose().await })
        };
        let task = start(task);
        settle().await;
        let closed_during_drain = closed.get();
        let notified = draining.get();
        gate.open();
        consumer.dispose().await;
        task.await.unwrap();
        assert_eq!(closed_during_drain, 0);
        assert!(notified);
        assert_eq!(read.load(Ordering::SeqCst), 1);
        assert_eq!(closed.get(), 1);
        root.fiber().dispose().await;
    });
}

#[test]
fn tracks_same_name_services_in_separate_isolation_realms_root_shutdown_false() {
    tracks_same_name_services_in_separate_isolation_realms(false);
}

#[test]
fn tracks_same_name_services_in_separate_isolation_realms_root_shutdown_true() {
    tracks_same_name_services_in_separate_isolation_realms(true);
}

#[test]
fn withdraws_only_the_old_binding_without_waiting_for_the_next_load() {
    kernel(|| async {
        let root = Context::new();
        let old_cleanup = Latch::default();
        let new_setup = Latch::default();
        let versions = common::Seen::<i64>::default();
        let provider = root.plugin(&noop(), Value::Null).unwrap();
        settled(&provider).await.unwrap();
        let withdraw = provider
            .ctx()
            .unwrap()
            .provide("foo", Arc::new(1i64))
            .unwrap();
        let (oc, ns, v) = (old_cleanup.clone(), new_setup.clone(), versions.clone());
        let consumer = root
            .plugin(
                &plugin_async("", Inject::new(["foo"]), move |ctx, _| {
                    let (oc, ns, v) = (oc.clone(), ns.clone(), v.clone());
                    async move {
                        let version = *ctx.get::<i64>("foo")?;
                        v.push(version);
                        if version == 2 {
                            ns.wait().await;
                        }
                        // (`return async () => { … }`)
                        let c = ctx.clone();
                        ctx.fiber().defer(Disposer::new_async(move || async move {
                            oc.wait().await;
                            v.push(*c.get::<i64>("foo").unwrap());
                        }))?;
                        Ok(())
                    }
                }),
                Value::Null,
            )
            .unwrap();
        settled(&consumer).await.unwrap();
        let (withdrawn, task) = tracked(async move { withdraw.dispose().await });
        provider
            .ctx()
            .unwrap()
            .provide("foo", Arc::new(2i64))
            .unwrap();
        old_cleanup.open();
        settle().await;
        let withdrawn_before_setup = withdrawn.get();
        let current_version = provider.ctx().unwrap().get::<i64>("foo").ok().map(|v| *v);
        new_setup.open();
        task.await.unwrap();
        settled(&consumer).await.unwrap();
        assert!(withdrawn_before_setup);
        assert_eq!(current_version, Some(2));
        assert_eq!(versions.all(), [1, 1, 2]);
        root.fiber().dispose().await;
    });
}

fn waits_for_current_and_withdrawn_bindings_during_provider_disposal(withdrawn_first: bool) {
    kernel(|| async move {
        let fx = fixture();
        let root = fx.root.clone();
        let current = Latch::default();
        let provider = root.plugin(&fx.provider, Value::Null).unwrap();
        settled(&provider).await.unwrap();
        let withdraw = provider
            .ctx()
            .unwrap()
            .provide("bar", Arc::new(()))
            .unwrap();
        let (cu, t) = (current.clone(), fx.timeline.clone());
        settled(
            &root
                .inject(Inject::new(["foo"]), move |ctx| {
                    ctx.fiber().defer(read_after(ctx, &cu, &t))?;
                    Ok(())
                })
                .unwrap(),
        )
        .await
        .unwrap();
        let (g, t) = (fx.gate.clone(), fx.timeline.clone());
        settled(
            &root
                .inject(Inject::new(["bar"]), move |ctx| {
                    let (g, t) = (g.clone(), t.clone());
                    ctx.fiber().defer(Disposer::new_async(move || async move {
                        g.wait().await;
                        t.push("consumer finished");
                    }))?;
                    Ok(())
                })
                .unwrap(),
        )
        .await
        .unwrap();
        let withdrawal = start(async move { withdraw.dispose().await });
        provider
            .ctx()
            .unwrap()
            .provide("bar", Arc::new(()))
            .unwrap();
        let p = provider.clone();
        let task = start(async move { p.dispose().await });
        settle().await;
        let closed_during_drain = fx.is_closed();
        let (first, second) = if withdrawn_first {
            (fx.gate.clone(), current.clone())
        } else {
            (current.clone(), fx.gate.clone())
        };
        first.open();
        settle().await;
        let closed_after_first = fx.is_closed();
        second.open();
        withdrawal.await.unwrap();
        task.await.unwrap();
        assert!(!closed_during_drain);
        assert!(!closed_after_first);
        assert_eq!(
            fx.timeline.all(),
            if withdrawn_first {
                [
                    "consumer finished",
                    "consumer read: open",
                    "provider closed",
                ]
            } else {
                [
                    "consumer read: open",
                    "consumer finished",
                    "provider closed",
                ]
            }
        );
        root.fiber().dispose().await;
    });
}

#[test]
fn waits_for_current_and_withdrawn_bindings_during_provider_disposal_withdrawn_first_false() {
    waits_for_current_and_withdrawn_bindings_during_provider_disposal(false);
}

#[test]
fn waits_for_current_and_withdrawn_bindings_during_provider_disposal_withdrawn_first_true() {
    waits_for_current_and_withdrawn_bindings_during_provider_disposal(true);
}

#[test]
fn replaces_a_binding_from_the_same_provider_during_consumer_initialization() {
    kernel(|| async {
        let root = Context::new();
        let setup = Latch::default();
        let versions = common::Seen::<i64>::default();
        let withdraw = root.provide("foo", Arc::new(1i64)).unwrap();
        let (s, v) = (setup.clone(), versions.clone());
        let consumer = root
            .plugin(
                &plugin_async("", Inject::new(["foo"]), move |ctx, _| {
                    let (s, v) = (s.clone(), v.clone());
                    async move {
                        v.push(*ctx.get::<i64>("foo")?);
                        s.wait().await;
                        let c = ctx.clone();
                        ctx.defer(move || v.push(-*c.get::<i64>("foo").unwrap()))?;
                        Ok(())
                    }
                }),
                Value::Null,
            )
            .unwrap();
        settle().await;
        let (withdrawn, task) = tracked(async move { withdraw.dispose().await });
        root.provide("foo", Arc::new(2i64)).unwrap();
        setup.open();
        settled(&consumer).await.unwrap();
        settle().await;
        let withdrawn_after_setup = withdrawn.get();
        let current_version = *consumer.ctx().unwrap().get::<i64>("foo").unwrap();
        consumer.dispose().await;
        task.await.unwrap();
        assert!(withdrawn_after_setup);
        assert_eq!(current_version, 2);
        assert_eq!(versions.all(), [1, -1, 2, -2]);
        root.fiber().dispose().await;
    });
}
