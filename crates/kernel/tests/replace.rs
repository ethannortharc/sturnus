//! Cordis's `tests/replace.spec.ts` (describe "registry.replace()"), case by case. `root.registry.replace(old, next)`
//! is `root.replace(&old, &next)`. The registry is looked at through `root.plugins()`: a plugin runs by the name it
//! was made with, so `root.registry.get(next)` is the plugin running as `next`, and `registry.keys()` the names.

mod common;

use std::rc::Rc;
use std::sync::Arc;

use common::{Count, Seen, failure, kernel, settle, settled};
use serde_json::{Value, json};
use sturnus_kernel::{
    Context, FiberState, Inject, Plugin, ReplaceEvent, Runtime, ValidationError, plugin_fn,
};

/// `root.registry.get(…)`, by name.
fn runtime(root: &Context, name: &str) -> Rc<Runtime> {
    root.plugins()
        .into_iter()
        .find(|r| r.name() == Some(name))
        .unwrap_or_else(|| panic!("no plugin runs as {name}"))
}

/// `[...root.registry.keys()]`, by name.
fn keys(root: &Context) -> Vec<String> {
    root.plugins()
        .iter()
        .map(|r| r.name().unwrap_or("").to_string())
        .collect()
}

/// A plugin that counts how often it is set up (`mock.fn()`).
fn counting(name: &str, inject: Inject, calls: &Count) -> Rc<dyn Plugin> {
    let calls = calls.clone();
    plugin_fn(name, inject, move |_, _| {
        calls.hit();
        Ok(())
    })
}

fn noop(name: &str) -> Rc<dyn Plugin> {
    plugin_fn(name, Inject::default(), |_, _| Ok(()))
}

#[test]
fn swaps_the_implementation_behind_a_fiber_in_place() {
    kernel(|| async {
        let root = Context::new();
        let dispose_old = Count::default();
        let d = dispose_old.clone();
        let old = plugin_fn("old", Inject::default(), move |ctx, _| {
            let d = d.clone();
            ctx.defer(move || d.hit())?;
            Ok(())
        });
        let next_calls: Seen<Value> = Seen::default();
        let n = next_calls.clone();
        let next = plugin_fn("next", Inject::default(), move |_, config| {
            n.push(config);
            Ok(())
        });
        let fiber = root.plugin(&old, json!({"foo": 1})).unwrap();
        settled(&fiber).await.unwrap();
        let uid = fiber.uid();

        let replaced = root.replace(&old, &next);
        for fiber in &replaced {
            settled(fiber).await.unwrap();
        }

        assert_eq!(replaced.len(), 1);
        assert_eq!(dispose_old.get(), 1);
        assert_eq!(next_calls.all(), [json!({"foo": 1})]);
        // the reference returned by `ctx.use()` stays valid
        assert_eq!(fiber.uid(), uid);
        assert_eq!(fiber.state(), FiberState::Active);
        assert!(Rc::ptr_eq(
            &fiber.runtime().unwrap(),
            &runtime(&root, "next")
        ));
        assert_eq!(keys(&root), ["next"]);
    });
}

#[test]
fn emits_internal_replace_for_each_moved_fiber() {
    kernel(|| async {
        let root = Context::new();
        let (old, next) = (noop("old"), noop("next"));
        let runtimes: Seen<Rc<Runtime>> = Seen::default();
        let r = runtimes.clone();
        root.listen(move |e: &ReplaceEvent| r.push(e.0.runtime().unwrap()))
            .unwrap();
        let a = root.plugin(&old, Value::Null).unwrap();
        settled(&a).await.unwrap();
        let b = root.plugin(&old, Value::Null).unwrap();
        settled(&b).await.unwrap();

        let replaced = root.replace(&old, &next);
        assert_eq!(replaced.len(), 2);
        assert!(replaced.iter().any(|f| f.same(&a)) && replaced.iter().any(|f| f.same(&b)));
        // listeners see the fiber with its new implementation
        let next_runtime = runtime(&root, "next");
        let seen = runtimes.all();
        assert_eq!(seen.len(), 2);
        assert!(seen.iter().all(|r| Rc::ptr_eq(r, &next_runtime)));
    });
}

#[test]
fn validates_the_config_with_the_new_schema() {
    kernel(|| async {
        let root = Context::new();
        let schema = |version: i64| {
            move |value: Value| -> Result<Value, ValidationError> {
                let mut value = value;
                value["version"] = json!(version);
                Ok(value)
            }
        };
        let apply: Seen<Value> = Seen::default();
        let a = apply.clone();
        let old = common::checked("old", Inject::default(), schema(1), |_, _| {
            Box::pin(async { Ok(()) })
        });
        let next = common::checked("next", Inject::default(), schema(2), move |_, config| {
            a.push(config);
            Box::pin(async { Ok(()) })
        });
        settled(&root.plugin(&old, json!({"foo": 1})).unwrap())
            .await
            .unwrap();

        for fiber in root.replace(&old, &next) {
            settled(&fiber).await.unwrap();
        }
        assert_eq!(apply.all()[0], json!({"foo": 1, "version": 2}));
    });
}

#[test]
fn takes_the_dependencies_of_the_new_component() {
    kernel(|| async {
        let root = Context::new();
        let old = noop("old");
        let apply = Count::default();
        let next = counting("next", Inject::new(["dep"]), &apply);
        let fiber = root.plugin(&old, Value::Null).unwrap();
        settled(&fiber).await.unwrap();

        root.replace(&old, &next);
        settled(&fiber).await.unwrap();
        assert_eq!(fiber.inject().names().collect::<Vec<_>>(), ["dep"]);
        assert_eq!(fiber.state(), FiberState::Pending);
        assert_eq!(apply.get(), 0);

        root.provide("dep", Arc::new(())).unwrap();
        settled(&fiber).await.unwrap();
        assert_eq!(fiber.state(), FiberState::Active);
        assert_eq!(apply.get(), 1);
    });
}

#[test]
fn starts_a_pending_fiber_when_the_new_component_drops_the_missing_dependency() {
    kernel(|| async {
        let root = Context::new();
        let old = plugin_fn("old", Inject::new(["missing"]), |_, _| Ok(()));
        let next_calls = Count::default();
        let next = counting("next", Inject::default(), &next_calls);
        let fiber = root.plugin(&old, Value::Null).unwrap();
        settled(&fiber).await.unwrap();
        assert_eq!(fiber.state(), FiberState::Pending);

        root.replace(&old, &next);
        settled(&fiber).await.unwrap();
        assert_eq!(fiber.state(), FiberState::Active);
        assert_eq!(next_calls.get(), 1);
    });
}

#[test]
fn starts_a_pending_fiber_when_the_new_component_injects_an_available_service() {
    kernel(|| async {
        let root = Context::new();
        root.provide("available", Arc::new(())).unwrap();
        let old = plugin_fn("old", Inject::new(["missing"]), |_, _| Ok(()));
        let apply = Count::default();
        let fiber = root.plugin(&old, Value::Null).unwrap();
        settled(&fiber).await.unwrap();
        assert_eq!(fiber.state(), FiberState::Pending);

        root.replace(&old, &counting("", Inject::new(["available"]), &apply));
        settled(&fiber).await.unwrap();
        assert_eq!(fiber.state(), FiberState::Active);
        assert_eq!(apply.get(), 1);
    });
}

#[test]
fn stops_depending_on_a_dependency_that_the_new_component_drops() {
    kernel(|| async {
        let root = Context::new();
        let provider = root
            .plugin(
                &plugin_fn("provider", Inject::default(), |ctx, _| {
                    ctx.provide("dep", Arc::new(()))?;
                    Ok(())
                }),
                Value::Null,
            )
            .unwrap();
        settled(&provider).await.unwrap();
        let old = plugin_fn("old", Inject::new(["dep"]), |_, _| Ok(()));
        let next_calls = Count::default();
        let next = counting("next", Inject::default(), &next_calls);
        let fiber = root.plugin(&old, Value::Null).unwrap();
        settled(&fiber).await.unwrap();

        root.replace(&old, &next);
        settled(&fiber).await.unwrap();
        // the provider does not wait for the fiber to unload, nor is the fiber reloaded
        provider.restart().unwrap();
        tokio::time::timeout(std::time::Duration::from_millis(1000), provider.settled())
            .await
            .expect("not settled")
            .unwrap();
        assert_eq!(fiber.state(), FiberState::Active);
        assert_eq!(next_calls.get(), 1);
    });
}

#[test]
fn reloads_a_consumer_of_a_replaced_service() {
    kernel(|| async {
        let root = Context::new();
        let providing = |name: &'static str| {
            plugin_fn(name, Inject::default(), move |ctx, _| {
                ctx.provide("replaced", Arc::new(name.to_string()))?;
                Ok(())
            })
        };
        let (old, next) = (providing("old"), providing("next"));
        let values: Seen<String> = Seen::default();
        settled(&root.plugin(&old, Value::Null).unwrap())
            .await
            .unwrap();
        let v = values.clone();
        let consumer = root
            .plugin(
                &plugin_fn("", Inject::new(["replaced"]), move |ctx, _| {
                    v.push(ctx.get::<String>("replaced")?.to_string());
                    Ok(())
                }),
                Value::Null,
            )
            .unwrap();
        settled(&consumer).await.unwrap();

        let fiber = root.replace(&old, &next).remove(0);
        settled(&fiber).await.unwrap();
        settled(&consumer).await.unwrap();
        assert_eq!(values.all(), ["old", "next"]);
        assert_eq!(consumer.state(), FiberState::Active);
    });
}

#[test]
fn merges_the_fibers_into_a_registered_component() {
    kernel(|| async {
        let root = Context::new();
        let noting = |name: &str, calls: &Seen<Value>| {
            let calls = calls.clone();
            plugin_fn(name, Inject::default(), move |_, config| {
                calls.push(config);
                Ok(())
            })
        };
        let (old_calls, next_calls) = (Seen::default(), Seen::default());
        let (old, next) = (noting("old", &old_calls), noting("next", &next_calls));
        let a = root.plugin(&old, json!("a")).unwrap();
        settled(&a).await.unwrap();
        let b = root.plugin(&next, json!("b")).unwrap();
        settled(&b).await.unwrap();

        root.replace(&old, &next);
        settled(&a).await.unwrap();

        assert_eq!(root.plugins().len(), 1);
        assert!(Rc::ptr_eq(&a.runtime().unwrap(), &b.runtime().unwrap()));
        let mut configs: Vec<String> = a
            .runtime()
            .unwrap()
            .fibers()
            .iter()
            .map(|f| f.config().as_str().unwrap().to_string())
            .collect();
        configs.sort();
        assert_eq!(configs, ["a", "b"]);
        // the fiber of `next` is not restarted
        assert_eq!(next_calls.all(), [json!("b"), json!("a")]);
    });
}

#[test]
fn restarts_a_failed_fiber() {
    kernel(|| async {
        let root = Context::new();
        let old = plugin_fn("old", Inject::default(), |_, _| anyhow::bail!("failed"));
        let next_calls = Count::default();
        let next = counting("next", Inject::default(), &next_calls);
        let fiber = root.plugin(&old, Value::Null).unwrap();
        let _ = fiber.settled().await;
        assert_eq!(fiber.state(), FiberState::Failed);

        root.replace(&old, &next);
        settled(&fiber).await.unwrap();
        assert_eq!(fiber.state(), FiberState::Active);
        assert_eq!(next_calls.get(), 1);
    });
}

#[test]
fn leaves_a_fiber_failed_when_the_new_component_fails_to_apply() {
    kernel(|| async {
        let root = Context::new();
        let old = noop("old");
        let fiber = root.plugin(&old, Value::Null).unwrap();
        settled(&fiber).await.unwrap();

        root.replace(
            &old,
            &plugin_fn("", Inject::default(), |_, _| anyhow::bail!("failed")),
        );
        assert_eq!(failure(&fiber).await, "failed");
        assert_eq!(fiber.state(), FiberState::Failed);
    });
}

#[test]
fn forwards_the_old_component_to_the_new_one() {
    kernel(|| async {
        let root = Context::new();
        let old_calls = Count::default();
        let old = counting("old", Inject::default(), &old_calls);
        let apply = Count::default();
        let next = counting("next", Inject::new(["dep"]), &apply);
        settled(&root.plugin(&old, Value::Null).unwrap())
            .await
            .unwrap();
        root.replace(&old, &next);

        let fiber = root.plugin(&old, Value::Null).unwrap();
        assert_eq!(fiber.inject().names().collect::<Vec<_>>(), ["dep"]);
        assert!(Rc::ptr_eq(
            &fiber.runtime().unwrap(),
            &runtime(&root, "next")
        ));
        // (`root.registry.get(old)` is `root.registry.get(next)`: asked for by the old one, the new one is found)
        assert!(root.has_plugin(&old) && root.has_plugin(&next));
        // the alias is not a registered component
        assert_eq!(root.plugins().len(), 1);
        assert_eq!(keys(&root), ["next"]);

        root.provide("dep", Arc::new(())).unwrap();
        settle().await;
        assert_eq!(old_calls.get(), 1);
        assert_eq!(apply.get(), 2);
    });
}

#[test]
fn forwards_a_component_that_is_not_registered() {
    kernel(|| async {
        let root = Context::new();
        let (old_calls, next_calls) = (Count::default(), Count::default());
        let old = counting("old", Inject::default(), &old_calls);
        let next = counting("next", Inject::default(), &next_calls);
        assert!(root.replace(&old, &next).is_empty());
        assert_eq!(root.plugins().len(), 0);

        settled(&root.plugin(&old, Value::Null).unwrap())
            .await
            .unwrap();
        assert_eq!(old_calls.get(), 0);
        assert_eq!(next_calls.get(), 1);
    });
}

#[test]
fn follows_a_chain_of_replacements() {
    kernel(|| async {
        let root = Context::new();
        let (a, b, c) = (noop("a"), noop("b"), noop("c"));
        let fiber = root.plugin(&a, Value::Null).unwrap();
        settled(&fiber).await.unwrap();
        root.replace(&a, &b);
        root.replace(&a, &c);
        settled(&fiber).await.unwrap();

        assert!(Rc::ptr_eq(&fiber.runtime().unwrap(), &runtime(&root, "c")));
        assert_eq!(keys(&root), ["c"]);
    });
}

#[test]
fn switches_back_to_a_replaced_component() {
    kernel(|| async {
        let root = Context::new();
        let (a_calls, b_calls) = (Count::default(), Count::default());
        let a = counting("a", Inject::default(), &a_calls);
        let b = counting("b", Inject::default(), &b_calls);
        let fiber = root.plugin(&a, Value::Null).unwrap();
        settled(&fiber).await.unwrap();
        root.replace(&a, &b);
        root.replace(&b, &a);
        settled(&fiber).await.unwrap();

        assert!(Rc::ptr_eq(&fiber.runtime().unwrap(), &runtime(&root, "a")));
        assert_eq!(keys(&root), ["a"]);
        assert_eq!(a_calls.get(), 2);
    });
}

#[test]
fn unregisters_the_new_component_when_its_last_fiber_is_disposed() {
    kernel(|| async {
        let root = Context::new();
        let (old, next) = (noop("old"), noop("next"));
        let fiber = root.plugin(&old, Value::Null).unwrap();
        settled(&fiber).await.unwrap();
        root.replace(&old, &next);
        settled(&fiber).await.unwrap();

        fiber.dispose().await;
        assert_eq!(root.plugins().len(), 0);
        assert!(!root.has_plugin(&next));
    });
}
