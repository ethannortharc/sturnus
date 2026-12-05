//! Cordis's `tests/isolate.spec.ts` (describe "Isolation"), case by case. `ctx.foo` is `ctx.get("foo")`; where Cordis
//! reads `undefined` the kernel says why there is nothing.

mod common;

use std::sync::Arc;

use common::{Count, Seen, capture_logs, kernel, settle, settled};
use serde_json::Value;
use sturnus_kernel::{Context, Inject, plugin_async, plugin_fn};

const WITHOUT_INJECT: &str = "cannot get property \"foo\" without inject";

#[test]
fn does_not_expose_own_provisions_across_isolation_boundaries() {
    kernel(|| async {
        let root = Context::new();
        let fiber = root
            .plugin(
                &plugin_async("", Inject::default(), |ctx, _| async move {
                    let isolated = ctx.isolate("foo");
                    isolated.provide("foo", Arc::new(()))?;
                    assert!(isolated.get::<()>("foo").is_ok());
                    assert_eq!(
                        ctx.get::<()>("foo").unwrap_err().to_string(),
                        WITHOUT_INJECT
                    );
                    let inside = plugin_fn("", Inject::default(), |ctx, _| {
                        assert!(ctx.get::<()>("foo").is_ok());
                        Ok(())
                    });
                    settled(&isolated.plugin(&inside, Value::Null)?).await?;
                    let outside = plugin_fn("", Inject::default(), |ctx, _| {
                        assert_eq!(
                            ctx.get::<()>("foo").unwrap_err().to_string(),
                            WITHOUT_INJECT
                        );
                        Ok(())
                    });
                    settled(&ctx.plugin(&outside, Value::Null)?).await?;
                    Ok(())
                }),
                Value::Null,
            )
            .unwrap();
        settled(&fiber).await.unwrap();
        root.fiber().dispose().await;
    });
}

#[test]
fn does_not_inherit_the_injected_view_across_isolation_boundaries() {
    kernel(|| async {
        let root = Context::new();
        root.provide("foo", Arc::new("outer".to_string())).unwrap();
        let results: Seen<String> = Seen::default();
        let r = results.clone();
        let accessing = move || {
            let r = r.clone();
            plugin_fn("", Inject::default(), move |ctx, _| {
                r.push(match ctx.get::<String>("foo") {
                    Ok(value) => value.to_string(),
                    Err(error) => error.to_string(),
                });
                Ok(())
            })
        };
        let fiber = root
            .plugin(
                &plugin_async("", Inject::new(["foo"]), move |ctx, _| {
                    let accessing = accessing.clone();
                    async move {
                        settled(&ctx.plugin(&accessing(), Value::Null)?).await?;
                        settled(&ctx.isolate("foo").plugin(&accessing(), Value::Null)?).await?;
                        // (Cordis then pins the same realm, `ctx.isolate('foo', ctx[Context.isolate].foo)`, and finds
                        // that it still derives an isolation of its own: a context isolated with a label it is given
                        // is not in the kernel's public API)
                        Ok(())
                    }
                }),
                Value::Null,
            )
            .unwrap();
        settled(&fiber).await.unwrap();
        assert_eq!(results.all(), ["outer", WITHOUT_INJECT]);
        root.fiber().dispose().await;
    });
}

#[test]
fn isolated_context() {
    kernel(|| async {
        let root = Context::new();
        let callback = Count::default();
        let dispose = Count::default();
        let (c, d) = (callback.clone(), dispose.clone());
        let component = plugin_fn("", Inject::new(["foo"]), move |ctx, _| {
            c.hit();
            let d = d.clone();
            ctx.defer(move || d.hit())?;
            Ok(())
        });
        let foo = |ctx: &Context| ctx.get::<i32>("foo").ok().map(|v| *v);

        settled(&root.plugin(&component, Value::Null).unwrap())
            .await
            .unwrap();
        let ctx1 = root.isolate("foo");
        settled(&ctx1.plugin(&component, Value::Null).unwrap())
            .await
            .unwrap();
        let ctx2 = root.isolate("foo");
        settled(&ctx2.plugin(&component, Value::Null).unwrap())
            .await
            .unwrap();

        let dispose0 = root.provide("foo", Arc::new(100)).unwrap();
        assert_eq!(foo(&root), Some(100));
        assert_eq!(foo(&ctx1), None);
        assert_eq!(foo(&ctx2), None);
        settle().await;
        assert_eq!(callback.get(), 1);
        assert_eq!(dispose.get(), 0);

        let _dispose1 = ctx1.provide("foo", Arc::new(200)).unwrap();
        assert_eq!(foo(&root), Some(100));
        assert_eq!(foo(&ctx1), Some(200));
        assert_eq!(foo(&ctx2), None);
        settle().await;
        assert_eq!(callback.get(), 2);
        assert_eq!(dispose.get(), 0);

        dispose0.fire();
        assert_eq!(foo(&root), None);
        assert_eq!(foo(&ctx1), Some(200));
        assert_eq!(foo(&ctx2), None);
        settle().await;
        assert_eq!(callback.get(), 2);
        assert_eq!(dispose.get(), 1);

        let _dispose2 = ctx2.provide("foo", Arc::new(300)).unwrap();
        assert_eq!(foo(&root), None);
        assert_eq!(foo(&ctx1), Some(200));
        assert_eq!(foo(&ctx2), Some(300));
        settle().await;
        assert_eq!(callback.get(), 3);
        assert_eq!(dispose.get(), 1);
    });
}

#[test]
fn shared_label() {
    kernel(|| async {
        let root = Context::new();
        let (callback, dispose) = (Count::default(), Count::default());
        let (c, d) = (callback.clone(), dispose.clone());
        let component = plugin_fn("", Inject::new(["foo"]), move |ctx, _| {
            c.hit();
            let d = d.clone();
            ctx.collect(move || d.hit());
            Ok(())
        });

        let label = sturnus_kernel::IsolateLabel::new();
        root.plugin(&component, Value::Null).unwrap();
        let ctx1 = root.isolate_with("foo", label);
        ctx1.plugin(&component, Value::Null).unwrap();
        let ctx2 = root.isolate_with("foo", label);
        ctx2.plugin(&component, Value::Null).unwrap();
        settle().await;
        assert_eq!(callback.get(), 0);

        let dispose0 = root.provide("foo", Arc::new(100)).unwrap();
        assert_eq!(*root.get::<i32>("foo").unwrap(), 100);
        assert!(ctx1.get::<i32>("foo").is_err());
        assert!(ctx2.get::<i32>("foo").is_err());
        settle().await;
        assert_eq!(callback.get(), 1);
        assert_eq!(dispose.get(), 0);

        let dispose12 = ctx1.provide("foo", Arc::new(200)).unwrap();
        assert_eq!(*root.get::<i32>("foo").unwrap(), 100);
        assert_eq!(*ctx1.get::<i32>("foo").unwrap(), 200);
        assert_eq!(*ctx2.get::<i32>("foo").unwrap(), 200);
        settle().await;
        assert_eq!(callback.get(), 3);
        assert_eq!(dispose.get(), 0);

        dispose12.fire();
        assert_eq!(*root.get::<i32>("foo").unwrap(), 100);
        assert!(ctx1.get::<i32>("foo").is_err());
        assert!(ctx2.get::<i32>("foo").is_err());
        settle().await;
        assert_eq!(callback.get(), 3);
        assert_eq!(dispose.get(), 2);
        drop(dispose0);
        root.fiber().dispose().await;
    });
}

#[test]
#[ignore = "the API cannot express it: a service that sends an event as itself (`ctx.emit(this, event)`), heard only in its own realm, needs a sender's filter, which the kernel keeps to itself"]
fn isolated_event() {
    // Cordis: a service `Foo` provided in an isolated context emits an event as itself; the listener in the isolated
    // context hears it, the one on the root does not.
    unimplemented!("an event sent as a service");
}

#[test]
fn keeps_own_provisions_separate_from_the_injected_view() {
    let (logs, _guard) = capture_logs();
    kernel(|| async {
        let root = Context::new();
        root.provide("foo", Arc::new("outer".to_string())).unwrap();
        let reading = |expected: &'static str| {
            plugin_fn("", Inject::default(), move |ctx, _| {
                assert_eq!(*ctx.get::<String>("foo")?, expected);
                Ok(())
            })
        };
        let fiber = root
            .plugin(
                &plugin_async("", Inject::new(["foo"]), move |ctx, _| async move {
                    let first = ctx.isolate("foo");
                    let second = ctx.isolate("foo");
                    let withdraw = first.provide("foo", Arc::new("first".to_string()))?;
                    second.provide("foo", Arc::new("second".to_string()))?;

                    assert_eq!(*ctx.get::<String>("foo")?, "outer");
                    assert_eq!(*first.get::<String>("foo")?, "first");
                    assert_eq!(*second.get::<String>("foo")?, "second");
                    settled(&first.plugin(&reading("first"), Value::Null)?).await?;
                    settled(&second.plugin(&reading("second"), Value::Null)?).await?;

                    withdraw.dispose().await;
                    assert_eq!(*ctx.get::<String>("foo")?, "outer");
                    assert_eq!(
                        first.get::<String>("foo").unwrap_err().to_string(),
                        WITHOUT_INJECT
                    );
                    assert_eq!(*second.get::<String>("foo")?, "second");
                    let c = ctx.clone();
                    ctx.defer(move || {
                        assert_eq!(*c.get::<String>("foo").unwrap(), "outer");
                    })?;
                    Ok(())
                }),
                Value::Null,
            )
            .unwrap();
        settled(&fiber).await.unwrap();
        fiber.dispose().await;
        assert_eq!(logs.errors(), Vec::<String>::new());
        root.fiber().dispose().await;
    });
}
