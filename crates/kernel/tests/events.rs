//! Cordis's `tests/events.spec.ts`, case by case. An event is a type here, not a name: Cordis's `'custom-event'`
//! is `CustomEvent`, `'test/waterfall'` is `TestWaterfall` (heard through `on_chain`), and a listener of
//! `'internal/update'` is put with `Context::on_update`.
//!
//! Left out of the cases that send with a `Session` (`ctx.parallel()`, `ctx.emit()`, `ctx.serial()`,
//! `ctx.bail()`): the sender's filter. Cordis puts it on what is sent (`thisArg[Context.filter]`) and on a context made
//! with `ctx.extend({ filter })`; the kernel keeps a sender's filter to itself (`Context::with_filter` is for the
//! services it tells of), so the API cannot say it.

mod common;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use common::{Count, Latch, Seen, capture_logs, kernel, settle, settled, sleep, start};
use serde_json::{Value, json};
use sturnus_kernel::{
    Context, Disposer, Event, Fiber, Flow, Inject, ListenersFailed, LocalBoxFuture, plugin_fn,
};

/// Cordis's `event` of the tests (`'custom-event'`).
struct CustomEvent;
impl Event for CustomEvent {
    type Reply = Value;
}

/// `'test/waterfall'(value: number, next: () => number): number`
#[derive(Clone)]
struct TestWaterfall(i32);
impl Event for TestWaterfall {
    type Reply = i32;
}

/// `'test/async-waterfall'(value: number, next: () => number): Promise<number>`
#[derive(Clone)]
struct TestAsyncWaterfall(i32);
impl Event for TestAsyncWaterfall {
    type Reply = LocalBoxFuture<i32>;
}

/// An event of a name of its own (Cordis: a symbol), carrying a number.
struct Named(i32);
impl Event for Named {
    type Reply = i32;
}

fn messages(error: &ListenersFailed) -> Vec<String> {
    error.errors.iter().map(|e| format!("{e:#}")).collect()
}

fn first_line(error: &ListenersFailed) -> String {
    error.to_string().lines().next().unwrap().to_string()
}

#[test]
fn supports_symbol_event_names_across_dispatch_modes() {
    kernel(|| async {
        let root = Context::new();
        let calls: Seen<i32> = Seen::default();
        let c = calls.clone();
        let dispose = root
            .on(move |e: &Named| {
                c.push(e.0);
                Ok(Flow::Reply(e.0))
            })
            .unwrap();

        root.emit(&Named(1)).unwrap();
        assert_eq!(root.bail(&Named(2)).unwrap(), Some(2));
        assert_eq!(root.serial(&Named(3)).await.unwrap(), Some(3));
        root.parallel(&Named(4)).await.unwrap();
        assert_eq!(calls.all(), [1, 2, 3, 4]);

        dispose.fire();
        root.emit(&Named(5)).unwrap();
        assert_eq!(calls.len(), 4);
    });
}

#[test]
fn supports_symbol_event_names_with_ctx_once() {
    kernel(|| async {
        let root = Context::new();
        let callback = Count::default();
        let c = callback.clone();
        root.once(move |_: &Named| {
            c.hit();
            Ok(Flow::Pass)
        })
        .unwrap();

        root.emit(&Named(0)).unwrap();
        root.emit(&Named(0)).unwrap();
        assert_eq!(callback.get(), 1);
    });
}

#[test]
#[ignore = "the API cannot express it: the table of listeners is the kernel's own (Cordis looks into `events._hooks`)"]
fn removes_empty_event_buckets_after_disposal() {
    // Cordis: two listeners of an event; with the first disposed the event is still in `_hooks`, with the second it
    // is gone. (The kernel removes an emptied list too: events.rs, the disposer of `on_with`.)
    unimplemented!("looking into the table of listeners");
}

/// A listener that counts.
fn counter(root: &Context) -> (Count, Disposer) {
    let count = Count::default();
    let c = count.clone();
    let dispose = root
        .on(move |_: &CustomEvent| {
            c.hit();
            Ok(Flow::Pass)
        })
        .unwrap();
    (count, dispose)
}

#[test]
fn ctx_on() {
    kernel(|| async {
        let root = Context::new();
        let (callback, dispose) = counter(&root);
        root.emit(&CustomEvent).unwrap();
        assert_eq!(callback.get(), 1);
        root.emit(&CustomEvent).unwrap();
        assert_eq!(callback.get(), 2);
        dispose.fire();
        root.emit(&CustomEvent).unwrap();
        assert_eq!(callback.get(), 2);
    });
}

#[test]
fn ctx_once() {
    kernel(|| async {
        let root = Context::new();
        let callback = Count::default();
        let c = callback.clone();
        let dispose = root
            .once(move |_: &CustomEvent| {
                c.hit();
                Ok(Flow::Pass)
            })
            .unwrap();
        root.emit(&CustomEvent).unwrap();
        assert_eq!(callback.get(), 1);
        root.emit(&CustomEvent).unwrap();
        assert_eq!(callback.get(), 1);
        dispose.fire();
        root.emit(&CustomEvent).unwrap();
        assert_eq!(callback.get(), 1);
    });
}

#[test]
fn ctx_once_runs_once_when_an_earlier_listener_emits_recursively() {
    kernel(|| async {
        let root = Context::new();
        let nested = Rc::new(Cell::new(false));
        let r = root.clone();
        root.on(move |_: &CustomEvent| {
            if nested.get() {
                return Ok(Flow::Pass);
            }
            nested.set(true);
            r.emit(&CustomEvent)?;
            Ok(Flow::Pass)
        })
        .unwrap();
        let callback = Count::default();
        let c = callback.clone();
        root.once(move |_: &CustomEvent| {
            c.hit();
            Ok(Flow::Pass)
        })
        .unwrap();

        root.emit(&CustomEvent).unwrap();
        assert_eq!(callback.get(), 1);
    });
}

#[test]
fn ctx_once_runs_once_across_concurrent_serial_dispatches() {
    kernel(|| async {
        let root = Context::new();
        let barrier = Latch::default();
        let b = barrier.clone();
        root.on(move |_: &CustomEvent| {
            let b = b.clone();
            Ok(Flow::Later(Box::pin(async move {
                b.wait().await;
                Ok(None)
            })))
        })
        .unwrap();
        let callback = Count::default();
        let c = callback.clone();
        root.once(move |_: &CustomEvent| {
            c.hit();
            Ok(Flow::Pass)
        })
        .unwrap();

        let (r1, r2) = (root.clone(), root.clone());
        let first = start(async move { r1.serial(&CustomEvent).await.unwrap() });
        let second = start(async move { r2.serial(&CustomEvent).await.unwrap() });
        barrier.open();
        first.await.unwrap();
        second.await.unwrap();
        assert_eq!(callback.get(), 1);
    });
}

/// Send `CustomEvent` the way `mode` says, and wait for it.
async fn dispatch(root: &Context, mode: &str) {
    match mode {
        "emit" => root.emit(&CustomEvent).unwrap(),
        "parallel" => root.parallel(&CustomEvent).await.unwrap(),
        "serial" => {
            root.serial(&CustomEvent).await.unwrap();
        }
        "bail" => {
            root.bail(&CustomEvent).unwrap();
        }
        _ => unreachable!(),
    }
}

fn skips_listeners_removed_during_dispatch(mode: &'static str) {
    kernel(|| async move {
        let root = Context::new();
        let slot: Rc<RefCell<Option<Disposer>>> = Rc::default();
        let s = slot.clone();
        root.on(move |_: &CustomEvent| {
            s.borrow().as_ref().unwrap().fire();
            Ok(Flow::Pass)
        })
        .unwrap();
        let (removed, dispose) = counter(&root);
        *slot.borrow_mut() = Some(dispose);
        let (remaining, _) = counter(&root);

        dispatch(&root, mode).await;
        assert_eq!(removed.get(), 0);
        assert_eq!(remaining.get(), 1);
    });
}

#[test]
fn emit_skips_listeners_removed_during_dispatch() {
    skips_listeners_removed_during_dispatch("emit");
}

#[test]
fn parallel_skips_listeners_removed_during_dispatch() {
    skips_listeners_removed_during_dispatch("parallel");
}

#[test]
fn serial_skips_listeners_removed_during_dispatch() {
    skips_listeners_removed_during_dispatch("serial");
}

#[test]
fn bail_skips_listeners_removed_during_dispatch() {
    skips_listeners_removed_during_dispatch("bail");
}

fn defers_added_listeners_until_the_next_dispatch(mode: &'static str) {
    kernel(|| async move {
        let root = Context::new();
        let added = Count::default();
        let (r, a) = (root.clone(), added.clone());
        root.on(move |_: &CustomEvent| {
            let a = a.clone();
            r.on(move |_: &CustomEvent| {
                a.hit();
                Ok(Flow::Pass)
            })?;
            Ok(Flow::Pass)
        })
        .unwrap();

        dispatch(&root, mode).await;
        assert_eq!(added.get(), 0);
        dispatch(&root, mode).await;
        assert_eq!(added.get(), 1);
    });
}

#[test]
fn emit_defers_added_listeners_until_the_next_dispatch() {
    defers_added_listeners_until_the_next_dispatch("emit");
}

#[test]
fn parallel_defers_added_listeners_until_the_next_dispatch() {
    defers_added_listeners_until_the_next_dispatch("parallel");
}

#[test]
fn serial_defers_added_listeners_until_the_next_dispatch() {
    defers_added_listeners_until_the_next_dispatch("serial");
}

#[test]
fn bail_defers_added_listeners_until_the_next_dispatch() {
    defers_added_listeners_until_the_next_dispatch("bail");
}

#[test]
fn skips_a_listener_disposed_by_an_earlier_component_during_dispatch() {
    kernel(|| async {
        let root = Context::new();
        let child: Rc<RefCell<Option<Fiber>>> = Rc::default();
        let c = child.clone();
        root.on(move |_: &CustomEvent| {
            let child = c.borrow().clone().unwrap();
            Ok(Flow::Later(Box::pin(async move {
                child.dispose().await;
                Ok(None)
            })))
        })
        .unwrap();
        let removed = Count::default();
        let r = removed.clone();
        let fiber = root
            .plugin(
                &plugin_fn("", Inject::default(), move |ctx, _| {
                    let r = r.clone();
                    ctx.on(move |_: &CustomEvent| {
                        r.hit();
                        Ok(Flow::Pass)
                    })?;
                    Ok(())
                }),
                Value::Null,
            )
            .unwrap();
        *child.borrow_mut() = Some(fiber.clone());
        settled(&fiber).await.unwrap();

        root.serial(&CustomEvent).await.unwrap();
        assert_eq!(removed.get(), 0);
    });
}

#[test]
fn waterfall_continues_past_a_removed_listener() {
    kernel(|| async {
        let root = Context::new();
        let slot: Rc<RefCell<Option<Disposer>>> = Rc::default();
        let s = slot.clone();
        root.on_chain(move |e: &TestWaterfall, next| {
            s.borrow().as_ref().unwrap().fire();
            e.0 + next()
        })
        .unwrap();
        let removed = Count::default();
        let r = removed.clone();
        *slot.borrow_mut() = Some(
            root.on_chain(move |e: &TestWaterfall, next| {
                r.hit();
                e.0 + next()
            })
            .unwrap(),
        );
        let remaining = Count::default();
        let r = remaining.clone();
        root.on_chain(move |e: &TestWaterfall, next| {
            r.hit();
            e.0 + next()
        })
        .unwrap();
        let terminal = Count::default();
        let t = terminal.clone();

        assert_eq!(
            root.waterfall(&TestWaterfall(1), move || {
                t.hit();
                2
            }),
            4
        );
        assert_eq!(removed.get(), 0);
        assert_eq!(remaining.get(), 1);
        assert_eq!(terminal.get(), 1);
    });
}

#[test]
fn waterfall_defers_added_listeners_until_the_next_dispatch() {
    kernel(|| async {
        let root = Context::new();
        let added = Count::default();
        let (r, a) = (root.clone(), added.clone());
        root.on_chain(move |_: &TestWaterfall, next| {
            let a = a.clone();
            r.on_chain(move |e: &TestWaterfall, next| {
                a.hit();
                e.0 + next()
            })
            .unwrap();
            next()
        })
        .unwrap();

        assert_eq!(root.waterfall(&TestWaterfall(1), || 2), 2);
        assert_eq!(added.get(), 0);
        assert_eq!(root.waterfall(&TestWaterfall(1), || 2), 3);
        assert_eq!(added.get(), 1);
    });
}

#[test]
fn waterfall_continues_after_a_recursive_dispatch_has_consumed_a_once_listener() {
    kernel(|| async {
        let root = Context::new();
        let nested = Rc::new(Cell::new(false));
        let r = root.clone();
        root.on_chain(move |e: &TestWaterfall, next| {
            if !nested.get() {
                nested.set(true);
                r.waterfall(&TestWaterfall(e.0), || 2);
            }
            next()
        })
        .unwrap();
        // (`ctx.once()` of a chain, made as Cordis makes `once`: a listener that takes itself away, then is heard)
        let once = Count::default();
        let slot: Rc<RefCell<Option<Disposer>>> = Rc::default();
        let (s, o) = (slot.clone(), once.clone());
        *slot.borrow_mut() = Some(
            root.on_chain(move |e: &TestWaterfall, next| {
                if let Some(dispose) = s.borrow_mut().take() {
                    dispose.fire();
                }
                o.hit();
                e.0 + next()
            })
            .unwrap(),
        );
        root.on_chain(|e: &TestWaterfall, next| e.0 + next())
            .unwrap();

        assert_eq!(root.waterfall(&TestWaterfall(1), || 2), 3);
        assert_eq!(once.get(), 1);
    });
}

#[test]
fn internal_update_continues_past_a_removed_fiber_listener() {
    kernel(|| async {
        let root = Context::new();
        let removed = Count::default();
        let remaining = Count::default();
        let loaded: Seen<Value> = Seen::default();
        let (rm, rn, l) = (removed.clone(), remaining.clone(), loaded.clone());
        let child = root
            .plugin(
                &plugin_fn("", Inject::default(), move |ctx, config| {
                    l.push(config["n"].clone());
                    let slot: Rc<RefCell<Option<Disposer>>> = Rc::default();
                    let s = slot.clone();
                    ctx.on_update(move |_, _, next| {
                        s.borrow().as_ref().unwrap().fire();
                        next()
                    })?;
                    let rm = rm.clone();
                    *slot.borrow_mut() = Some(ctx.on_update(move |_, _, next| {
                        rm.hit();
                        next()
                    })?);
                    let rn = rn.clone();
                    ctx.on_update(move |_, _, next| {
                        rn.hit();
                        next()
                    })?;
                    Ok(())
                }),
                json!({"n": 0}),
            )
            .unwrap();
        settled(&child).await.unwrap();

        child.update(json!({"n": 1})).wait().await.unwrap();
        settled(&child).await.unwrap();
        assert_eq!(removed.get(), 0);
        assert_eq!(remaining.get(), 1);
        assert_eq!(loaded.all(), [json!(0), json!(1)]);
    });
}

#[test]
fn ctx_parallel() {
    kernel(|| async {
        let root = Context::new();
        root.parallel(&CustomEvent).await.unwrap();
        let callback = Count::default();
        let throws = Rc::new(Cell::new(false));
        let (c, t) = (callback.clone(), throws.clone());
        root.on(move |_: &CustomEvent| {
            c.hit();
            if t.get() {
                anyhow::bail!("test");
            }
            Ok(Flow::Pass)
        })
        .unwrap();

        root.parallel(&CustomEvent).await.unwrap();
        assert_eq!(callback.get(), 1);
        // (sent with `new Session(false)` the listener is not heard, with `new Session(true)` it is: not expressible,
        // see the top of this file)

        // a rejecting listener must not short-circuit the others
        let done = Rc::new(Cell::new(false));
        let d = done.clone();
        let dispose = root
            .on(move |_: &CustomEvent| {
                let d = d.clone();
                Ok(Flow::Later(Box::pin(async move {
                    sleep(0).await;
                    d.set(true);
                    anyhow::bail!("async")
                })))
            })
            .unwrap();
        throws.set(true);
        let error = root.parallel(&CustomEvent).await.unwrap_err();
        assert_eq!(
            first_line(&error),
            format!(
                "one or more listeners of event {} failed",
                std::any::type_name::<CustomEvent>()
            )
        );
        let mut members = messages(&error);
        members.sort();
        assert_eq!(members, ["async", "test"]);
        assert!(done.get());
        dispose.fire();
    });
}

#[test]
fn ctx_emit() {
    kernel(|| async {
        let root = Context::new();
        root.emit(&CustomEvent).unwrap();
        let callback = Count::default();
        let throws = Rc::new(Cell::new(false));
        let (c, t) = (callback.clone(), throws.clone());
        root.on(move |_: &CustomEvent| {
            c.hit();
            if t.get() {
                anyhow::bail!("test");
            }
            Ok(Flow::Pass)
        })
        .unwrap();

        root.emit(&CustomEvent).unwrap();
        assert_eq!(callback.get(), 1);
        // (sent with a `Session` the filter refuses, and one it lets through: not expressible, see the top of this
        // file)

        throws.set(true);
        assert!(root.emit(&CustomEvent).is_err());
    });
}

#[test]
fn ctx_emit_runs_every_listener_and_throws_synchronous_errors_together() {
    kernel(|| async {
        let root = Context::new();
        root.on(|_: &CustomEvent| -> anyhow::Result<Flow<Value>> { anyhow::bail!("foo") })
            .unwrap();
        let (callback, _) = counter(&root);
        root.on(|_: &CustomEvent| -> anyhow::Result<Flow<Value>> { anyhow::bail!("bar") })
            .unwrap();
        let error = root.emit(&CustomEvent).unwrap_err();
        assert_eq!(
            first_line(&error),
            format!(
                "one or more listeners of event {} failed",
                std::any::type_name::<CustomEvent>()
            )
        );
        assert_eq!(messages(&error), ["foo", "bar"]);
        assert_eq!(callback.get(), 1);
    });
}

#[test]
fn ctx_emit_logs_asynchronous_errors_of_listeners() {
    let (logs, _guard) = capture_logs();
    kernel(|| async {
        let root = Context::new();
        let fiber = root
            .plugin(
                &plugin_fn("listener", Inject::default(), |ctx, _| {
                    ctx.on(|_: &CustomEvent| {
                        Ok(Flow::Later(Box::pin(async { anyhow::bail!("async") })))
                    })?;
                    Ok(())
                }),
                Value::Null,
            )
            .unwrap();
        settled(&fiber).await.unwrap();
        // (no rejection is left unhandled in Rust: what a listener leaves to run is run by the kernel)
        assert!(root.emit(&CustomEvent).is_ok());
        settle().await;
        assert_eq!(logs.errors(), ["a listener failed: async"]);
        assert_eq!(logs.all()[0].fiber, Some(fiber.name()));
    });
}

/// What a listener of `answering` is to answer next; none is no answer.
type Answer = Rc<RefCell<Option<anyhow::Result<Flow<Value>>>>>;

/// A listener whose answer can be changed (`mock.fn()` and `mockImplementation`).
fn answering(root: &Context) -> (Count, Answer) {
    let callback = Count::default();
    let answer: Answer = Rc::default();
    let (c, a) = (callback.clone(), answer.clone());
    root.on(move |_: &CustomEvent| {
        c.hit();
        match &*a.borrow() {
            None | Some(Ok(Flow::Pass)) => Ok(Flow::Pass),
            Some(Ok(Flow::Reply(v))) => Ok(Flow::Reply(v.clone())),
            Some(Err(e)) => Err(anyhow::anyhow!("{e}")),
            Some(Ok(Flow::Later(_))) => unreachable!(),
        }
    })
    .unwrap();
    (callback, answer)
}

#[test]
fn ctx_serial() {
    kernel(|| async {
        let root = Context::new();
        let r = root.clone();
        start(async move { r.serial(&CustomEvent).await });
        let (callback, answer) = answering(&root);

        let r = root.clone();
        start(async move { r.serial(&CustomEvent).await });
        assert_eq!(callback.get(), 1);
        // (sent with a `Session` the filter refuses, and one it lets through: not expressible, see the top of this
        // file)

        let last = Count::default();
        let l = last.clone();
        root.on(move |_: &CustomEvent| {
            l.hit();
            Ok(Flow::Reply(json!("last")))
        })
        .unwrap();
        // (`null` is no answer)
        *answer.borrow_mut() = Some(Ok(Flow::Pass));
        assert_eq!(
            root.serial(&CustomEvent).await.unwrap(),
            Some(json!("last"))
        );
        *answer.borrow_mut() = Some(Ok(Flow::Reply(json!(false))));
        assert_eq!(root.serial(&CustomEvent).await.unwrap(), Some(json!(false)));
        assert_eq!(last.get(), 1);

        *answer.borrow_mut() = Some(Err(anyhow::anyhow!("message")));
        assert_eq!(
            root.serial(&CustomEvent).await.unwrap_err().to_string(),
            "message"
        );
    });
}

#[test]
fn ctx_bail() {
    kernel(|| async {
        let root = Context::new();
        root.bail(&CustomEvent).unwrap();
        let (callback, answer) = answering(&root);

        root.bail(&CustomEvent).unwrap();
        assert_eq!(callback.get(), 1);
        // (sent with a `Session` the filter refuses, and one it lets through: not expressible, see the top of this
        // file)

        let last = Count::default();
        let l = last.clone();
        root.on(move |_: &CustomEvent| {
            l.hit();
            Ok(Flow::Reply(json!("last")))
        })
        .unwrap();
        *answer.borrow_mut() = Some(Ok(Flow::Pass));
        assert_eq!(root.bail(&CustomEvent).unwrap(), Some(json!("last")));
        *answer.borrow_mut() = Some(Ok(Flow::Reply(json!(false))));
        assert_eq!(root.bail(&CustomEvent).unwrap(), Some(json!(false)));
        assert_eq!(last.get(), 1);

        *answer.borrow_mut() = Some(Err(anyhow::anyhow!("message")));
        assert_eq!(root.bail(&CustomEvent).unwrap_err().to_string(), "message");
    });
}

#[test]
fn ctx_waterfall() {
    kernel(|| async {
        let root = Context::new();
        let chained = |root: &Context, accepts: bool| {
            let calls = Count::default();
            let c = calls.clone();
            root.on_chain(move |e: &TestWaterfall, next| {
                c.hit();
                if accepts { e.0 } else { e.0 + next() }
            })
            .unwrap();
            calls
        };
        let cb1 = chained(&root, false);
        let cb2 = chained(&root, false);

        assert_eq!(root.waterfall(&TestWaterfall(1), || 2), 4);
        assert_eq!(cb1.get(), 1);
        assert_eq!(cb2.get(), 1);
        cb1.reset();
        cb2.reset();

        let cb3 = chained(&root, true);
        let cb4 = chained(&root, false);
        assert_eq!(root.waterfall(&TestWaterfall(1), || 2), 3);
        assert_eq!(cb1.get(), 1);
        assert_eq!(cb2.get(), 1);
        assert_eq!(cb3.get(), 1);
        assert_eq!(cb4.get(), 0);
    });
}

#[test]
fn ctx_waterfall_supports_nested_async_calls() {
    kernel(|| async {
        let root = Context::new();
        let terminal = Count::default();
        let callback = Count::default();
        let (r, t, c) = (root.clone(), terminal.clone(), callback.clone());
        root.on_chain(move |e: &TestAsyncWaterfall, next| {
            c.hit();
            let (value, r, t) = (e.0, r.clone(), t.clone());
            // (`await next()`: `next` is called now, and what it gives is waited for)
            let result = next();
            Box::pin(async move {
                let result = result.await;
                if value == 1 {
                    return result
                        + r.waterfall(&TestAsyncWaterfall(2), move || {
                            t.hit();
                            Box::pin(async { 2 })
                        })
                        .await;
                }
                result
            })
        })
        .unwrap();

        let t = terminal.clone();
        let value = root
            .waterfall(&TestAsyncWaterfall(1), move || {
                t.hit();
                Box::pin(async { 2 })
            })
            .await;
        assert_eq!(value, 4);
        assert_eq!(callback.get(), 2);
        assert_eq!(terminal.get(), 2);
    });
}

/// A plugin that notes the `n` of each config its listener of `internal/update` is handed, and passes it on.
fn noting_updates(calls: &Seen<Value>) -> Rc<dyn sturnus_kernel::Plugin> {
    let calls = calls.clone();
    plugin_fn("", Inject::default(), move |ctx, _| {
        let calls = calls.clone();
        ctx.on_update(move |_, config, next| {
            calls.push(config["n"].clone());
            next()
        })?;
        Ok(())
    })
}

#[test]
fn internal_update_does_not_accumulate_across_reloads() {
    kernel(|| async {
        let root = Context::new();
        let calls: Seen<Value> = Seen::default();
        let fiber = root
            .plugin(&noting_updates(&calls), json!({"n": 0}))
            .unwrap();

        settled(&fiber).await.unwrap();
        for n in 1..=3 {
            fiber.update(json!({ "n": n })).wait().await.unwrap();
            settled(&fiber).await.unwrap();
        }
        assert_eq!(calls.all(), [json!(1), json!(2), json!(3)]);
    });
}

#[test]
fn internal_update_can_be_disposed_explicitly() {
    kernel(|| async {
        let root = Context::new();
        let calls: Seen<Value> = Seen::default();
        let slot: Rc<RefCell<Option<Disposer>>> = Rc::default();
        let (c, s) = (calls.clone(), slot.clone());
        let fiber = root
            .plugin(
                &plugin_fn("", Inject::default(), move |ctx, _| {
                    let c = c.clone();
                    *s.borrow_mut() = Some(ctx.on_update(move |_, config, next| {
                        c.push(config["n"].clone());
                        next()
                    })?);
                    Ok(())
                }),
                json!({"n": 0}),
            )
            .unwrap();

        settled(&fiber).await.unwrap();
        slot.borrow().as_ref().unwrap().fire();
        fiber.update(json!({"n": 1})).wait().await.unwrap();
        assert_eq!(calls.all(), Vec::<Value>::new());
    });
}

#[test]
fn internal_update_runs_prepended_listeners_first() {
    kernel(|| async {
        let root = Context::new();
        let order: Seen<String> = Seen::default();
        let dispose: Rc<RefCell<Option<sturnus_kernel::Disposer>>> = Rc::default();
        let (o, d) = (order.clone(), dispose.clone());
        let fiber = root
            .plugin(
                &plugin_fn("", Inject::default(), move |ctx, _| {
                    let listen = |name: &'static str, prepend: bool| {
                        let o = o.clone();
                        ctx.on_update_with(prepend, move |_, _, next| {
                            o.push(name.to_string());
                            next()
                        })
                    };
                    listen("a", false)?;
                    *d.borrow_mut() = Some(listen("b", true)?);
                    listen("c", false)?;
                    listen("d", true)?;
                    Ok(())
                }),
                json!({"n": 0}),
            )
            .unwrap();

        settled(&fiber).await.unwrap();
        fiber.update(json!({"n": 1})).wait().await.unwrap();
        settled(&fiber).await.unwrap();
        assert_eq!(order.all(), ["d", "b", "a", "c"]);

        order.clear();
        dispose.borrow_mut().take().unwrap().fire();
        fiber.update(json!({"n": 2})).wait().await.unwrap();
        settled(&fiber).await.unwrap();
        assert_eq!(order.all(), ["d", "a", "c"]);
        root.fiber().dispose().await;
    });
}

#[test]
#[ignore = "the API cannot express it: a listener of `internal/update` is a fiber's own (`Context::on_update`); there is none for every fiber (`{ global: true }`)"]
fn internal_update_global_listeners_are_not_tied_to_a_child_fiber_reload() {
    // Cordis: a global listener put on the root hears the updates of a child fiber as its own listener does, and is
    // not put again when the child reloads: both note [1, 2].
    unimplemented!("a global listener of `internal/update`");
}
