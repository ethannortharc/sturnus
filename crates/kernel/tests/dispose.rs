//! Cordis's `tests/dispose.spec.ts` (describe "Effects"), case by case. An effect is set up by a closure that gives
//! back its disposer (`Context::effect(label, execute)`); Cordis's default label is `anonymous`.

mod common;

use common::{Count, Seen, kernel, settled};
use serde_json::Value;
use sturnus_kernel::{Context, Disposer, EffectMeta, Inject, plugin_fn};

#[test]
fn dispose_by_component() {
    kernel(|| async {
        let root = Context::new();
        let dispose = Count::default();
        let d = dispose.clone();
        let fiber = root
            .plugin(
                &plugin_fn("", Inject::default(), move |ctx, _| {
                    let d = d.clone();
                    ctx.effect("test", move || Ok(Some(Disposer::new(move || d.hit()))))?;
                    Ok(())
                }),
                Value::Null,
            )
            .unwrap();
        settled(&fiber).await.unwrap();
        assert_eq!(
            fiber.effects(),
            [EffectMeta {
                label: "test".into(),
                children: vec![]
            }]
        );
        assert_eq!(dispose.get(), 0);
        fiber.dispose().await;
        assert_eq!(dispose.get(), 1);
        fiber.dispose().await;
        assert_eq!(dispose.get(), 1);
    });
}

#[test]
fn dispose_manually() {
    kernel(|| async {
        let root = Context::new();
        let dispose1 = Count::default();
        let d = dispose1.clone();
        let dispose2 = root
            .effect("anonymous", move || {
                Ok(Some(Disposer::new(move || d.hit())))
            })
            .unwrap();
        assert_eq!(
            root.fiber().effects(),
            [EffectMeta {
                label: "anonymous".into(),
                children: vec![]
            }]
        );
        assert_eq!(dispose1.get(), 0);
        dispose2.fire();
        assert_eq!(dispose1.get(), 1);
        dispose2.fire();
        assert_eq!(dispose1.get(), 1);
    });
}

#[test]
#[ignore = "the API cannot express it: an effect is set up by a synchronous closure (`Context::effect`); there is no effect whose setting up is awaited"]
fn async_return_1() {
    // Cordis: `root.effect(async () => { await sleep(100); seq.push(1); return () => seq.push(2) })`; after 100 ms
    // seq is [1]; `await dispose()` makes it [1, 2].
    unimplemented!("an effect set up asynchronously");
}

#[test]
#[ignore = "the API cannot express it: an effect is set up by a synchronous closure (`Context::effect`); there is no effect whose setting up is awaited"]
fn async_return_2() {
    // Cordis: the same effect disposed at once, before it is set up; after 100 ms seq is [1, 2] (its disposer runs
    // when the setting up ends).
    unimplemented!("an effect set up asynchronously");
}

#[test]
fn return_with_error() {
    kernel(|| async {
        let root = Context::new();
        let seq: Seen<i32> = Seen::default();
        let s = seq.clone();
        let fails = true;
        let result = root.effect("anonymous", move || {
            if fails {
                anyhow::bail!("test");
            }
            Ok(Some(Disposer::new(move || s.push(1))))
        });
        assert_eq!(result.unwrap_err().to_string(), "test");
        assert_eq!(seq.all(), Vec::<i32>::new());
    });
}

#[test]
#[ignore = "the API cannot express it: an effect is set up by a synchronous closure (`Context::effect`); there is no effect whose setting up is awaited"]
fn async_return_with_error() {
    // Cordis: `root.effect(async () => { throw new Error('test') })`: awaiting the disposer rejects, and nothing is
    // undone.
    unimplemented!("an effect set up asynchronously");
}
