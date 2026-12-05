//! Cordis's `tests/service.spec.ts` (describe "Service"), case by case. A service class of Cordis is a plugin that
//! provides its value under its name; what its `[Service.init]` does is the rest of the plugin's setting up, and
//! what that gives back to undo is deferred.

mod common;

use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use common::{Count, Latch, Log, kernel, settle, settled, sleep};
use serde_json::{Value, json};
use sturnus_kernel::{
    Context, Disposer, Event, FiberState, Inject, Plugin, plugin_async, plugin_fn,
};

struct CustomEvent;
impl Event for CustomEvent {
    type Reply = ();
}

#[test]
fn pending_inject() {
    kernel(|| async {
        // (the class `Foo`: provides `foo`, and its `[Service.init]` waits for `custom-event`)
        let foo = plugin_async("Foo", Inject::default(), |ctx, _| async move {
            ctx.provide("foo", Arc::new(()))?;
            let heard = Latch::default();
            let h = heard.clone();
            ctx.listen(move |_: &CustomEvent| h.open())?;
            heard.wait().await;
            Ok(())
        });

        let root = Context::new();

        let callback = Count::default();
        let c = callback.clone();
        root.inject(Inject::new(["foo"]), move |_| {
            c.hit();
            Ok(())
        })
        .unwrap();
        assert_eq!(callback.get(), 0);

        // inject should be blocked by `Service.init`
        root.plugin(&foo, Value::Null).unwrap();
        settle().await;
        assert_eq!(callback.get(), 0);

        root.emit(&CustomEvent).unwrap();
        settle().await;
        assert_eq!(callback.get(), 1);
    });
}

#[test]
#[ignore = "the API cannot express it: the table of listeners is the kernel's own (Cordis looks into `events._hooks`)"]
fn compare_snapshot() {
    // Cordis: a service `Test` that puts `ctx.inject(['test'], ...)` inside itself leaves the table of listeners as it
    // found it when disposed, and as it was the first time when used again.
    unimplemented!("looking into the table of listeners");
}

#[test]
fn multiple_injects() {
    kernel(|| async {
        let (foo, bar, qux) = (Count::default(), Count::default(), Count::default());
        let service = |name: &'static str, inject: &[&str], init: &Count| {
            let init = init.clone();
            plugin_fn(name, Inject::new(inject.iter().copied()), move |ctx, _| {
                ctx.provide(&name.to_lowercase(), Arc::new(()))?;
                init.hit();
                Ok(())
            })
        };
        let foo_service = service("Foo", &["qux"], &foo);
        let bar_service = service("Bar", &["foo", "qux"], &bar);
        let qux_service = service("Qux", &[], &qux);

        let root = Context::new();
        settled(&root.plugin(&foo_service, Value::Null).unwrap())
            .await
            .unwrap();
        settled(&root.plugin(&bar_service, Value::Null).unwrap())
            .await
            .unwrap();
        settled(&root.plugin(&qux_service, Value::Null).unwrap())
            .await
            .unwrap();
        settle().await;
        assert_eq!(foo.get(), 1);
        assert_eq!(bar.get(), 1);
        assert_eq!(qux.get(), 1);
    });
}

/// The service `Foo` of the cases below: active from its `[Service.init]` until what that gives back is undone.
struct Foo {
    active: AtomicBool,
}

fn foo_service(seq: &Log) -> Rc<dyn Plugin> {
    let seq = seq.clone();
    plugin_fn("Foo", Inject::default(), move |ctx, _| {
        let service = Arc::new(Foo {
            active: AtomicBool::new(false),
        });
        ctx.provide("foo", service.clone())?;
        // (`[Service.init]`)
        service.active.store(true, Ordering::SeqCst);
        let seq = seq.clone();
        ctx.defer(move || {
            service.active.store(false, Ordering::SeqCst);
            seq.push("foo");
        })?;
        Ok(())
    })
}

fn dependent(seq: &Log) -> impl Fn(&Context) -> anyhow::Result<()> + 'static {
    let seq = seq.clone();
    move |ctx| {
        let (c, seq) = (ctx.clone(), seq.clone());
        ctx.effect("anonymous", move || {
            Ok(Some(Disposer::new_async(move || async move {
                sleep(10).await;
                seq.push(match c.get::<Foo>("foo") {
                    Ok(service) if service.active.load(Ordering::SeqCst) => "dependent".to_string(),
                    Ok(_) => "dependent (stale)".to_string(),
                    Err(e) => format!("dependent ({e})"),
                });
            })))
        })?;
        Ok(())
    }
}

#[test]
fn dispose_dependents_before_provider() {
    kernel(|| async {
        let root = Context::new();
        let seq = Log::default();
        let s = seq.clone();
        let fiber = root
            .plugin(
                &plugin_fn("", Inject::default(), move |ctx, _| {
                    ctx.plugin(&foo_service(&s), Value::Null)?;
                    ctx.inject(Inject::new(["foo"]), dependent(&s))?;
                    Ok(())
                }),
                Value::Null,
            )
            .unwrap();
        settle().await;
        fiber.dispose().await;
        assert_eq!(seq.all(), ["dependent", "foo"]);
    });
}

#[test]
fn dispose_dependents_before_provider_restarts() {
    kernel(|| async {
        let root = Context::new();
        let seq = Log::default();
        let fiber = root.plugin(&foo_service(&seq), Value::Null).unwrap();
        let callback = Count::default();
        let c = callback.clone();
        let dependent = dependent(&seq);
        root.inject(Inject::new(["foo"]), move |ctx| {
            c.hit();
            dependent(ctx)
        })
        .unwrap();
        settle().await;
        assert_eq!(callback.get(), 1);
        fiber.restart().unwrap();
        settled(&fiber).await.unwrap();
        assert_eq!(seq.all(), ["dependent", "foo"]);
        settle().await;
        assert_eq!(callback.get(), 2);
    });
}

#[test]
fn keeps_the_service_available_while_its_provider_is_updating() {
    kernel(|| async {
        let root = Context::new();
        let started = Latch::default();
        let release = Latch::default();
        let (s, r) = (started.clone(), release.clone());
        let provider = root
            .plugin(
                &plugin_fn("", Inject::default(), move |ctx, _| {
                    ctx.provide("foo", Arc::new(json!({"value": 1}).to_string()))?;
                    let (s, r) = (s.clone(), r.clone());
                    ctx.on_update(move |_, _, _| {
                        let (s, r) = (s.clone(), r.clone());
                        Box::pin(async move {
                            s.open();
                            r.wait().await;
                            Ok(())
                        })
                    })?;
                    Ok(())
                }),
                Value::Null,
            )
            .unwrap();
        settled(&provider).await.unwrap();
        let consumer = Count::default();
        let updating = provider.update(json!({}));
        started.wait().await;
        assert_eq!(provider.state(), FiberState::Updating);

        // a strict lookup and a new consumer both see the provider
        assert!(root.has("foo"));
        assert_eq!(*root.get::<String>("foo").unwrap(), r#"{"value":1}"#);
        let c = consumer.clone();
        let child = root
            .inject(Inject::new(["foo"]), move |_| {
                c.hit();
                Ok(())
            })
            .unwrap();
        settled(&child).await.unwrap();
        assert_eq!(consumer.get(), 1);

        release.open();
        updating.wait().await.unwrap();
        settled(&provider).await.unwrap();
        assert_eq!(provider.state(), FiberState::Active);
        assert_eq!(
            *child.ctx().unwrap().get::<String>("foo").unwrap(),
            r#"{"value":1}"#
        );
        root.fiber().dispose().await;
    });
}

#[test]
fn dispose_dependents_before_isolated_provider() {
    kernel(|| async {
        let root = Context::new();
        // (Cordis isolates `foo` with one label in two places: the user put in `root.isolate('foo', label)`, the
        // provider providing from `ctx.isolate('foo', label)`. A label cannot be given here, so both are put in one
        // isolated context, which is the same realm)
        let realm = root.isolate("foo");
        let callback = Count::default();
        let dispose = Count::default();
        let (c, d) = (callback.clone(), dispose.clone());
        realm
            .inject(Inject::new(["foo"]), move |ctx| {
                c.hit();
                let d = d.clone();
                ctx.defer(move || d.hit())?;
                Ok(())
            })
            .unwrap();
        let fiber = realm
            .plugin(
                &plugin_fn("", Inject::default(), |ctx, _| {
                    ctx.provide("foo", Arc::new(()))?;
                    Ok(())
                }),
                Value::Null,
            )
            .unwrap();
        settle().await;
        assert_eq!(callback.get(), 1);
        fiber.dispose().await;
        assert_eq!(dispose.get(), 1);
    });
}
