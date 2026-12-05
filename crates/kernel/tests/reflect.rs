//! Cordis's `tests/reflect.spec.ts` (describe "Reflect"), case by case. `ctx.foo` is `ctx.get("foo")`,
//! `ctx.foo = value` is `ctx.set("foo", value)`, `ctx.provide("foo")` without a value is `ctx.declare("foo")`.

mod common;

use std::sync::Arc;

use common::{Seen, kernel, settled, start};
use serde_json::{Value, json};
use sturnus_kernel::{Context, FiberState, Inject, StatusEvent, plugin_fn};

#[test]
fn access_check() {
    kernel(|| async {
        let root = Context::new();

        // (`ctx['prototype']` and `ctx.constructor` are JavaScript's)
        let first = plugin_fn("", Inject::default(), |ctx, _| {
            assert_eq!(
                ctx.get::<i32>("bar").unwrap_err().to_string(),
                "cannot get property \"bar\" without inject"
            );
            assert_eq!(
                ctx.set("bar", Arc::new(0)).unwrap_err().to_string(),
                "cannot set property \"bar\" without provide"
            );
            Ok(())
        });
        settled(&root.plugin(&first, Value::Null).unwrap())
            .await
            .unwrap();

        let second = plugin_fn("", Inject::default(), |ctx, _| {
            assert_eq!(
                ctx.set("foo", Arc::new(0)).unwrap_err().to_string(),
                "cannot set property \"foo\" without provide"
            );
            assert!(ctx.declare("foo").is_ok());
            assert_eq!(
                ctx.declare("foo").unwrap_err().to_string(),
                "service \"foo\" has been registered at <root>"
            );
            assert!(ctx.set("foo", Arc::new(0)).is_ok());
            Ok(())
        });
        settled(&root.plugin(&second, Value::Null).unwrap())
            .await
            .unwrap();
    });
}

#[test]
fn service_inject_leak() {
    kernel(|| async {
        let root = Context::new();
        root.declare("foo").unwrap();
        root.set("foo", Arc::new(json!({"bar": 1}).to_string()))
            .unwrap();
        let fiber = root.inject(Inject::new(["foo"]), |_| Ok(())).unwrap();
        settled(&fiber).await.unwrap();
        assert!(fiber.ctx().unwrap().get::<String>("foo").is_ok());
        fiber.dispose().await;
        assert_eq!(
            fiber
                .ctx()
                .unwrap()
                .get::<String>("foo")
                .unwrap_err()
                .to_string(),
            "cannot get required service \"foo\" in inactive context"
        );
    });
}

#[test]
fn does_not_load_a_fiber_disposed_during_service_notification() {
    kernel(|| async {
        let root = Context::new();
        let apply: Seen<i64> = Seen::default();
        let a = apply.clone();
        let component = plugin_fn("", Inject::new(["foo"]), move |_, config| {
            a.push(config["id"].as_i64().unwrap());
            Ok(())
        });
        let fiber1 = root.plugin(&component, json!({"id": 1})).unwrap();
        let fiber2 = root.plugin(&component, json!({"id": 2})).unwrap();
        let (f1, f2) = (fiber1.clone(), fiber2.clone());
        root.listen(move |e: &StatusEvent| {
            if e.fiber.same(&f1) && e.fiber.state() == FiberState::Loading {
                // (`fiber2.dispose()`, not waited for)
                let f2 = f2.clone();
                start(async move { f2.dispose().await });
            }
        })
        .unwrap();

        root.provide("foo", Arc::new(())).unwrap();
        settled(&fiber1).await.unwrap();
        assert_eq!(apply.all(), [1]);
        assert_eq!(fiber2.state(), FiberState::Disposed);
        root.fiber().dispose().await;
    });
}
