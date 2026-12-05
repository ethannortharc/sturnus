//! Fibers: when they load, unload and load anew. The first tests are Cordis's own (`tests/fiber.spec.ts`), by name;
//! the rest of that file's cases follow the kernel's own tests, case by case.

mod common;

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use common::{
    Count, Latch, Log, Seen, advance, capture_logs, checked, failure, kernel, settle, settled,
    sleep, start,
};
use futures::FutureExt;
use serde_json::{Value, json};
use sturnus_kernel::{
    Context, Disposer, Event, FiberOptions, FiberState, Flow, Inject, Issue, KernelError,
    StatusEvent, ValidationError, plugin_async, plugin_fn,
};

/// A plugin that takes a second to set up and a second to take down.
fn slow(inject: &[&str]) -> Rc<dyn sturnus_kernel::Plugin> {
    plugin_async(
        "",
        Inject::new(inject.iter().copied()),
        |ctx, _| async move {
            sleep(1000).await;
            ctx.fiber().defer(Disposer::new_async(|| sleep(1000)))?;
            Ok(())
        },
    )
}

#[test]
fn inertia_lock_1() {
    kernel(|| async {
        let root = Context::new();
        let dispose = root.provide("foo", Arc::new(1)).unwrap();
        let fiber = root.plugin(&slow(&["foo"]), Value::Null).unwrap();
        advance(400).await; // 400
        assert_eq!(fiber.state(), FiberState::Loading);
        dispose.fire();
        advance(400).await; // 800
        assert_eq!(fiber.state(), FiberState::Loading);
        advance(400).await; // 1200
        assert_eq!(fiber.state(), FiberState::Unloading);
        root.provide("foo", Arc::new(1)).unwrap();
        advance(1000).await; // 2200
        assert_eq!(fiber.state(), FiberState::Loading);
        advance(1000).await; // 3200
        assert_eq!(fiber.state(), FiberState::Active);
    });
}

#[test]
fn inertia_lock_2() {
    kernel(|| async {
        let root = Context::new();
        let dispose = root.provide("foo", Arc::new(1)).unwrap();
        let fiber = root.plugin(&slow(&["foo"]), Value::Null).unwrap();
        advance(400).await; // 400
        assert_eq!(fiber.state(), FiberState::Loading);
        dispose.fire();
        advance(400).await; // 800
        assert_eq!(fiber.state(), FiberState::Loading);
        root.provide("foo", Arc::new(2)).unwrap();
        advance(400).await; // 1200
        // (a new providing from the same provider still supersedes the old load)
        assert_eq!(fiber.state(), FiberState::Unloading);
        advance(1000).await; // 2200
        assert_eq!(fiber.state(), FiberState::Loading);
        advance(1000).await; // 3200
        assert_eq!(fiber.state(), FiberState::Active);
        assert_eq!(*fiber.ctx().unwrap().get::<i32>("foo").unwrap(), 2);
    });
}

#[test]
fn inertia_lock_3() {
    kernel(|| async {
        let root = Context::new();
        let provider = root
            .plugin(
                &plugin_fn("foo", Inject::default(), |ctx, _| {
                    ctx.provide("foo", Arc::new(1))?;
                    Ok(())
                }),
                Value::Null,
            )
            .unwrap();
        provider.settled().await.unwrap();
        let fiber = root.plugin(&slow(&["foo"]), Value::Null).unwrap();
        advance(400).await; // 400
        assert_eq!(fiber.state(), FiberState::Loading);
        advance(600).await; // 1000
        assert_eq!(fiber.state(), FiberState::Active);
        let p = provider.clone();
        let task = tokio::task::spawn_local(async move { p.dispose().await });
        advance(1000).await; // 2000
        task.await.unwrap();
        assert_eq!(fiber.state(), FiberState::Pending);
        assert_eq!(provider.state(), FiberState::Disposed);
    });
}

struct Ping;
impl Event for Ping {
    type Reply = ();
}

#[test]
fn a_plugin_that_fails_is_failed_and_what_it_set_up_is_undone() {
    kernel(|| async {
        let root = Context::new();
        let heard = Rc::new(Cell::new(0));
        let h = heard.clone();
        let plugin = plugin_fn("flaky", Inject::default(), move |ctx, config| {
            let h = h.clone();
            ctx.listen(move |_: &Ping| h.set(h.get() + 1))?;
            if config["foo"] != json!(true) {
                anyhow::bail!("component error");
            }
            Ok(())
        });
        let fiber = root.plugin(&plugin, Value::Null).unwrap();
        let failure = fiber.settled().await.unwrap_err();
        assert_eq!(failure.to_string(), "component error");
        assert_eq!(fiber.state(), FiberState::Failed);
        root.emit(&Ping).unwrap();
        assert_eq!(heard.get(), 0); // (the listener it had put is gone)
        // (a failed fiber recovers by a new config)
        fiber.update(json!({"foo": true})).wait().await.unwrap();
        fiber.settled().await.unwrap();
        assert_eq!(fiber.state(), FiberState::Active);
        root.emit(&Ping).unwrap();
        assert_eq!(heard.get(), 1);
    });
}

#[test]
fn what_a_fiber_set_up_is_undone_in_reverse_and_with_it_the_fibers_put_inside() {
    kernel(|| async {
        let root = Context::new();
        let log = Log::default();
        let l = log.clone();
        let inner = {
            let l = log.clone();
            plugin_fn("inner", Inject::default(), move |ctx, _| {
                l.push("inner up");
                let l = l.clone();
                ctx.defer(move || l.push("inner down"))?;
                Ok(())
            })
        };
        let outer = plugin_fn("outer", Inject::default(), move |ctx, _| {
            l.push("outer up");
            for n in 1..=2 {
                let l = l.clone();
                ctx.defer(move || l.push(format!("outer down {n}")))?;
            }
            ctx.plugin(&inner, Value::Null)?;
            Ok(())
        });
        let fiber = root.plugin(&outer, Value::Null).unwrap();
        fiber.settled().await.unwrap();
        settle().await;
        assert_eq!(log.take(), ["outer up", "inner up"]);
        assert_eq!(root.plugins().len(), 2);
        fiber.dispose().await;
        // (started in reverse, and not waited for one after another: what is done at once is done before the fiber
        // inside, whose taking down is a phase of its own)
        assert_eq!(log.take(), ["outer down 2", "outer down 1", "inner down"]);
        assert_eq!(fiber.state(), FiberState::Disposed);
        assert_eq!(root.plugins().len(), 0);
        assert_eq!(
            fiber.ctx().unwrap().defer(|| {}).unwrap_err(),
            KernelError::InactiveEffect
        );
    });
}

#[test]
fn a_fiber_waits_for_what_it_needs_and_is_loaded_anew_when_that_is_replaced() {
    kernel(|| async {
        let root = Context::new();
        let log = Log::default();
        let l = log.clone();
        let user = plugin_fn("user", Inject::new(["db"]), move |ctx, _| {
            let v = ctx.get::<String>("db")?;
            l.push(format!("up with {v}"));
            let l = l.clone();
            ctx.defer(move || l.push(format!("down from {v}")))?;
            Ok(())
        });
        let fiber = root.plugin(&user, Value::Null).unwrap();
        settle().await;
        assert_eq!(fiber.state(), FiberState::Pending);
        let first = root.provide("db", Arc::new("one".to_string())).unwrap();
        fiber.settled().await.unwrap();
        assert_eq!(
            (fiber.state(), log.take()),
            (FiberState::Active, vec!["up with one".to_string()])
        );
        first.dispose().await;
        assert_eq!(
            (fiber.state(), log.take()),
            (FiberState::Pending, vec!["down from one".to_string()])
        );
        root.provide("db", Arc::new("two".to_string())).unwrap();
        fiber.settled().await.unwrap();
        assert_eq!(log.take(), ["up with two"]);
        // (what the fiber it was put in provides itself, a plugin may use without saying so: it cannot outlive it.
        // What another plugin provides is had only where the fiber says it needs it)
        let cache = root
            .plugin(
                &plugin_fn("cache", Inject::default(), |ctx, _| {
                    ctx.provide("cache", Arc::new(1))?;
                    Ok(())
                }),
                Value::Null,
            )
            .unwrap();
        cache.settled().await.unwrap();
        let seen = Log::default();
        let s = seen.clone();
        let other = root
            .plugin(
                &plugin_fn("other", Inject::default(), move |ctx, _| {
                    s.push(format!(
                        "{:?}",
                        ctx.get::<String>("db").map(|v| v.to_string())
                    ));
                    s.push(format!("{:?}", ctx.get::<i32>("cache").map(|v| *v)));
                    Ok(())
                }),
                Value::Null,
            )
            .unwrap();
        other.settled().await.unwrap();
        assert_eq!(
            seen.take(),
            [
                "Ok(\"two\")",
                "Err(Access(\"cannot get property \\\"cache\\\" without inject\"))"
            ]
        );
        assert_eq!(*root.get::<i32>("cache").unwrap(), 1); // (the root is no plugin's: it may use what is there)
        // (a plugin that panics has failed; nothing is left waiting on it)
        let wild = root
            .plugin(
                &plugin_fn("wild", Inject::default(), |_, _| panic!("boom")),
                Value::Null,
            )
            .unwrap();
        assert_eq!(
            wild.settled().await.unwrap_err().to_string(),
            "the plugin panicked: boom"
        );
        assert_eq!(wild.state(), FiberState::Failed);
    });
}

#[test]
fn a_provider_is_taken_down_only_after_those_that_use_it() {
    kernel(|| async {
        let root = Context::new();
        let log = Log::default();
        let l = log.clone();
        let provider = plugin_fn("provider", Inject::default(), move |ctx, _| {
            ctx.provide("db", Arc::new(7))?;
            let l = l.clone();
            ctx.defer(move || l.push("provider down"))?;
            Ok(())
        });
        let l = log.clone();
        let user = plugin_async("user", Inject::new(["db"]), move |ctx, _| {
            let l = l.clone();
            async move {
                let c = ctx.clone();
                ctx.fiber().defer(Disposer::new_async(move || async move {
                    sleep(500).await;
                    // (the service is still there while its user cleans up)
                    l.push(format!(
                        "user down, db still {}",
                        c.get::<i32>("db").map(|v| *v).unwrap_or(-1)
                    ));
                }))?;
                Ok(())
            }
        });
        let p = root.plugin(&provider, Value::Null).unwrap();
        let u = root.plugin(&user, Value::Null).unwrap();
        p.settled().await.unwrap();
        u.settled().await.unwrap();
        assert_eq!(u.state(), FiberState::Active);
        let task = tokio::task::spawn_local(async move { p.dispose().await });
        advance(600).await;
        task.await.unwrap();
        assert_eq!(log.take(), ["user down, db still 7", "provider down"]);
        assert_eq!(u.state(), FiberState::Pending);
    });
}

#[test]
fn a_new_config_restarts_the_fiber_unless_it_takes_it_itself() {
    kernel(|| async {
        let root = Context::new();
        let log = Log::default();
        let l = log.clone();
        let plain = plugin_fn("plain", Inject::default(), move |ctx, config| {
            l.push(format!("up {config}"));
            let l = l.clone();
            ctx.defer(move || l.push("down"))?;
            Ok(())
        });
        let fiber = root.plugin(&plain, json!(1)).unwrap();
        fiber.settled().await.unwrap();
        fiber.update(json!(2)).wait().await.unwrap();
        fiber.settled().await.unwrap();
        assert_eq!(log.take(), ["up 1", "down", "up 2"]);
        assert_eq!(fiber.config(), json!(2));
        // (one that takes the config itself is not restarted)
        let l = log.clone();
        let keen = plugin_fn("keen", Inject::default(), move |ctx, config| {
            l.push(format!("up {config}"));
            let l = l.clone();
            ctx.on_update(move |_, config, _next| {
                l.push(format!("took {config}"));
                Box::pin(async { Ok(()) })
            })?;
            Ok(())
        });
        let fiber = root.plugin(&keen, json!("a")).unwrap();
        fiber.settled().await.unwrap();
        fiber.update(json!("b")).wait().await.unwrap();
        fiber.settled().await.unwrap();
        assert_eq!(log.take(), ["up \"a\"", "took \"b\""]);
        assert_eq!(fiber.state(), FiberState::Active);
        // (of updates that come together, the last is taken and the earlier are told so)
        let (first, second) = (fiber.update(json!("c")), fiber.update(json!("d")));
        assert_eq!(first.wait().await, Ok(()));
        assert_eq!(second.wait().await, Ok(()));
        fiber.settled().await.unwrap();
        assert_eq!(log.take(), ["took \"c\"", "took \"d\""]);
    });
}

#[test]
fn a_config_the_plugin_does_not_take_is_refused_and_the_fiber_goes_on() {
    struct Strict;
    impl sturnus_kernel::Plugin for Strict {
        fn name(&self) -> &str {
            "strict"
        }
        fn config(&self, config: Value) -> Result<Value, ValidationError> {
            if config["port"].is_u64() {
                Ok(config)
            } else {
                Err(ValidationError::at("expected a number", &["port"]))
            }
        }
        fn apply(
            &self,
            _ctx: Context,
            _config: Value,
        ) -> sturnus_kernel::LocalBoxFuture<anyhow::Result<()>> {
            Box::pin(async { Ok(()) })
        }
    }
    kernel(|| async {
        let root = Context::new();
        let plugin: Rc<dyn sturnus_kernel::Plugin> = Rc::new(Strict);
        let fiber = root.plugin(&plugin, json!({"port": 1})).unwrap();
        fiber.settled().await.unwrap();
        let refused = fiber.update(json!({"port": "x"})).wait().await.unwrap_err();
        assert_eq!(
            refused.to_string(),
            "invalid config:\n  - expected a number (at port)"
        );
        assert_eq!(
            (fiber.state(), fiber.config()),
            (FiberState::Active, json!({"port": 1}))
        );
        // (one started with a config it does not take has failed, and says why)
        let bad = root.plugin(&plugin, json!({})).unwrap();
        assert!(
            bad.settled()
                .await
                .unwrap_err()
                .to_string()
                .starts_with("invalid config:")
        );
        assert_eq!(bad.state(), FiberState::Failed);
    });
}

#[test]
fn a_service_of_a_name_is_another_one_where_it_is_isolated() {
    kernel(|| async {
        let root = Context::new();
        root.provide("foo", Arc::new("outer".to_string())).unwrap();
        let apart = root.isolate("foo");
        assert!(apart.get::<String>("foo").is_err()); // (none is provided there yet)
        apart.provide("foo", Arc::new("inner".to_string())).unwrap();
        assert_eq!(*apart.get::<String>("foo").unwrap(), "inner");
        assert_eq!(*root.get::<String>("foo").unwrap(), "outer");
        let seen = Log::default();
        let s = seen.clone();
        let reader = plugin_fn("reader", Inject::new(["foo"]), move |ctx, _| {
            s.push(ctx.get::<String>("foo")?.to_string());
            Ok(())
        });
        root.plugin(&reader, Value::Null)
            .unwrap()
            .settled()
            .await
            .unwrap();
        apart
            .plugin(&reader, Value::Null)
            .unwrap()
            .settled()
            .await
            .unwrap();
        assert_eq!(seen.take(), ["outer", "inner"]);
        // (the same name cannot be provided twice in one place)
        let twice = root
            .provide("foo", Arc::new("again".to_string()))
            .unwrap_err();
        assert_eq!(
            twice,
            KernelError::Other("service \"foo\" has been registered at <root>".into())
        );
    });
}

struct Ask(i32);
impl Event for Ask {
    type Reply = i32;
}

#[test]
fn events_are_heard_in_order_in_five_ways() {
    kernel(|| async {
        let root = Context::new();
        let log = Log::default();
        let l = log.clone();
        root.on(move |e: &Ask| {
            l.push("first");
            Ok(if e.0 > 10 {
                Flow::Reply(e.0 * 2)
            } else {
                Flow::Pass
            })
        })
        .unwrap();
        let l = log.clone();
        root.on(move |e: &Ask| {
            l.push("second");
            let n = e.0;
            Ok(Flow::Later(Box::pin(async move {
                sleep(10).await;
                Ok(Some(n + 1))
            })))
        })
        .unwrap();
        let l = log.clone();
        root.on_with(
            sturnus_kernel::EventOptions {
                prepend: true,
                global: false,
            },
            move |_: &Ask| {
                l.push("zeroth");
                Ok(Flow::Pass)
            },
        )
        .unwrap();
        assert_eq!(root.bail(&Ask(20)).unwrap(), Some(40));
        assert_eq!(log.take(), ["zeroth", "first"]);
        assert_eq!(root.bail(&Ask(1)).unwrap(), None); // (what is only promised is passed over)
        log.take();
        let c = root.clone();
        let task = tokio::task::spawn_local(async move { c.serial(&Ask(1)).await.unwrap() });
        advance(20).await;
        assert_eq!(task.await.unwrap(), Some(2));
        assert_eq!(log.take(), ["zeroth", "first", "second"]);
        let c = root.clone();
        let task = tokio::task::spawn_local(async move { c.parallel(&Ask(1)).await.is_ok() });
        advance(20).await;
        assert!(task.await.unwrap());
        root.emit(&Ask(1)).unwrap();
        assert_eq!(log.take().len(), 6);
        // (a chain: each stands in the way of what would be done)
        #[derive(Clone)]
        struct Price(i32);
        impl Event for Price {
            type Reply = i32;
        }
        root.on_chain(|p: &Price, next| next() + p.0).unwrap();
        root.on_chain(|_: &Price, next| next() * 2).unwrap();
        assert_eq!(root.waterfall(&Price(5), || 100), 205);
        // (a listener that fails does not stop the others, and the sender is told)
        root.on(|_: &Ping| -> anyhow::Result<Flow<()>> { anyhow::bail!("deaf") })
            .unwrap();
        let heard = Rc::new(Cell::new(false));
        let h = heard.clone();
        root.listen(move |_: &Ping| h.set(true)).unwrap();
        let failed = root.emit(&Ping).unwrap_err();
        assert_eq!((failed.errors.len(), heard.get()), (1, true));
        // (heard once, then no more)
        let n = Rc::new(Cell::new(0));
        let m = n.clone();
        struct Tick;
        impl Event for Tick {
            type Reply = ();
        }
        root.once(move |_: &Tick| {
            m.set(m.get() + 1);
            Ok(Flow::Pass)
        })
        .unwrap();
        root.emit(&Tick).unwrap();
        root.emit(&Tick).unwrap();
        assert_eq!(n.get(), 1);
    });
}

#[test]
fn the_root_disposed_is_empty_and_ready_again() {
    kernel(|| async {
        let root = Context::new();
        let log = Log::default();
        let l = log.clone();
        let p = plugin_fn("p", Inject::default(), move |ctx, _| {
            ctx.provide("svc", Arc::new(1))?;
            let l = l.clone();
            ctx.defer(move || l.push("down"))?;
            Ok(())
        });
        let fiber = root.plugin(&p, Value::Null).unwrap();
        fiber.settled().await.unwrap();
        assert!(root.has("svc"));
        root.fiber().dispose().await;
        assert_eq!(
            (
                log.take(),
                fiber.state(),
                root.has("svc"),
                root.plugins().len()
            ),
            (vec!["down".to_string()], FiberState::Disposed, false, 0)
        );
        assert_eq!(root.fiber().state(), FiberState::Active);
        root.plugin(&p, Value::Null)
            .unwrap()
            .settled()
            .await
            .unwrap();
        assert!(root.has("svc"));
    });
}

#[test]
fn a_plugin_replaced_goes_on_as_the_new_one() {
    kernel(|| async {
        let root = Context::new();
        let log = Log::default();
        let make = |tag: &'static str, log: Log| {
            plugin_fn("svc", Inject::default(), move |ctx, _| {
                log.push(format!("up {tag}"));
                let log = log.clone();
                ctx.defer(move || log.push(format!("down {tag}")))?;
                Ok(())
            })
        };
        let (old, new) = (make("old", log.clone()), make("new", log.clone()));
        let fiber = root.plugin(&old, Value::Null).unwrap();
        fiber.settled().await.unwrap();
        let moved = root.replace(&old, &new);
        assert_eq!(moved.len(), 1);
        fiber.settled().await.unwrap();
        assert_eq!(log.take(), ["up old", "down old", "up new"]);
        // (put somewhere from now on, the old one is the new one)
        root.plugin(&old, Value::Null)
            .unwrap()
            .settled()
            .await
            .unwrap();
        assert_eq!(log.take(), ["up new"]);
        assert!(root.has_plugin(&old) && root.has_plugin(&new));
    });
}

#[test]
fn what_is_said_to_a_service_is_merged_from_the_outside_in() {
    kernel(|| async {
        let root = Context::new();
        root.provide("http", Arc::new(())).unwrap();
        let seen = Rc::new(std::cell::RefCell::new(Value::Null));
        let s = seen.clone();
        let user = plugin_fn(
            "user",
            Inject::default().with("http", json!({"timeout": 5, "base": "a"})),
            move |ctx, _| {
                *s.borrow_mut() = Value::Object(
                    ctx.intercept("http", json!({"timeout": 9}))
                        .intercepted("http"),
                );
                Ok(())
            },
        );
        root.intercept("http", json!({"proxy": "p", "base": "b"}))
            .plugin(&user, Value::Null)
            .unwrap()
            .settled()
            .await
            .unwrap();
        assert_eq!(
            *seen.borrow(),
            json!({"timeout": 9, "base": "b", "proxy": "p"})
        );
    });
}

// ---------- the rest of Cordis's `tests/fiber.spec.ts`, case by case ----------

/// Cordis's `event` of the tests (`'custom-event'`).
struct CustomEvent;
impl Event for CustomEvent {
    type Reply = ();
}

#[test]
fn component_error() {
    let (logs, _guard) = capture_logs();
    kernel(|| async {
        let root = Context::new();
        let callback = Count::default();
        let c = callback.clone();
        let apply = plugin_fn("", Inject::default(), move |ctx, config| {
            let c = c.clone();
            ctx.listen(move |_: &CustomEvent| c.hit())?;
            if config["foo"] != json!(true) {
                anyhow::bail!("component error");
            }
            Ok(())
        });

        let fiber1 = root.plugin(&apply, Value::Null).unwrap();
        let fiber2 = root.plugin(&apply, json!({"foo": true})).unwrap();
        settle().await;
        assert_eq!(fiber1.state(), FiberState::Failed);
        assert_eq!(fiber2.state(), FiberState::Active);
        assert_eq!(logs.errors(), ["a plugin failed to load: component error"]);

        root.emit(&CustomEvent).unwrap();
        assert_eq!(callback.get(), 1);
    });
}

#[test]
fn failed_fiber_does_not_re_enter_on_dependency_refresh() {
    kernel(|| async {
        let root = Context::new();
        let apply = Count::default();
        let a = apply.clone();
        let dispose = root.provide("foo", Arc::new(1)).unwrap();
        let fiber = root
            .inject(Inject::new(["foo"]), move |_| {
                a.hit();
                anyhow::bail!("boom")
            })
            .unwrap();
        settle().await;
        assert_eq!(fiber.state(), FiberState::Failed);
        dispose.dispose().await;
        root.provide("foo", Arc::new(2)).unwrap();
        settle().await;
        assert_eq!(apply.get(), 1);
        assert_eq!(fiber.state(), FiberState::Failed);
    });
}

#[test]
fn update_recovers_a_failed_fiber() {
    kernel(|| async {
        let root = Context::new();
        let apply = Count::default();
        let a = apply.clone();
        root.provide("foo", Arc::new(1)).unwrap();
        // (it throws, but the second time: `mockImplementationOnce(() => {})`)
        let fiber = root
            .inject(Inject::new(["foo"]), move |_| {
                a.hit();
                if a.get() == 2 {
                    return Ok(());
                }
                anyhow::bail!("boom")
            })
            .unwrap();
        settle().await;
        assert_eq!(fiber.state(), FiberState::Failed);
        fiber.update(Value::Null);
        settled(&fiber).await.unwrap();
        assert_eq!(apply.get(), 2);
        assert_eq!(fiber.state(), FiberState::Active);
    });
}

#[test]
fn update_waits_for_asynchronous_recovery() {
    kernel(|| async {
        let root = Context::new();
        let release = Latch::default();
        let r = release.clone();
        let fiber = root
            .plugin(
                &plugin_async("", Inject::default(), move |_ctx, config| {
                    let r = r.clone();
                    async move {
                        if config["fixed"] != json!(true) {
                            anyhow::bail!("boom");
                        }
                        r.wait().await;
                        Ok(())
                    }
                }),
                json!({"fixed": false}),
            )
            .unwrap();
        assert_eq!(failure(&fiber).await, "boom");

        let settled_calls = Count::default();
        fiber.update(json!({"fixed": true}));
        let (f, s) = (fiber.clone(), settled_calls.clone());
        let task = start(async move {
            let result = f.settled().await;
            if result.is_ok() {
                s.hit();
            }
            result.is_ok()
        });
        settle().await;
        assert_eq!(settled_calls.get(), 0);
        release.open();
        assert!(task.await.unwrap());
        assert_eq!(fiber.state(), FiberState::Active);
    });
}

#[test]
fn update_surfaces_a_failed_recovery_to_its_caller() {
    kernel(|| async {
        let root = Context::new();
        let fiber = root
            .plugin(
                &plugin_fn("", Inject::default(), |_, config| {
                    anyhow::bail!("{}", config["message"].as_str().unwrap())
                }),
                json!({"message": "initial failure"}),
            )
            .unwrap();
        assert_eq!(failure(&fiber).await, "initial failure");

        fiber.update(json!({"message": "retry failure"}));
        assert_eq!(failure(&fiber).await, "retry failure");
        assert_eq!(fiber.state(), FiberState::Failed);
    });
}

/// A plugin that throws "boom" the second time it is set up (`mockImplementationOnce` after one call).
fn fails_the_second_time() -> Rc<dyn sturnus_kernel::Plugin> {
    let calls = Count::default();
    plugin_fn("", Inject::default(), move |_, _| {
        calls.hit();
        if calls.get() == 2 {
            anyhow::bail!("boom");
        }
        Ok(())
    })
}

#[test]
fn update_surfaces_a_failed_reload_to_its_caller() {
    kernel(|| async {
        let root = Context::new();
        let fiber = root.plugin(&fails_the_second_time(), Value::Null).unwrap();
        settled(&fiber).await.unwrap();
        fiber.update(json!({})).wait().await.unwrap();
        assert_eq!(failure(&fiber).await, "boom");
        assert_eq!(fiber.state(), FiberState::Failed);
    });
}

// the fiber reports the failure itself, so a caller that never asks for the
// result must not be punished with an unhandled rejection
#[test]
fn update_does_not_leak_a_dropped_failure() {
    kernel(|| async {
        let root = Context::new();
        let fiber = root.plugin(&fails_the_second_time(), Value::Null).unwrap();
        settled(&fiber).await.unwrap();
        drop(fiber.update(json!({})));
        settle().await;
        assert_eq!(fiber.state(), FiberState::Failed);
    });
}

#[test]
fn dispose_error() {
    // (a disposer has no error to give back: one that fails panics, and the kernel logs it as Cordis logs what a
    // disposer throws)
    let (logs, _guard) = capture_logs();
    kernel(|| async {
        let root = Context::new();
        let dispose = Count::default();
        let d = dispose.clone();
        let fiber = root
            .plugin(
                &plugin_fn("", Inject::default(), move |ctx, _| {
                    let d = d.clone();
                    ctx.defer(move || {
                        d.hit();
                        panic!("test");
                    })?;
                    Ok(())
                }),
                Value::Null,
            )
            .unwrap();
        settled(&fiber).await.unwrap();
        assert_eq!(dispose.get(), 0);
        fiber.dispose().await;
        settle().await;
        assert_eq!(dispose.get(), 1);
        assert_eq!(logs.errors(), ["a disposer panicked: test"]);
    });
}

#[test]
fn completes_the_unload_when_the_dispose_option_fails_sync() {
    // (the `dispose` option has no error to give back: one that fails panics)
    let (logs, _guard) = capture_logs();
    kernel(|| async {
        let root = Context::new();
        let fiber = root
            .plugin_with(
                &plugin_fn("", Inject::default(), |_, _| Ok(())),
                json!({}),
                FiberOptions {
                    dispose: Some(Rc::new(|_| panic!("dispose"))),
                    ..FiberOptions::default()
                },
            )
            .unwrap();
        settled(&fiber).await.unwrap();
        fiber.dispose().await;
        settle().await;
        assert_eq!(fiber.state(), FiberState::Disposed);
        assert_eq!(logs.errors(), ["a dispose hook panicked: dispose"]);
    });
}

#[test]
#[ignore = "the API cannot express it: the `dispose` option (`DisposeHook`) is a plain function; it gives back nothing to wait for"]
fn completes_the_unload_when_the_dispose_option_fails_async() {
    // Cordis: `dispose()` of the options returns a rejected promise; the fiber is still disposed, and the rejection is
    // logged once.
    unimplemented!("a `dispose` option that leaves something to wait for");
}

/// The states a fiber passes through, as `internal/status` tells them: (the old one, the new one).
fn transitions(
    root: &Context,
    fiber: &sturnus_kernel::Fiber,
) -> (Seen<(FiberState, FiberState)>, Disposer) {
    let seen: Seen<(FiberState, FiberState)> = Seen::default();
    let (f, s) = (fiber.clone(), seen.clone());
    let off = root
        .listen(move |e: &StatusEvent| {
            if e.fiber.same(&f) {
                s.push((e.old, e.fiber.state()));
            }
        })
        .unwrap();
    (seen, off)
}

#[test]
fn settles_a_pending_fiber_to_disposed_on_dispose() {
    kernel(|| async {
        let root = Context::new();
        let fiber = root
            .inject(Inject::new(["never-provided"]), |_| Ok(()))
            .unwrap();
        let (transitions, off) = transitions(&root, &fiber);

        assert_eq!(fiber.state(), FiberState::Pending);

        fiber.dispose().await;

        assert_eq!(fiber.uid(), None);
        // (`fiber.inertia` is undefined: nothing is in flight, so it is settled at once)
        assert!(fiber.settled().now_or_never().is_some());
        assert_eq!(fiber.state(), FiberState::Disposed);
        assert_eq!(
            transitions.all(),
            [(FiberState::Pending, FiberState::Disposed)]
        );
        off.fire();
    });
}

#[test]
fn settles_a_failed_fiber_to_disposed_on_dispose() {
    kernel(|| async {
        let root = Context::new();

        let fiber = root
            .plugin(
                &plugin_fn("", Inject::default(), |_, _| anyhow::bail!("boom")),
                Value::Null,
            )
            .unwrap();

        assert_eq!(failure(&fiber).await, "boom");
        assert_eq!(fiber.state(), FiberState::Failed);

        let (transitions, off) = transitions(&root, &fiber);

        fiber.dispose().await;

        assert_eq!(fiber.uid(), None);
        assert!(fiber.settled().now_or_never().is_some());
        assert_eq!(fiber.state(), FiberState::Disposed);
        assert_eq!(
            transitions.all(),
            [(FiberState::Failed, FiberState::Disposed)]
        );
        settled(&fiber).await.unwrap();
        off.fire();
    });
}

#[test]
fn settles_a_fiber_disposed_while_its_failure_unloads() {
    kernel(|| async {
        let root = Context::new();
        let release = Latch::default();
        let r = release.clone();
        let fiber = root
            .plugin(
                &plugin_async("", Inject::default(), move |ctx, _| {
                    let r = r.clone();
                    async move {
                        ctx.effect("anonymous", move || {
                            Ok(Some(Disposer::new_async(
                                move || async move { r.wait().await },
                            )))
                        })?;
                        anyhow::bail!("boom")
                    }
                }),
                Value::Null,
            )
            .unwrap();
        settle().await;
        assert_eq!(fiber.state(), FiberState::Unloading);

        // waits for the unload that the failure started
        let f = fiber.clone();
        let settling = start(async move { f.settled().await });
        let f = fiber.clone();
        let disposed = start(async move { f.dispose().await });
        release.open();
        disposed.await.unwrap();
        assert_eq!(fiber.state(), FiberState::Disposed);
        settling.await.unwrap().unwrap();
    });
}

#[test]
fn keeps_the_active_dispose_sequence_stable() {
    kernel(|| async {
        let root = Context::new();
        let fiber = root
            .plugin(
                &plugin_fn("", Inject::default(), |_, _| Ok(())),
                Value::Null,
            )
            .unwrap();
        settled(&fiber).await.unwrap();

        let (transitions, off) = transitions(&root, &fiber);

        fiber.dispose().await;

        assert_eq!(fiber.uid(), None);
        assert!(fiber.settled().now_or_never().is_some());
        assert_eq!(fiber.state(), FiberState::Disposed);
        assert_eq!(
            transitions.all(),
            [
                (FiberState::Active, FiberState::Unloading),
                (FiberState::Unloading, FiberState::Disposed),
            ]
        );
        off.fire();
    });
}

/// A plugin that notes each config it is set up with (`mock.fn()`).
fn noting(calls: &Seen<Value>) -> Rc<dyn sturnus_kernel::Plugin> {
    let calls = calls.clone();
    plugin_fn("", Inject::default(), move |_, config| {
        calls.push(config);
        Ok(())
    })
}

#[test]
fn update_config() {
    kernel(|| async {
        let root = Context::new();
        let callback: Seen<Value> = Seen::default();

        let fiber = root
            .plugin(&noting(&callback), json!({"msg": "hello"}))
            .unwrap();
        settled(&fiber).await.unwrap();
        assert_eq!(callback.all(), [json!({"msg": "hello"})]);

        fiber.update(json!({"msg": "world"}));
        settled(&fiber).await.unwrap();
        assert_eq!(callback.len(), 2);
        assert_eq!(callback.all()[1], json!({"msg": "world"}));

        fiber.update(json!({"msg": "!!!"}));
        settled(&fiber).await.unwrap();
        assert_eq!(callback.len(), 3);
        assert_eq!(callback.all()[2], json!({"msg": "!!!"}));
    });
}

#[test]
fn restart_fiber() {
    kernel(|| async {
        let root = Context::new();
        let callback: Seen<Value> = Seen::default();
        let fiber = root.plugin(&noting(&callback), Value::Null).unwrap();

        settled(&fiber).await.unwrap();
        fiber.restart().unwrap();
        settled(&fiber).await.unwrap();

        assert_eq!(callback.len(), 2);
        assert_eq!(fiber.state(), FiberState::Active);
    });
}

#[test]
fn update_config_while_injected_service_reloads() {
    kernel(|| async {
        let applied: Seen<(i64, String)> = Seen::default();

        // (a service class `Provider`, providing itself as `provider` with the value of its config)
        let provider_plugin = plugin_fn("Provider", Inject::default(), |ctx, config| {
            ctx.provide("provider", Arc::new(config["value"].as_i64().unwrap()))?;
            Ok(())
        });
        let a = applied.clone();
        let consumer_plugin = plugin_fn("", Inject::new(["provider"]), move |ctx, config| {
            a.push((
                *ctx.get::<i64>("provider")?,
                config["mode"].as_str().unwrap().to_string(),
            ));
            Ok(())
        });

        let root = Context::new();
        let provider = root.plugin(&provider_plugin, json!({"value": 1})).unwrap();
        let consumer = root
            .plugin(&consumer_plugin, json!({"mode": "old"}))
            .unwrap();

        settled(&provider).await.unwrap();
        settled(&consumer).await.unwrap();

        provider.update(json!({"value": 2}));
        consumer.update(json!({"mode": "new"}));

        let (p, c) = futures::future::join(provider.settled(), consumer.settled()).await;
        p.unwrap();
        c.unwrap();

        assert_eq!(
            applied.all(),
            [(1, "old".to_string()), (2, "new".to_string())]
        );
        assert_eq!(consumer.state(), FiberState::Active);
    });
}

// config is resolved on every reload, so an invalid config can only be
// detected up front while the dependencies are satisfied
// (describe "Fiber: config validation")

/// The `Config` of these cases: a config is taken when its `ok` is set, and is then marked `resolved`.
fn ok_config(value: Value) -> Result<Value, ValidationError> {
    if value["ok"] == json!(true) {
        let mut value = value;
        value["resolved"] = json!(true);
        Ok(value)
    } else {
        Err(ValidationError::new("not ok"))
    }
}

#[test]
fn config_validation_fail_on_first_load() {
    kernel(|| async {
        let root = Context::new();
        let apply = Count::default();
        let a = apply.clone();

        let fiber = root
            .plugin(
                &checked("", Inject::default(), ok_config, move |_, _| {
                    a.hit();
                    Box::pin(async { Ok(()) })
                }),
                json!({"ok": false}),
            )
            .unwrap();
        settle().await;

        assert_eq!(apply.get(), 0);
        assert_eq!(fiber.state(), FiberState::Failed);
    });
}

#[test]
fn config_validation_keep_a_running_component_on_update() {
    kernel(|| async {
        let root = Context::new();
        let apply = Count::default();
        let a = apply.clone();

        let fiber = root
            .plugin(
                &checked("", Inject::default(), ok_config, move |_, _| {
                    a.hit();
                    Box::pin(async { Ok(()) })
                }),
                json!({"ok": true}),
            )
            .unwrap();
        settled(&fiber).await.unwrap();
        assert_eq!(apply.get(), 1);

        let refused = fiber.update(json!({"ok": false})).wait().await.unwrap_err();
        assert!(refused.to_string().contains("invalid config"));
        settle().await;

        assert_eq!(apply.get(), 1);
        assert_eq!(fiber.state(), FiberState::Active);
        assert_eq!(fiber.config(), json!({"ok": true}));
    });
}

#[test]
fn config_validation_keep_the_issues_and_their_paths() {
    // (that the error keeps the very issues it was given, and `ValidationError.is()`, are JavaScript's: a Rust error
    // is known by its type)
    let error = ValidationError {
        issues: vec![
            Issue {
                message: "not a number".into(),
                path: vec!["items".into(), "0".into()],
            },
            Issue {
                message: "required".into(),
                path: vec![],
            },
        ],
    };
    assert_eq!(
        error.to_string(),
        "invalid config:\n  - not a number (at items.0)\n  - required"
    );
}

// listeners see what the component would see, while the fiber keeps the source
#[test]
fn config_validation_pass_the_resolved_config_to_listeners() {
    kernel(|| async {
        let root = Context::new();
        let received: Seen<Value> = Seen::default();
        let applied: Seen<Value> = Seen::default();
        let (r, a) = (received.clone(), applied.clone());
        let plugin = checked("", Inject::default(), ok_config, move |ctx, config| {
            a.push(config);
            let r = r.clone();
            let result = ctx.on_update(move |_, config, next| {
                r.push(config);
                next()
            });
            Box::pin(async move { result.map(|_| ()).map_err(Into::into) })
        });

        let fiber = root.plugin(&plugin, json!({"ok": true})).unwrap();
        settled(&fiber).await.unwrap();
        assert_eq!(applied.all(), [json!({"ok": true, "resolved": true})]);

        fiber
            .update(json!({"ok": true, "extra": 1}))
            .wait()
            .await
            .unwrap();

        assert_eq!(
            received.all(),
            [json!({"ok": true, "extra": 1, "resolved": true})]
        );
        assert_eq!(fiber.config(), json!({"ok": true, "extra": 1}));
    });
}

#[test]
fn config_validation_keep_the_source_config_when_a_listener_handles_the_update() {
    kernel(|| async {
        let root = Context::new();
        let received: Seen<Value> = Seen::default();
        let applied: Seen<Value> = Seen::default();
        let (r, a) = (received.clone(), applied.clone());
        let plugin = checked("", Inject::default(), ok_config, move |ctx, config| {
            a.push(config);
            let r = r.clone();
            let result = ctx.on_update(move |_, config, _next| {
                r.push(config);
                Box::pin(async { Ok(()) })
            });
            Box::pin(async move { result.map(|_| ()).map_err(Into::into) })
        });
        let fiber = root.plugin(&plugin, json!({"ok": true})).unwrap();
        settled(&fiber).await.unwrap();

        let source = json!({"ok": true, "extra": 1});
        fiber.update(source.clone()).wait().await.unwrap();
        assert_eq!(
            received.all(),
            [json!({"ok": true, "extra": 1, "resolved": true})]
        );
        assert_eq!(applied.len(), 1);
        assert_eq!(fiber.config(), source);

        fiber.restart().unwrap();
        settled(&fiber).await.unwrap();
        assert_eq!(
            applied.all(),
            [
                json!({"ok": true, "resolved": true}),
                json!({"ok": true, "extra": 1, "resolved": true}),
            ]
        );
    });
}

// (describe "fiber.leak()")

#[test]
fn leak_leaves_a_disposer_to_the_fiber_that_takes_it_over() {
    kernel(|| async {
        let root = Context::new();
        let noop = || plugin_fn("", Inject::default(), |_, _| Ok(()));
        let source = root.plugin(&noop(), Value::Null).unwrap();
        settled(&source).await.unwrap();
        let target = root.plugin(&noop(), Value::Null).unwrap();
        settled(&target).await.unwrap();
        let dispose = Count::default();
        let d = dispose.clone();
        let child = source
            .ctx()
            .unwrap()
            .effect("anonymous", move || {
                Ok(Some(Disposer::new(move || d.hit())))
            })
            .unwrap();
        assert!(source.leak(&child));
        let c = child.clone();
        target
            .ctx()
            .unwrap()
            .effect("anonymous", move || Ok(Some(c)))
            .unwrap();

        source.dispose().await;
        assert_eq!(dispose.get(), 0);
        target.dispose().await;
        assert_eq!(dispose.get(), 1);
    });
}

#[test]
fn leak_does_not_leak_a_disposer_of_another_fiber() {
    kernel(|| async {
        let root = Context::new();
        let noop = || plugin_fn("", Inject::default(), |_, _| Ok(()));
        let source = root.plugin(&noop(), Value::Null).unwrap();
        settled(&source).await.unwrap();
        let other = root.plugin(&noop(), Value::Null).unwrap();
        settled(&other).await.unwrap();
        let dispose = Count::default();
        let d = dispose.clone();
        let child = source
            .ctx()
            .unwrap()
            .effect("anonymous", move || {
                Ok(Some(Disposer::new(move || d.hit())))
            })
            .unwrap();
        assert!(!other.leak(&child));
        source.dispose().await;
        assert_eq!(dispose.get(), 1);
    });
}
