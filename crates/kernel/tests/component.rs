//! Cordis's `tests/component.spec.ts`, case by case. A component of Cordis (a function, an object with `apply`, a
//! class) is a `Plugin` here; one that returns a disposer defers it on its context.

mod common;

use std::rc::Rc;

use common::{Count, Log, Seen, kernel, settled};
use serde_json::{Value, json};
use sturnus_kernel::{
    Context, Disposer, Event, Flow, Inject, KernelError, LocalBoxFuture, Plugin, plugin_async,
    plugin_fn,
};

/// Cordis's `event` of the tests (`'custom-event'`).
struct CustomEvent;
impl Event for CustomEvent {
    type Reply = ();
}

#[test]
fn apply_functional_component() {
    kernel(|| async {
        let root = Context::new();
        let calls: Seen<Value> = Seen::default();
        let c = calls.clone();
        let callback = plugin_fn("", Inject::default(), move |_, config| {
            c.push(config);
            Ok(())
        });
        let options = json!({"foo": "bar"});
        settled(&root.plugin(&callback, options.clone()).unwrap())
            .await
            .unwrap();

        assert_eq!(calls.all(), [options]);
    });
}

#[test]
fn apply_object_component() {
    struct Component {
        calls: Seen<Value>,
    }
    impl Plugin for Component {
        fn apply(&self, _ctx: Context, config: Value) -> LocalBoxFuture<anyhow::Result<()>> {
            self.calls.push(config);
            Box::pin(async { Ok(()) })
        }
    }
    kernel(|| async {
        let root = Context::new();
        let calls: Seen<Value> = Seen::default();
        let options = json!({"bar": "foo"});
        let component: Rc<dyn Plugin> = Rc::new(Component {
            calls: calls.clone(),
        });
        settled(&root.plugin(&component, options.clone()).unwrap())
            .await
            .unwrap();

        assert_eq!(calls.all(), [options]);
    });
}

#[test]
fn apply_component_through_deprecated_ctx_plugin() {
    kernel(|| async {
        let root = Context::new();
        let calls: Seen<Value> = Seen::default();
        let c = calls.clone();
        let callback = plugin_fn("", Inject::default(), move |_, config| {
            c.push(config);
            Ok(())
        });
        let options = json!({"foo": "bar"});
        let fiber = root.plugin(&callback, options.clone()).unwrap();
        settled(&fiber).await.unwrap();

        assert_eq!(calls.all(), [options]);
        // (`root.registry.get(callback)`: the one plugin that runs)
        assert_eq!(root.plugins().len(), 1);
        assert!(Rc::ptr_eq(&fiber.runtime().unwrap(), &root.plugins()[0]));
    });
}

#[test]
fn inactive_context() {
    kernel(|| async {
        let root = Context::new();
        let calls = Count::default();
        let thrown = Log::default();
        let (c, t) = (calls.clone(), thrown.clone());
        let fiber = root
            .plugin(
                &plugin_fn("", Inject::default(), move |ctx, _| {
                    let (ctx, c, t) = (ctx.clone(), c.clone(), t.clone());
                    // (what is said is noted, and looked at after: a disposer that panics is only logged)
                    ctx.clone().defer(move || {
                        let callback = plugin_fn("", Inject::default(), move |_, _| {
                            c.hit();
                            Ok(())
                        });
                        t.push(format!("{:?}", ctx.plugin(&callback, Value::Null).err()));
                        t.push(format!(
                            "{:?}",
                            ctx.effect("anonymous", || Ok(Some(Disposer::new(|| {}))))
                                .err()
                        ));
                        t.push(format!(
                            "{:?}",
                            ctx.on(|_: &CustomEvent| Ok(Flow::Pass)).err()
                        ));
                    })?;
                    Ok(())
                }),
                Value::Null,
            )
            .unwrap();
        fiber.dispose().await;

        // (as in Cordis, the fiber is disposed before its load goes on, so the plugin is never set up and the checks
        // in its disposer are not reached: what is checked is what would be refused, were they)
        let inactive = format!("{:?}", Some(KernelError::InactiveEffect));
        assert!(thrown.all().iter().all(|t| *t == inactive));
        assert_eq!(
            KernelError::InactiveEffect.to_string(),
            "cannot create effect on inactive context"
        );
        assert_eq!(calls.get(), 0);
    });
}

#[test]
fn context_inspect() {
    struct Bar;
    impl Plugin for Bar {
        fn name(&self) -> &str {
            "bar"
        }
        fn apply(&self, ctx: Context, _: Value) -> LocalBoxFuture<anyhow::Result<()>> {
            assert_eq!(format!("{ctx:?}"), "Context <bar>");
            Box::pin(async { Ok(()) })
        }
    }
    // (a class component: its name is the class's)
    struct Qux;
    impl Plugin for Qux {
        fn name(&self) -> &str {
            "Qux"
        }
        fn apply(&self, ctx: Context, _: Value) -> LocalBoxFuture<anyhow::Result<()>> {
            assert_eq!(format!("{ctx:?}"), "Context <Qux>");
            Box::pin(async { Ok(()) })
        }
    }
    kernel(|| async {
        let root = Context::new();

        assert_eq!(format!("{root:?}"), "Context <root>");

        let anonymous = plugin_fn("", Inject::default(), |ctx, _| {
            assert_eq!(format!("{ctx:?}"), "Context <root>");
            Ok(())
        });
        settled(&root.plugin(&anonymous, Value::Null).unwrap())
            .await
            .unwrap();

        let foo = plugin_fn("foo", Inject::default(), |ctx, _| {
            assert_eq!(format!("{ctx:?}"), "Context <foo>");
            Ok(())
        });
        settled(&root.plugin(&foo, Value::Null).unwrap())
            .await
            .unwrap();

        let bar: Rc<dyn Plugin> = Rc::new(Bar);
        settled(&root.plugin(&bar, Value::Null).unwrap())
            .await
            .unwrap();

        let qux: Rc<dyn Plugin> = Rc::new(Qux);
        settled(&root.plugin(&qux, Value::Null).unwrap())
            .await
            .unwrap();
    });
}

#[test]
fn nested_components() {
    kernel(|| async {
        let callback = Count::default();
        let cb = callback.clone();
        let component = plugin_async("", Inject::default(), move |ctx, _| {
            let cb = cb.clone();
            async move {
                let c = cb.clone();
                ctx.listen(move |_: &CustomEvent| c.hit())?;
                let middle = plugin_async("", Inject::default(), move |ctx, _| {
                    let cb = cb.clone();
                    async move {
                        let c = cb.clone();
                        ctx.listen(move |_: &CustomEvent| c.hit())?;
                        let inner = plugin_fn("", Inject::default(), move |ctx, _| {
                            let c = cb.clone();
                            ctx.listen(move |_: &CustomEvent| c.hit())?;
                            Ok(())
                        });
                        settled(&ctx.plugin(&inner, Value::Null)?).await
                    }
                });
                settled(&ctx.plugin(&middle, Value::Null)?).await
            }
        });

        let root = Context::new();
        let c = callback.clone();
        root.listen(move |_: &CustomEvent| c.hit()).unwrap();
        let fiber = root.plugin(&component, Value::Null).unwrap();
        settled(&fiber).await.unwrap();

        // 4 handlers by now
        assert_eq!(callback.get(), 0);
        assert_eq!(root.plugins().len(), 3);
        root.emit(&CustomEvent).unwrap();
        assert_eq!(callback.get(), 4);

        // only 1 handler left
        callback.reset();
        fiber.dispose().await;
        assert_eq!(root.plugins().len(), 0);
        root.emit(&CustomEvent).unwrap();
        assert_eq!(callback.get(), 1);

        // subsequent calls should be noop
        callback.reset();
        fiber.dispose().await;
        assert_eq!(root.plugins().len(), 0);
        root.emit(&CustomEvent).unwrap();
        assert_eq!(callback.get(), 1);
    });
}

#[test]
fn compare_snapshot() {
    // (Cordis compares the table of listeners, which the kernel keeps to itself; here it is counted by the listeners
    // of the event that hear it. The kernel has no listeners of its own that a plugin could leave behind)
    kernel(|| async {
        let heard = Count::default();
        let h = heard.clone();
        let component = plugin_async("", Inject::default(), move |ctx, _| {
            let h = h.clone();
            async move {
                let c = h.clone();
                ctx.listen(move |_: &CustomEvent| c.hit())?;
                let middle = plugin_async("", Inject::default(), move |ctx, _| {
                    let h = h.clone();
                    async move {
                        let c = h.clone();
                        ctx.listen(move |_: &CustomEvent| c.hit())?;
                        let inner = plugin_fn("", Inject::default(), move |ctx, _| {
                            let c = h.clone();
                            ctx.listen(move |_: &CustomEvent| c.hit())?;
                            Ok(())
                        });
                        settled(&ctx.plugin(&inner, Value::Null)?).await
                    }
                });
                settled(&ctx.plugin(&middle, Value::Null)?).await
            }
        });

        let root = Context::new();
        let snapshot = || {
            heard.reset();
            root.emit(&CustomEvent).unwrap();
            heard.get()
        };
        let before = snapshot();
        let fiber = root.plugin(&component, Value::Null).unwrap();
        settled(&fiber).await.unwrap();
        let after = snapshot();
        fiber.dispose().await;
        assert_eq!(before, snapshot());
        settled(&root.plugin(&component, Value::Null).unwrap())
            .await
            .unwrap();
        assert_eq!(after, snapshot());
    });
}

#[test]
fn root_dispose() {
    kernel(|| async {
        let root = Context::new();
        let dispose = Count::default();
        let d = dispose.clone();
        let fiber = root
            .plugin(
                &plugin_fn("", Inject::default(), move |ctx, _| {
                    let d = d.clone();
                    ctx.defer(move || d.hit())?;
                    Ok(())
                }),
                Value::Null,
            )
            .unwrap();
        assert_eq!(root.fiber().uid(), Some(0));
        assert_eq!(fiber.uid(), Some(1));
        assert_eq!(dispose.get(), 0);
        // (`root.fiber['_disposables']`: what is set up on the root fiber, here the one `ctx.use()`)
        assert_eq!(root.fiber().effects().len(), 1);
        root.fiber().dispose().await;
        assert_eq!(root.fiber().uid(), Some(0));
        assert_eq!(fiber.uid(), None);
        assert_eq!(dispose.get(), 1);
        assert_eq!(root.fiber().effects().len(), 0);
        root.fiber().dispose().await;
        assert_eq!(root.fiber().uid(), Some(0));
        assert_eq!(fiber.uid(), None);
        assert_eq!(dispose.get(), 1);
        assert_eq!(root.fiber().effects().len(), 0);
    });
}

#[test]
fn service_init() {
    // (a class with `[Service.init]`: its setting up is the plugin's `apply`, and what that gives back to undo is
    // deferred)
    struct Foo {
        start: Count,
        stop: Count,
    }
    impl Plugin for Foo {
        fn name(&self) -> &str {
            "Foo"
        }
        fn apply(&self, ctx: Context, _: Value) -> LocalBoxFuture<anyhow::Result<()>> {
            self.start.hit();
            let stop = self.stop.clone();
            let result = ctx.defer(move || stop.hit()).map(|_| ());
            Box::pin(async move { Ok(result?) })
        }
    }
    kernel(|| async {
        let (start, stop) = (Count::default(), Count::default());
        let root = Context::new();
        let foo: Rc<dyn Plugin> = Rc::new(Foo {
            start: start.clone(),
            stop: stop.clone(),
        });
        let fiber = root.plugin(&foo, Value::Null).unwrap();
        settled(&fiber).await.unwrap();
        assert_eq!(start.get(), 1);
        assert_eq!(stop.get(), 0);
        fiber.dispose().await;
        assert_eq!(start.get(), 1);
        assert_eq!(stop.get(), 1);
    });
}
