//! Cordis's `tests/update.spec.ts`, case by case. A listener of `internal/update` is put with `Context::on_update`;
//! one that does not call `next` takes the config itself. A rejection of an update is the error `Updated::wait` gives.

mod common;

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use common::{Count, Latch, Seen, capture_logs, checked, failure, kernel, settled, sleep, start};
use serde_json::{Value, json};
use sturnus_kernel::{
    Context, Disposer, EventOptions, FiberOptions, FiberState, Flow, Inject, KernelError,
    ServiceEvent, StatusEvent, ValidationError, plugin_async, plugin_fn,
};

fn value(config: &Value) -> i64 {
    config["value"].as_i64().unwrap()
}

// (describe "Fiber: concurrent updates")

fn applies_the_latest_config_on_the_running_instance(inject: bool) {
    kernel(|| async move {
        let root = Context::new();
        root.provide("foo", Arc::new(1)).unwrap();
        let started = Latch::default();
        let release = Latch::default();
        let applied: Seen<i64> = Seen::default();
        let (s, r, a) = (started.clone(), release.clone(), applied.clone());
        let plugin = plugin_async(
            "",
            if inject {
                Inject::new(["foo"])
            } else {
                Inject::default()
            },
            move |ctx, config| {
                let (s, r, a) = (s.clone(), r.clone(), a.clone());
                async move {
                    a.push(value(&config));
                    if inject {
                        assert_eq!(*ctx.get::<i32>("foo")?, 1);
                    }
                    ctx.on_update(move |_, config, _next| {
                        let (s, r, a) = (s.clone(), r.clone(), a.clone());
                        Box::pin(async move {
                            if value(&config) == 1 {
                                s.open();
                                r.wait().await;
                            }
                            a.push(value(&config));
                            Ok(())
                        })
                    })?;
                    Ok(())
                }
            },
        );
        let fiber = root.plugin(&plugin, json!({"value": 0})).unwrap();
        settled(&fiber).await.unwrap();

        let first = fiber.update(json!({"value": 1}));
        started.wait().await;
        assert_eq!(fiber.state(), FiberState::Updating);
        assert_eq!(fiber.config(), json!({"value": 1}));

        let second = fiber.update(json!({"value": 2}));
        let third = fiber.update(json!({"value": 3}));
        // an update submitted during a phase is kept aside, not written to the config
        assert_eq!(fiber.config(), json!({"value": 1}));

        release.open();
        // the second update is superseded by the third, which resolves
        assert_eq!(second.wait().await, Err(KernelError::UpdateSuperseded));
        first.wait().await.unwrap();
        third.wait().await.unwrap();
        settled(&fiber).await.unwrap();

        assert_eq!(applied.all(), [0, 1, 3]);
        assert_eq!(fiber.config(), json!({"value": 3}));
        assert_eq!(fiber.state(), FiberState::Active);
        root.fiber().dispose().await;
    });
}

#[test]
fn applies_the_latest_config_on_the_running_instance_inject_false() {
    applies_the_latest_config_on_the_running_instance(false);
}

#[test]
fn applies_the_latest_config_on_the_running_instance_inject_true() {
    applies_the_latest_config_on_the_running_instance(true);
}

/// A plugin that notes its config's `value`, says it started, and waits to be let go (Cordis's
/// `async (_ctx, config) => { applied.push(config.value); started.resolve(); await release.promise }`).
fn held(applied: &Seen<i64>, started: &Latch, release: &Latch) -> Rc<dyn sturnus_kernel::Plugin> {
    let (a, s, r) = (applied.clone(), started.clone(), release.clone());
    plugin_async("", Inject::default(), move |_ctx, config| {
        let (a, s, r) = (a.clone(), s.clone(), r.clone());
        async move {
            a.push(value(&config));
            s.open();
            r.wait().await;
            Ok(())
        }
    })
}

#[test]
fn does_not_supersede_the_load_in_flight_with_a_later_config() {
    kernel(|| async {
        let root = Context::new();
        let started = Latch::default();
        let release = Latch::default();
        let applied: Seen<i64> = Seen::default();
        let fiber = root
            .plugin(&held(&applied, &started, &release), json!({"value": 1}))
            .unwrap();
        started.wait().await;
        let first = fiber.update(json!({"value": 2}));
        let second = fiber.update(json!({"value": 3}));
        // an update neither writes the config of a phase nor runs a chain in it
        assert_eq!(fiber.state(), FiberState::Loading);
        assert_eq!(fiber.config(), json!({"value": 1}));
        release.open();
        assert_eq!(first.wait().await, Err(KernelError::UpdateSuperseded));
        second.wait().await.unwrap();
        settled(&fiber).await.unwrap();

        // the load runs to the end with its own config, and the update chain that
        // follows it restarts the execution on the latest one
        assert_eq!(applied.all(), [1, 3]);
        assert_eq!(fiber.config(), json!({"value": 3}));
        assert_eq!(fiber.state(), FiberState::Active);
        root.fiber().dispose().await;
    });
}

/// A plugin that notes its config's `value`; when the one of value 0 is taken down, it says so and waits to be let
/// go.
fn unloads_slowly(
    applied: &Seen<i64>,
    unloading: &Latch,
    release: &Latch,
) -> impl Fn(&Context, Value) -> anyhow::Result<()> + 'static {
    let (a, u, r) = (applied.clone(), unloading.clone(), release.clone());
    move |ctx, config| {
        a.push(value(&config));
        let (u, r) = (u.clone(), r.clone());
        ctx.fiber().defer(Disposer::new_async(move || async move {
            if value(&config) != 0 {
                return;
            }
            u.open();
            r.wait().await;
        }))?;
        Ok(())
    }
}

#[test]
fn coalesces_updates_during_unloading() {
    kernel(|| async {
        let root = Context::new();
        let unloading = Latch::default();
        let release = Latch::default();
        let applied: Seen<i64> = Seen::default();
        let fiber = root
            .plugin(
                &plugin_fn(
                    "",
                    Inject::default(),
                    unloads_slowly(&applied, &unloading, &release),
                ),
                json!({"value": 0}),
            )
            .unwrap();
        settled(&fiber).await.unwrap();

        let first = fiber.update(json!({"value": 1}));
        unloading.wait().await;
        let second = fiber.update(json!({"value": 2}));
        assert_eq!(applied.all(), [0]);
        assert_eq!(fiber.state(), FiberState::Unloading);
        release.open();
        first.wait().await.unwrap();
        second.wait().await.unwrap();
        settled(&fiber).await.unwrap();

        assert_eq!(applied.all(), [0, 2]);
        assert_eq!(fiber.state(), FiberState::Active);
        root.fiber().dispose().await;
    });
}

fn honors_while_loading_even_when_config_is_unchanged(mode: &'static str) {
    kernel(|| async move {
        let root = Context::new();
        let started = Latch::default();
        let release = Latch::default();
        let original = json!({"value": 1});
        let applied: Seen<i64> = Seen::default();
        let fiber = root
            .plugin(&held(&applied, &started, &release), original.clone())
            .unwrap();

        started.wait().await;
        let mut queued = Vec::new();
        if mode == "restart" {
            fiber.restart().unwrap();
        } else {
            queued = vec![
                fiber.update(json!({"value": 2})),
                fiber.update(original.clone()),
            ];
        }
        release.open();
        let mut queued = queued.into_iter();
        if let (Some(aba), Some(back)) = (queued.next(), queued.next()) {
            assert_eq!(aba.wait().await, Err(KernelError::UpdateSuperseded));
            back.wait().await.unwrap();
        }
        settled(&fiber).await.unwrap();

        assert_eq!(applied.all(), [1, 1]);
        assert_eq!(fiber.config(), original);
        assert_eq!(fiber.state(), FiberState::Active);
        root.fiber().dispose().await;
    });
}

#[test]
fn honors_restart_while_loading_even_when_config_is_unchanged() {
    honors_while_loading_even_when_config_is_unchanged("restart");
}

#[test]
fn honors_config_aba_while_loading_even_when_config_is_unchanged() {
    honors_while_loading_even_when_config_is_unchanged("config ABA");
}

#[test]
fn cleans_up_a_superseded_failure_without_failing_the_latest_execution() {
    let (logs, _guard) = capture_logs();
    kernel(|| async {
        let root = Context::new();
        let started = Latch::default();
        let release = Latch::default();
        let applied: Seen<i64> = Seen::default();
        let disposed: Seen<i64> = Seen::default();
        let runs = Count::default();
        let (s, r, a, d) = (
            started.clone(),
            release.clone(),
            applied.clone(),
            disposed.clone(),
        );
        let fiber = root
            .plugin(
                &plugin_async("", Inject::default(), move |ctx, config| {
                    let (s, r, a, d, runs) =
                        (s.clone(), r.clone(), a.clone(), d.clone(), runs.clone());
                    async move {
                        let v = value(&config);
                        a.push(v);
                        ctx.effect("anonymous", move || {
                            Ok(Some(Disposer::new(move || d.push(v))))
                        })?;
                        let run = runs.get();
                        runs.hit();
                        if run > 0 {
                            return Ok(());
                        }
                        s.open();
                        r.wait().await;
                        anyhow::bail!("superseded load")
                    }
                }),
                json!({"value": 1}),
            )
            .unwrap();

        started.wait().await;
        // a restart supersedes the load that is about to fail
        fiber.restart().unwrap();
        let f = fiber.clone();
        let settling = start(async move { f.settled().await });
        release.open();
        settling.await.unwrap().unwrap();

        assert_eq!(applied.all(), [1, 1]);
        assert_eq!(disposed.all(), [1]);
        assert_eq!(logs.errors(), ["a plugin failed to load: superseded load"]);
        assert_eq!(fiber.state(), FiberState::Active);
        root.fiber().dispose().await;
        assert_eq!(disposed.all(), [1, 1]);
    });
}

#[test]
fn reports_the_failure_of_a_load_started_by_an_update_to_an_awaiting_caller() {
    kernel(|| async {
        let root = Context::new();
        let applied: Seen<i64> = Seen::default();
        let a = applied.clone();
        let fiber = root
            .plugin(
                &plugin_fn("", Inject::default(), move |_, config| {
                    a.push(value(&config));
                    if value(&config) == 2 {
                        anyhow::bail!("latest load failed");
                    }
                    Ok(())
                }),
                json!({"value": 0}),
            )
            .unwrap();
        settled(&fiber).await.unwrap();

        // the update chain succeeds; the load it schedules reports its own failure
        fiber.update(json!({"value": 2})).wait().await.unwrap();
        assert_eq!(failure(&fiber).await, "latest load failed");

        assert_eq!(applied.all(), [0, 2]);
        assert_eq!(fiber.state(), FiberState::Failed);
        root.fiber().dispose().await;
    });
}

/// The `commit` option, noting each config it is told of.
fn noting_commit(commits: &Seen<Value>) -> FiberOptions {
    let commits = commits.clone();
    FiberOptions {
        commit: Some(Rc::new(move |_, config| commits.push(config.clone()))),
        ..FiberOptions::default()
    }
}

fn keeps_the_update_of_a_handler_that_fails(mode: &'static str) {
    let (logs, _guard) = capture_logs();
    kernel(|| async move {
        let root = Context::new();
        let applied: Seen<i64> = Seen::default();
        let commit: Seen<Value> = Seen::default();
        let a = applied.clone();
        let fiber = root
            .plugin_with(
                &plugin_fn("", Inject::default(), move |ctx, config| {
                    a.push(value(&config));
                    ctx.on_update(move |_, _, next| {
                        // (`await next()`: `next` is called now, and what it gives is waited for)
                        let next = (mode != "before next").then(next);
                        Box::pin(async move {
                            if let Some(next) = next {
                                next.await?;
                            }
                            anyhow::bail!("handler failed")
                        })
                    })?;
                    if mode == "after an accepting downstream handler" {
                        ctx.on_update(|_, _, _| Box::pin(async { Ok(()) }))?;
                    }
                    Ok(())
                }),
                json!({"value": 0}),
                noting_commit(&commit),
            )
            .unwrap();
        settled(&fiber).await.unwrap();

        // the update is applied before the chain runs, so the chain cannot reject it
        fiber.update(json!({"value": 1})).wait().await.unwrap();
        assert_eq!(fiber.config(), json!({"value": 1}));
        assert_eq!(commit.all(), [json!({"value": 1})]);

        if mode == "after next" {
            // the default tail restarts the execution before the failure, so the
            // failure is only logged and the restarted load decides the result
            settled(&fiber).await.unwrap();
            assert_eq!(applied.all(), [0, 1]);
            assert_eq!(fiber.state(), FiberState::Active);
        } else {
            // the execution is still the target when the chain fails
            assert_eq!(failure(&fiber).await, "handler failed");
            assert_eq!(applied.all(), [0]);
            assert_eq!(fiber.state(), FiberState::Failed);
        }
        assert_eq!(
            logs.errors(),
            ["a plugin failed to take its new config: handler failed"]
        );
        root.fiber().dispose().await;
    });
}

#[test]
fn keeps_the_update_of_a_handler_that_fails_before_next() {
    keeps_the_update_of_a_handler_that_fails("before next");
}

#[test]
fn keeps_the_update_of_a_handler_that_fails_after_next() {
    keeps_the_update_of_a_handler_that_fails("after next");
}

#[test]
fn keeps_the_update_of_a_handler_that_fails_after_an_accepting_downstream_handler() {
    keeps_the_update_of_a_handler_that_fails("after an accepting downstream handler");
}

/// How the kernel logs a listener of `E` that failed with `message`.
fn listener_failed<E>(message: &str) -> String {
    format!(
        "a listener failed: one or more listeners of event {} failed\n  - {message}",
        std::any::type_name::<E>()
    )
}

const GLOBAL: EventOptions = EventOptions {
    prepend: false,
    global: true,
};

#[test]
fn survives_a_service_listener_that_throws_when_a_load_hands_over_to_an_update() {
    let (logs, _guard) = capture_logs();
    kernel(|| async {
        let root = Context::new();
        let release = Latch::default();
        let r = release.clone();
        let fiber = root
            .plugin(
                &plugin_async("", Inject::default(), move |ctx, _| {
                    let r = r.clone();
                    async move {
                        ctx.provide("foo", Arc::new(json!({"value": 1}).to_string()))?;
                        r.wait().await;
                        Ok(())
                    }
                }),
                Value::Null,
            )
            .unwrap();
        let updating = fiber.update(json!({}));
        root.on_with(GLOBAL, |e: &ServiceEvent| {
            if e.name == "foo" {
                anyhow::bail!("service listener boom");
            }
            Ok(Flow::Pass)
        })
        .unwrap();

        release.open();
        updating.wait().await.unwrap();
        settled(&fiber).await.unwrap();

        assert_eq!(fiber.state(), FiberState::Active);
        // the listener fails on every notification of the restart, and nothing else is logged
        let mut errors = logs.errors();
        assert!(!errors.is_empty());
        errors.dedup();
        assert_eq!(
            errors,
            [listener_failed::<ServiceEvent>("service listener boom")]
        );
        root.fiber().dispose().await;
    });
}

#[test]
fn survives_a_status_listener_that_throws() {
    let (logs, _guard) = capture_logs();
    kernel(|| async {
        let root = Context::new();
        let fiber = root
            .plugin(
                &plugin_fn("", Inject::default(), |ctx, _| {
                    ctx.on_update(|_, _, _| Box::pin(async { Ok(()) }))?;
                    Ok(())
                }),
                Value::Null,
            )
            .unwrap();
        settled(&fiber).await.unwrap();
        root.on_with(GLOBAL, |e: &StatusEvent| {
            if e.fiber.state() == FiberState::Updating {
                anyhow::bail!("listener boom");
            }
            Ok(Flow::Pass)
        })
        .unwrap();

        fiber.update(json!({})).wait().await.unwrap();
        settled(&fiber).await.unwrap();

        assert_eq!(fiber.state(), FiberState::Active);
        assert_eq!(
            logs.errors(),
            [listener_failed::<StatusEvent>("listener boom")]
        );
        root.fiber().dispose().await;
    });
}

#[test]
fn publishes_the_service_of_a_recovery_load_only_when_it_finishes() {
    kernel(|| async {
        let root = Context::new();
        let entered = Latch::default();
        let release = Latch::default();
        let runs = Count::default();
        let (e, r) = (entered.clone(), release.clone());
        let fiber = root
            .plugin(
                &plugin_async("", Inject::default(), move |ctx, _| {
                    let (e, r, runs) = (e.clone(), r.clone(), runs.clone());
                    async move {
                        let run = runs.get();
                        runs.hit();
                        if run == 0 {
                            anyhow::bail!("initial failure");
                        }
                        ctx.provide("foo", Arc::new(1))?;
                        e.open();
                        r.wait().await;
                        Ok(())
                    }
                }),
                Value::Null,
            )
            .unwrap();
        let _ = fiber.settled().await;
        assert_eq!(fiber.state(), FiberState::Failed);

        fiber.update(json!({})).wait().await.unwrap();
        entered.wait().await;
        // the retry is a load, so the fiber is not available yet
        assert_eq!(fiber.state(), FiberState::Loading);
        // (`root.get('foo')`, a strict lookup)
        assert!(!root.has("foo"));

        release.open();
        settled(&fiber).await.unwrap();
        assert_eq!(fiber.state(), FiberState::Active);
        assert!(root.has("foo"));
        assert_eq!(*root.get::<i32>("foo").unwrap(), 1);
        root.fiber().dispose().await;
    });
}

#[test]
fn waits_for_the_running_update_before_dispose_resolves() {
    kernel(|| async {
        let root = Context::new();
        let started = Latch::default();
        let release = Latch::default();
        let disposed = Count::default();
        let (s, r, d) = (started.clone(), release.clone(), disposed.clone());
        let fiber = root
            .plugin(
                &plugin_fn("", Inject::default(), move |ctx, _| {
                    let (s, r) = (s.clone(), r.clone());
                    ctx.on_update(move |_, _, _| {
                        let (s, r) = (s.clone(), r.clone());
                        Box::pin(async move {
                            s.open();
                            r.wait().await;
                            Ok(())
                        })
                    })?;
                    let d = d.clone();
                    ctx.defer(move || d.hit())?;
                    Ok(())
                }),
                Value::Null,
            )
            .unwrap();
        settled(&fiber).await.unwrap();

        let updating = fiber.update(json!({"value": 1}));
        started.wait().await;
        let done = Rc::new(Cell::new(false));
        let (f, dn) = (fiber.clone(), done.clone());
        let disposing = start(async move {
            f.dispose().await;
            dn.set(true);
        });
        sleep(10).await;
        // the update chain is part of inertia, so disposal waits for it
        assert!(!done.get());

        release.open();
        updating.wait().await.unwrap();
        disposing.await.unwrap();
        assert_eq!(fiber.state(), FiberState::Disposed);
        // the execution is cleaned up only after the chain returned
        assert_eq!(disposed.get(), 1);
        root.fiber().dispose().await;
    });
}

#[test]
fn waits_for_dependencies_and_loads_only_the_latest_config() {
    kernel(|| async {
        let root = Context::new();
        let applied: Seen<i64> = Seen::default();
        let a = applied.clone();
        let fiber = root
            .plugin(
                &plugin_fn("", Inject::new(["foo"]), move |ctx, config| {
                    assert_eq!(*ctx.get::<String>("foo")?, "available");
                    a.push(value(&config));
                    Ok(())
                }),
                json!({"value": 0}),
            )
            .unwrap();

        let (first, second) = (
            fiber.update(json!({"value": 1})),
            fiber.update(json!({"value": 2})),
        );
        first.wait().await.unwrap();
        second.wait().await.unwrap();
        assert_eq!(fiber.state(), FiberState::Pending);
        assert_eq!(applied.all(), Vec::<i64>::new());
        root.provide("foo", Arc::new("available".to_string()))
            .unwrap();
        settled(&fiber).await.unwrap();

        assert_eq!(applied.all(), [2]);
        assert_eq!(fiber.state(), FiberState::Active);
        root.fiber().dispose().await;
    });
}

#[test]
fn keeps_the_instance_when_a_listener_accepts_an_update_during_loading() {
    kernel(|| async {
        let root = Context::new();
        let started = Latch::default();
        let release = Latch::default();
        let applied: Seen<i64> = Seen::default();
        let received: Seen<i64> = Seen::default();
        let (s, r, a, rc) = (
            started.clone(),
            release.clone(),
            applied.clone(),
            received.clone(),
        );
        let fiber = root
            .plugin(
                &plugin_async("", Inject::default(), move |ctx, config| {
                    let (s, r, a, rc) = (s.clone(), r.clone(), a.clone(), rc.clone());
                    async move {
                        a.push(value(&config));
                        ctx.on_update(move |_, config, _| {
                            rc.push(value(&config));
                            Box::pin(async { Ok(()) })
                        })?;
                        s.open();
                        r.wait().await;
                        Ok(())
                    }
                }),
                json!({"value": 1}),
            )
            .unwrap();

        started.wait().await;
        let updating = fiber.update(json!({"value": 2}));
        release.open();
        updating.wait().await.unwrap();
        settled(&fiber).await.unwrap();

        assert_eq!(applied.all(), [1]);
        assert_eq!(received.all(), [2]);
        assert_eq!(fiber.config(), json!({"value": 2}));
        assert_eq!(fiber.state(), FiberState::Active);
        root.fiber().dispose().await;
    });
}

#[test]
fn does_not_load_a_queued_config_after_disposal() {
    kernel(|| async {
        let root = Context::new();
        let started = Latch::default();
        let release = Latch::default();
        let applied: Seen<i64> = Seen::default();
        let disposed = Count::default();
        let (s, r, a, d) = (
            started.clone(),
            release.clone(),
            applied.clone(),
            disposed.clone(),
        );
        let fiber = root
            .plugin(
                &plugin_async("", Inject::default(), move |ctx, config| {
                    let (s, r, a, d) = (s.clone(), r.clone(), a.clone(), d.clone());
                    async move {
                        a.push(value(&config));
                        s.open();
                        r.wait().await;
                        // (`return disposed`)
                        ctx.collect(move || d.hit());
                        Ok(())
                    }
                }),
                json!({"value": 1}),
            )
            .unwrap();

        started.wait().await;
        let updating = fiber.update(json!({"value": 2}));
        let f = fiber.clone();
        let disposing = start(async move { f.dispose().await });
        assert_eq!(updating.wait().await, Err(KernelError::UpdateSuperseded));
        release.open();
        disposing.await.unwrap();

        assert_eq!(applied.all(), [1]);
        assert_eq!(disposed.get(), 1);
        assert_eq!(fiber.state(), FiberState::Disposed);
        root.fiber().dispose().await;
    });
}

#[test]
fn rejects_an_invalid_config_without_disturbing_the_running_update() {
    kernel(|| async {
        let root = Context::new();
        let started = Latch::default();
        let release = Latch::default();
        let received: Seen<bool> = Seen::default();
        let (s, r, rc) = (started.clone(), release.clone(), received.clone());
        let fiber = root
            .plugin(
                &checked(
                    "",
                    Inject::default(),
                    |value: Value| {
                        if value["ok"] == json!(true) {
                            Ok(value)
                        } else {
                            Err(ValidationError::new("not ok"))
                        }
                    },
                    move |ctx, _| {
                        let (s, r, rc) = (s.clone(), r.clone(), rc.clone());
                        let result = ctx.on_update(move |_, config, _| {
                            let (s, r, rc) = (s.clone(), r.clone(), rc.clone());
                            Box::pin(async move {
                                rc.push(config["ok"].as_bool().unwrap());
                                if rc.len() == 1 {
                                    s.open();
                                    r.wait().await;
                                }
                                Ok(())
                            })
                        });
                        Box::pin(async move { result.map(|_| ()).map_err(Into::into) })
                    },
                ),
                json!({"ok": true}),
            )
            .unwrap();
        settled(&fiber).await.unwrap();

        let updating = fiber.update(json!({"ok": true}));
        started.wait().await;
        // the invalid config is kept pending, and rejected when it is resolved
        let invalid = fiber.update(json!({"ok": false}));
        release.open();
        updating.wait().await.unwrap();
        let refused = invalid.wait().await.unwrap_err();
        assert!(refused.to_string().contains("invalid config"));
        settled(&fiber).await.unwrap();

        assert_eq!(received.all(), [true]);
        assert_eq!(fiber.config(), json!({"ok": true}));
        assert_eq!(fiber.state(), FiberState::Active);
        root.fiber().dispose().await;
    });
}

#[test]
fn rejects_an_update_on_a_disposed_fiber() {
    kernel(|| async {
        let root = Context::new();
        let applied: Seen<i64> = Seen::default();
        let a = applied.clone();
        let fiber = root
            .plugin(
                &plugin_fn("", Inject::default(), move |_, config| {
                    a.push(value(&config));
                    Ok(())
                }),
                json!({"value": 0}),
            )
            .unwrap();
        settled(&fiber).await.unwrap();
        fiber.dispose().await;

        assert_eq!(
            fiber.update(json!({"value": 1})).wait().await,
            Err(KernelError::InactiveEffect)
        );
        assert_eq!(fiber.config(), json!({"value": 0}));
        assert_eq!(applied.all(), [0]);
        assert_eq!(fiber.state(), FiberState::Disposed);
        root.fiber().dispose().await;
    });
}

// (describe "Fiber: update acceptance")

// a config is invalid when its value is negative
fn non_negative(config: Value) -> Result<Value, ValidationError> {
    if value(&config) < 0 {
        Err(ValidationError::new("negative value"))
    } else {
        Ok(config)
    }
}

#[test]
fn loads_the_applied_config_when_an_update_pending_during_unloading_fails_to_resolve() {
    kernel(|| async {
        let root = Context::new();
        let unloading = Latch::default();
        let release = Latch::default();
        let applied: Seen<i64> = Seen::default();
        let commit: Seen<Value> = Seen::default();
        let apply = unloads_slowly(&applied, &unloading, &release);
        let fiber = root
            .plugin_with(
                &checked("", Inject::default(), non_negative, move |ctx, config| {
                    let result = apply(&ctx, config);
                    Box::pin(async move { result })
                }),
                json!({"value": 0}),
                noting_commit(&commit),
            )
            .unwrap();
        settled(&fiber).await.unwrap();

        fiber.update(json!({"value": 1})).wait().await.unwrap();
        unloading.wait().await;
        let pending = fiber.update(json!({"value": -1}));
        release.open();

        let refused = pending.wait().await.unwrap_err();
        assert!(refused.to_string().contains("negative value"));
        settled(&fiber).await.unwrap();
        assert_eq!(applied.all(), [0, 1]);
        assert_eq!(fiber.config(), json!({"value": 1}));
        assert_eq!(commit.all(), [json!({"value": 1})]);
        assert_eq!(fiber.state(), FiberState::Active);
        root.fiber().dispose().await;
    });
}

#[test]
fn reloads_a_failed_fiber_only_with_an_update_that_resolves() {
    kernel(|| async {
        let root = Context::new();
        let applied: Seen<i64> = Seen::default();
        let commit: Seen<Value> = Seen::default();
        let a = applied.clone();
        let fiber = root
            .plugin_with(
                &checked("", Inject::default(), non_negative, move |_, config| {
                    a.push(value(&config));
                    let fails = value(&config) == 0;
                    Box::pin(async move {
                        if fails {
                            anyhow::bail!("initial failure");
                        }
                        Ok(())
                    })
                }),
                json!({"value": 0}),
                noting_commit(&commit),
            )
            .unwrap();
        assert_eq!(failure(&fiber).await, "initial failure");

        let refused = fiber.update(json!({"value": -1})).wait().await.unwrap_err();
        assert!(refused.to_string().contains("negative value"));
        assert_eq!(fiber.state(), FiberState::Failed);
        assert_eq!(fiber.config(), json!({"value": 0}));
        assert_eq!(failure(&fiber).await, "initial failure");

        fiber.update(json!({"value": 1})).wait().await.unwrap();
        assert_eq!(commit.all(), [json!({"value": 1})]);
        settled(&fiber).await.unwrap();
        assert_eq!(applied.all(), [0, 1]);
        assert_eq!(fiber.state(), FiberState::Active);
        root.fiber().dispose().await;
    });
}

#[test]
fn rejects_an_update_that_fails_to_resolve_on_an_active_fiber() {
    kernel(|| async {
        let root = Context::new();
        let received: Seen<i64> = Seen::default();
        let commit: Seen<Value> = Seen::default();
        let rc = received.clone();
        let fiber = root
            .plugin_with(
                &checked("", Inject::default(), non_negative, move |ctx, _| {
                    let rc = rc.clone();
                    let result = ctx.on_update(move |_, config, _| {
                        rc.push(value(&config));
                        Box::pin(async { Ok(()) })
                    });
                    Box::pin(async move { result.map(|_| ()).map_err(Into::into) })
                }),
                json!({"value": 0}),
                noting_commit(&commit),
            )
            .unwrap();
        settled(&fiber).await.unwrap();
        let states: Seen<FiberState> = Seen::default();
        let (f, s) = (fiber.clone(), states.clone());
        root.on_with(GLOBAL, move |e: &StatusEvent| {
            if e.fiber.same(&f) {
                s.push(e.fiber.state());
            }
            Ok(Flow::Pass)
        })
        .unwrap();

        let refused = fiber.update(json!({"value": -1})).wait().await.unwrap_err();
        assert!(refused.to_string().contains("negative value"));
        assert_eq!(states.all(), Vec::<FiberState>::new());
        assert_eq!(received.all(), Vec::<i64>::new());
        assert_eq!(commit.len(), 0);
        assert_eq!(fiber.config(), json!({"value": 0}));
        assert_eq!(fiber.state(), FiberState::Active);

        // a valid update is published through UPDATING
        fiber.update(json!({"value": 1})).wait().await.unwrap();
        settled(&fiber).await.unwrap();
        assert_eq!(states.all(), [FiberState::Updating, FiberState::Active]);
        root.fiber().dispose().await;
    });
}

#[test]
fn falls_back_to_an_earlier_update_when_the_later_ones_fail_to_resolve() {
    kernel(|| async {
        let root = Context::new();
        let started = Latch::default();
        let release = Latch::default();
        let received: Seen<i64> = Seen::default();
        let commit: Seen<Value> = Seen::default();
        let (s, r, rc) = (started.clone(), release.clone(), received.clone());
        let fiber = root
            .plugin_with(
                &checked("", Inject::default(), non_negative, move |ctx, _| {
                    let (s, r, rc) = (s.clone(), r.clone(), rc.clone());
                    let result = ctx.on_update(move |_, config, _| {
                        let (s, r, rc) = (s.clone(), r.clone(), rc.clone());
                        Box::pin(async move {
                            rc.push(value(&config));
                            if value(&config) != 1 {
                                return Ok(());
                            }
                            s.open();
                            r.wait().await;
                            Ok(())
                        })
                    });
                    Box::pin(async move { result.map(|_| ()).map_err(Into::into) })
                }),
                json!({"value": 0}),
                noting_commit(&commit),
            )
            .unwrap();
        settled(&fiber).await.unwrap();

        let first = fiber.update(json!({"value": 1}));
        started.wait().await;
        let updates = [
            fiber.update(json!({"value": 2})),
            fiber.update(json!({"value": 3})),
            fiber.update(json!({"value": -1})),
            fiber.update(json!({"value": -2})),
        ];
        // a pending update is committed when it is applied, not when it is submitted
        assert_eq!(commit.all(), [json!({"value": 1})]);
        release.open();
        first.wait().await.unwrap();

        // as if each update were applied in the order of submission
        let [u2, u3, um1, um2] = updates;
        assert_eq!(u2.wait().await, Err(KernelError::UpdateSuperseded));
        u3.wait().await.unwrap();
        assert!(
            um1.wait()
                .await
                .unwrap_err()
                .to_string()
                .contains("negative value")
        );
        assert!(
            um2.wait()
                .await
                .unwrap_err()
                .to_string()
                .contains("negative value")
        );
        settled(&fiber).await.unwrap();
        assert_eq!(received.all(), [1, 3]);
        assert_eq!(commit.all(), [json!({"value": 1}), json!({"value": 3})]);
        assert_eq!(fiber.config(), json!({"value": 3}));
        assert_eq!(fiber.state(), FiberState::Active);
        root.fiber().dispose().await;
    });
}

#[test]
fn applies_and_commits_an_update_on_a_pending_fiber() {
    kernel(|| async {
        let root = Context::new();
        let applied: Seen<i64> = Seen::default();
        let commit: Seen<Value> = Seen::default();
        let a = applied.clone();
        let fiber = root
            .plugin_with(
                &checked("", Inject::new(["foo"]), non_negative, move |_, config| {
                    a.push(value(&config));
                    Box::pin(async { Ok(()) })
                }),
                json!({"value": 0}),
                noting_commit(&commit),
            )
            .unwrap();

        fiber.update(json!({"value": 1})).wait().await.unwrap();
        assert_eq!(commit.all(), [json!({"value": 1})]);
        assert_eq!(fiber.config(), json!({"value": 1}));
        assert_eq!(fiber.state(), FiberState::Pending);

        let refused = fiber.update(json!({"value": -1})).wait().await.unwrap_err();
        assert!(refused.to_string().contains("negative value"));
        assert_eq!(fiber.config(), json!({"value": 1}));
        assert_eq!(applied.all(), Vec::<i64>::new());
        root.fiber().dispose().await;
    });
}

#[test]
fn keeps_the_update_when_the_commit_throws() {
    // (the `commit` option has no error to give back: one that fails panics)
    let (logs, _guard) = capture_logs();
    kernel(|| async {
        let root = Context::new();
        let fiber = root
            .plugin_with(
                &plugin_fn("", Inject::default(), |ctx, _| {
                    ctx.on_update(|_, _, _| Box::pin(async { Ok(()) }))?;
                    Ok(())
                }),
                json!({"value": 0}),
                FiberOptions {
                    commit: Some(Rc::new(|_, _| panic!("commit failed"))),
                    ..FiberOptions::default()
                },
            )
            .unwrap();
        settled(&fiber).await.unwrap();

        fiber.update(json!({"value": 1})).wait().await.unwrap();
        settled(&fiber).await.unwrap();
        assert_eq!(fiber.config(), json!({"value": 1}));
        assert_eq!(fiber.state(), FiberState::Active);
        assert_eq!(logs.errors(), ["a commit hook panicked: commit failed"]);
        root.fiber().dispose().await;
    });
}

#[test]
#[ignore = "the API cannot express it: the `commit` option (`CommitHook`) is a plain function; it gives back nothing to wait for"]
fn keeps_the_update_when_the_commit_rejects() {
    // Cordis: an async `commit` that rejects; the update is kept, the fiber stays active, and the rejection is logged
    // once.
    unimplemented!("a `commit` option that leaves something to wait for");
}
