//! Cordis's `tests/intercept.spec.ts` (describe "Intercept"), case by case. Cordis's service `Foo` reads what is said
//! to it with `this[Service.resolveIntercept]()`, from the context it is used from; here that context asks
//! `ctx.intercepted("foo")`.

mod common;

use std::sync::Arc;

use common::{Seen, kernel, settled};
use serde_json::{Value, json};
use sturnus_kernel::{Context, Inject, Plugin, plugin_async, plugin_fn};

/// The service `Foo`, provided as `foo`.
fn foo() -> std::rc::Rc<dyn Plugin> {
    plugin_fn("Foo", Inject::default(), |ctx, _| {
        ctx.provide("foo", Arc::new(()))?;
        Ok(())
    })
}

/// `ctx.foo.config()`
fn config(ctx: &Context) -> Value {
    Value::Object(ctx.intercepted("foo"))
}

fn injecting(config: Value) -> Inject {
    Inject::default().with("foo", config)
}

#[test]
fn merge_context_intercepts_from_outer_to_inner() {
    kernel(|| async {
        let root = Context::new();
        settled(&root.plugin(&foo(), Value::Null).unwrap())
            .await
            .unwrap();
        assert_eq!(config(&root), json!({}));
        let ctx = root
            .intercept("foo", json!({"a": 1, "b": 1}))
            .intercept("foo", json!({"b": 2}));
        assert_eq!(config(&ctx), json!({"a": 1, "b": 2}));
    });
}

#[test]
fn merge_injected_config_under_context_intercepts() {
    kernel(|| async {
        let root = Context::new();
        settled(&root.plugin(&foo(), Value::Null).unwrap())
            .await
            .unwrap();
        let seen: Seen<Value> = Seen::default();
        let s = seen.clone();
        let fiber = root
            .intercept("foo", json!({"b": 2}))
            .inject(injecting(json!({"a": 1, "b": 1})), move |ctx| {
                s.push(config(&ctx.intercept("foo", json!({"c": 3}))));
                Ok(())
            })
            .unwrap();
        settled(&fiber).await.unwrap();
        assert_eq!(seen.all(), [json!({"a": 1, "b": 2, "c": 3})]);
    });
}

#[test]
fn take_injected_config_from_the_declaring_fiber() {
    kernel(|| async {
        let root = Context::new();
        settled(&root.plugin(&foo(), Value::Null).unwrap())
            .await
            .unwrap();
        let configs: Seen<Value> = Seen::default();
        let c = configs.clone();
        let fiber = root
            .plugin(
                &plugin_async("", injecting(json!({"a": 1})), move |ctx, _| {
                    let c = c.clone();
                    async move {
                        // no declaration of its own, so the access is admitted by the outer fiber
                        let c1 = c.clone();
                        let inner = plugin_fn("", Inject::default(), move |ctx, _| {
                            c1.push(config(ctx));
                            Ok(())
                        });
                        settled(&ctx.plugin(&inner, Value::Null)?).await?;
                        // the nearest declaration wins, and the outer one is not merged in
                        let c2 = c.clone();
                        settled(&ctx.inject(injecting(json!({"b": 2})), move |ctx| {
                            c2.push(config(ctx));
                            Ok(())
                        })?)
                        .await?;
                        Ok(())
                    }
                }),
                Value::Null,
            )
            .unwrap();
        settled(&fiber).await.unwrap();
        assert_eq!(configs.all(), [json!({"a": 1}), json!({"b": 2})]);
    });
}

#[test]
fn stop_looking_for_injected_config_at_an_isolation_boundary() {
    kernel(|| async {
        let root = Context::new();
        settled(&root.plugin(&foo(), Value::Null).unwrap())
            .await
            .unwrap();
        let label = sturnus_kernel::IsolateLabel::new();
        settled(
            &root
                .isolate_with("foo", label)
                .plugin(&foo(), Value::Null)
                .unwrap(),
        )
        .await
        .unwrap();
        let seen: Seen<Value> = Seen::default();
        let s = seen.clone();
        let fiber = root
            .plugin(
                &plugin_async("", injecting(json!({"a": 1})), move |ctx, _| {
                    let s = s.clone();
                    async move {
                        let inner = plugin_fn("", Inject::default(), move |ctx, _| {
                            s.push(config(&ctx.isolate_with("foo", label)));
                            Ok(())
                        });
                        settled(&ctx.plugin(&inner, Value::Null)?).await?;
                        Ok(())
                    }
                }),
                Value::Null,
            )
            .unwrap();
        settled(&fiber).await.unwrap();
        assert_eq!(seen.all(), [json!({})]);
    });
}

#[test]
fn take_no_injected_config_for_own_provisions() {
    kernel(|| async {
        let root = Context::new();
        settled(&root.plugin(&foo(), Value::Null).unwrap())
            .await
            .unwrap();
        let configs: Seen<Vec<Value>> = Seen::default();
        let c = configs.clone();
        let fiber = root
            .inject(injecting(json!({"a": 1})), move |ctx| {
                let isolated = ctx.isolate("foo");
                // (`new Foo(isolated)`)
                isolated.provide("foo", Arc::new(()))?;
                // the injected config belongs to the dependency, not to the service the fiber provides itself
                c.push(vec![
                    config(ctx),
                    config(&isolated),
                    config(&isolated.intercept("foo", json!({"b": 2}))),
                ]);
                Ok(())
            })
            .unwrap();
        settled(&fiber).await.unwrap();
        assert_eq!(
            configs.all(),
            [vec![json!({"a": 1}), json!({}), json!({"b": 2})]]
        );
    });
}

#[test]
#[ignore = "the API cannot express it: `Context::intercepted` gives the configs merged as `Object.assign` merges them; a service's own way of merging them (`Service.mergeIntercept`) cannot be had"]
fn custom_merge() {
    // Cordis: a service whose `mergeIntercept` joins the `tags` of every config, outermost first: `{ tags: ['inject',
    // 'outer', 'inner'] }`.
    unimplemented!("the configs said to a service, one by one");
}
