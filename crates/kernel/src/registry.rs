//! Plugins, and the fibers each runs as.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use serde_json::Value;

use crate::context::Context;
use crate::disposer::LocalBoxFuture;
use crate::error::{KernelError, ValidationError};
use crate::fiber::{Fiber, FiberOptions};
use crate::util::DisposableList;

/// The services a plugin needs, each with what it says to that service (its `intercept` config), or nothing.
/// A fiber of the plugin is loaded only while every one of them is there, and loaded anew when one is replaced.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Inject(pub(crate) Vec<(String, Value)>);

impl Inject {
    pub fn new<I: IntoIterator<Item = S>, S: Into<String>>(names: I) -> Self {
        Inject(names.into_iter().map(|n| (n.into(), Value::Null)).collect())
    }

    /// One more service, with what is said to it.
    pub fn with(mut self, name: impl Into<String>, config: Value) -> Self {
        let name = name.into();
        match self.0.iter_mut().find(|(n, _)| *n == name) {
            Some(slot) => slot.1 = config,
            None => self.0.push((name, config)),
        }
        self
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(|(n, _)| n.as_str())
    }

    pub fn has(&self, name: &str) -> bool {
        self.0.iter().any(|(n, _)| n == name)
    }

    pub fn get(&self, name: &str) -> Option<&Value> {
        self.0.iter().find(|(n, _)| n == name).map(|(_, v)| v)
    }
}

/// Something that can be put into a context: what Cordis calls a component.
pub trait Plugin: 'static {
    /// The name its fibers go by.
    fn name(&self) -> &str {
        ""
    }

    /// The services it needs.
    fn inject(&self) -> Inject {
        Inject::default()
    }

    /// The config as it is to be used: checked, and with what was left out filled in.
    fn config(&self, config: Value) -> Result<Value, ValidationError> {
        Ok(config)
    }

    /// Set it up in `ctx`. Everything set up through `ctx` is undone when the fiber unloads.
    fn apply(&self, ctx: Context, config: Value) -> LocalBoxFuture<anyhow::Result<()>>;
}

type ApplyFn = dyn Fn(Context, Value) -> LocalBoxFuture<anyhow::Result<()>>;

/// A plugin made of a function.
pub struct FnPlugin {
    name: String,
    inject: Inject,
    apply: Box<ApplyFn>,
}

impl Plugin for FnPlugin {
    fn name(&self) -> &str {
        &self.name
    }

    fn inject(&self) -> Inject {
        self.inject.clone()
    }

    fn apply(&self, ctx: Context, config: Value) -> LocalBoxFuture<anyhow::Result<()>> {
        (self.apply)(ctx, config)
    }
}

/// A plugin of a function that is done when it returns.
pub fn plugin_fn(
    name: &str,
    inject: Inject,
    apply: impl Fn(&Context, Value) -> anyhow::Result<()> + 'static,
) -> Rc<dyn Plugin> {
    Rc::new(FnPlugin {
        name: name.to_string(),
        inject,
        apply: Box::new(move |ctx, config| {
            let result = apply(&ctx, config);
            Box::pin(async move { result })
        }),
    })
}

/// A plugin of a function whose setting up takes time.
pub fn plugin_async<F>(
    name: &str,
    inject: Inject,
    apply: impl Fn(Context, Value) -> F + 'static,
) -> Rc<dyn Plugin>
where
    F: std::future::Future<Output = anyhow::Result<()>> + 'static,
{
    Rc::new(FnPlugin {
        name: name.to_string(),
        inject,
        apply: Box::new(move |ctx, config| Box::pin(apply(ctx, config))),
    })
}

pub(crate) fn key_of(plugin: &Rc<dyn Plugin>) -> usize {
    Rc::as_ptr(plugin) as *const () as usize
}

/// A plugin as it runs: its fibers, one for each time it was put somewhere.
pub struct Runtime {
    pub(crate) key: Cell<usize>,
    pub(crate) name: Option<String>,
    pub(crate) plugin: RefCell<Rc<dyn Plugin>>,
    pub(crate) fibers: RefCell<DisposableList<Fiber>>,
}

impl Runtime {
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    pub fn fibers(&self) -> Vec<Fiber> {
        self.fibers.borrow().values()
    }
}

#[derive(Default)]
pub(crate) struct Registry {
    counter: Cell<u64>,
    internal: RefCell<Vec<Rc<Runtime>>>,
    /// A plugin that another took the place of (`replace`): asked for by the old one, the new one is meant.
    aliases: RefCell<Vec<(usize, Rc<dyn Plugin>)>>,
}

impl Registry {
    pub(crate) fn next_uid(&self) -> u64 {
        self.counter.set(self.counter.get() + 1);
        self.counter.get()
    }

    fn forward(&self, plugin: &Rc<dyn Plugin>) -> Rc<dyn Plugin> {
        let mut plugin = plugin.clone();
        loop {
            let next = self
                .aliases
                .borrow()
                .iter()
                .find(|(k, _)| *k == key_of(&plugin))
                .map(|(_, p)| p.clone());
            match next {
                Some(p) => plugin = p,
                None => return plugin,
            }
        }
    }

    fn find(&self, key: usize) -> Option<Rc<Runtime>> {
        self.internal
            .borrow()
            .iter()
            .find(|r| r.key.get() == key)
            .cloned()
    }

    fn create(&self, plugin: &Rc<dyn Plugin>) -> Rc<Runtime> {
        let name = Some(plugin.name().to_string()).filter(|n| !n.is_empty());
        let runtime = Rc::new(Runtime {
            key: Cell::new(key_of(plugin)),
            name,
            plugin: RefCell::new(plugin.clone()),
            fibers: RefCell::new(DisposableList::default()),
        });
        self.internal.borrow_mut().push(runtime.clone());
        runtime
    }

    pub(crate) fn unregister(&self, runtime: &Rc<Runtime>) {
        self.internal
            .borrow_mut()
            .retain(|r| !Rc::ptr_eq(r, runtime));
    }

    pub(crate) fn values(&self) -> Vec<Rc<Runtime>> {
        self.internal.borrow().clone()
    }
}

impl Context {
    /// Put a plugin here. Its fiber is loaded once the services it needs are there, and is undone with this context's
    /// fiber. (Cordis: `ctx.use()`, earlier `ctx.plugin()`.)
    pub fn plugin(&self, plugin: &Rc<dyn Plugin>, config: Value) -> Result<Fiber, KernelError> {
        self.plugin_with(plugin, config, FiberOptions::default())
    }

    pub fn plugin_with(
        &self,
        plugin: &Rc<dyn Plugin>,
        config: Value,
        options: FiberOptions,
    ) -> Result<Fiber, KernelError> {
        self.scope.fiber.assert_active()?;
        let reg = &self.root.registry;
        let target = reg.forward(plugin);
        let runtime = reg
            .find(key_of(&target))
            .unwrap_or_else(|| reg.create(&target));
        Fiber::new(self, config, target.inject(), runtime, options)
    }

    /// Something done while some services are there, with no plugin made for it.
    pub fn inject(
        &self,
        inject: Inject,
        apply: impl Fn(&Context) -> anyhow::Result<()> + 'static,
    ) -> Result<Fiber, KernelError> {
        self.plugin(
            &plugin_fn("", inject, move |ctx, _| apply(ctx)),
            Value::Null,
        )
    }

    /// The plugins that run in this kernel.
    pub fn plugins(&self) -> Vec<Rc<Runtime>> {
        self.root.registry.values()
    }

    /// Whether a plugin runs somewhere.
    pub fn has_plugin(&self, plugin: &Rc<dyn Plugin>) -> bool {
        let target = self.root.registry.forward(plugin);
        self.root.registry.find(key_of(&target)).is_some()
    }

    /// Another plugin in the place of one: every fiber of the old one goes on as a fiber of the new, loaded anew.
    /// From then on the old one, put somewhere, is the new one. The fibers it concerned come back.
    pub fn replace(&self, old: &Rc<dyn Plugin>, new: &Rc<dyn Plugin>) -> Vec<Fiber> {
        let reg = &self.root.registry;
        let source = reg.forward(old);
        let (old_key, key) = (key_of(&source), key_of(new));
        // (the new one is an implementation of its own again)
        reg.aliases.borrow_mut().retain(|(k, _)| *k != key);
        let runtime = reg.find(old_key);
        let mut target = reg.find(key);
        if old_key != key {
            if let Some(r) = &runtime {
                reg.unregister(r);
            }
            reg.aliases.borrow_mut().push((old_key, new.clone()));
        }
        let fibers = runtime.map(|r| r.fibers()).unwrap_or_default();
        if fibers.is_empty() {
            return fibers;
        }
        let target = target.take().unwrap_or_else(|| reg.create(new));
        for fiber in &fibers {
            fiber.replace(&target, new.inject());
        }
        fibers
    }
}
