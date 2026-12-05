//! A fiber: one plugin put in one place, as it runs.
//!
//! A fiber is loaded while every service it needs is there, and loaded anew when one of them is replaced. What says
//! so is its *epoch*: its revision followed by the uid of each implementation it needs, or `INACTIVE` when one is
//! missing. Whenever the epoch changes the fiber moves towards it: unloading what ran for the old one (its effects,
//! undone in reverse), then loading for the new. Only one such phase is in flight at a time (`inertia`); a change
//! that comes meanwhile is taken up when the phase ends.
//!
//! This is Cordis's `fiber.ts`, stretch for stretch. Where JavaScript runs an `async` function up to its first
//! `await` at once, the stretch before is written out here and runs before the rest is spawned.

use std::cell::{Cell, RefCell};
use std::panic::AssertUnwindSafe;
use std::rc::{Rc, Weak};

use futures::FutureExt;

use serde_json::Value;

use crate::context::{Context, Root, Scope, Table};
use crate::disposer::{Disposer, EffectMeta, LocalBoxFuture};
use crate::error::KernelError;
use crate::events::{PluginEvent, ReplaceEvent, StatusEvent};
use crate::reflect::{self, Impl};
use crate::registry::{Inject, Runtime};
use crate::util::{DisposableList, Gate};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FiberState {
    /// Waiting for a service it needs.
    Pending,
    Loading,
    Active,
    /// Its setting up failed. It recovers by an update of its config, or by its plugin being replaced.
    Failed,
    Disposed,
    Unloading,
    /// Loaded, and taking a new config.
    Updating,
}

const INACTIVE: &str = "__INACTIVE__";

type ResolveFn = dyn Fn(Value) -> Result<Value, KernelError>;
pub type ConfigHook = Rc<dyn Fn(&Fiber, Value, &ResolveFn) -> Result<Value, KernelError>>;
pub type UpdateNext = Box<dyn FnOnce() -> LocalBoxFuture<anyhow::Result<()>>>;
/// What a fiber does with a new config in place of being loaded anew: it is given the config and what would be done
/// otherwise (`next`, which in the end restarts the fiber).
pub type UpdateHook = Rc<dyn Fn(Fiber, Value, UpdateNext) -> LocalBoxFuture<anyhow::Result<()>>>;
/// Told of each config a fiber took.
pub type CommitHook = Rc<dyn Fn(&Fiber, &Value)>;
/// Told when a fiber is disposed.
pub type DisposeHook = Rc<dyn Fn(&Fiber)>;
/// The implementations a fiber needs, by the names it needs them by.
type Needed = Vec<(String, Rc<Impl>)>;

/// What whoever puts a plugin somewhere may add (Cordis: `Fiber.Options`).
#[derive(Clone, Default)]
pub struct FiberOptions {
    /// The config looked over before the plugin checks it: given the config and the plugin's own check.
    pub config: Option<ConfigHook>,
    /// Told of each config that was taken.
    pub commit: Option<CommitHook>,
    /// Told when the fiber is disposed.
    pub dispose: Option<DisposeHook>,
}

struct UpdateResult {
    gate: Gate,
    value: RefCell<Option<Result<(), KernelError>>>,
}

struct Update {
    config: Value,
    commit: Option<CommitHook>,
    result: Rc<UpdateResult>,
}

impl Update {
    fn settle(&self, value: Result<(), KernelError>) {
        if self.result.value.borrow().is_none() {
            *self.result.value.borrow_mut() = Some(value);
            self.result.gate.open();
        }
    }
}

/// An update of a fiber's config, to be waited for: whether it was taken.
pub struct Updated(Rc<UpdateResult>);

impl Updated {
    pub async fn wait(self) -> Result<(), KernelError> {
        self.0.gate.wait().await;
        self.0.value.borrow().clone().unwrap_or(Ok(()))
    }
}

pub(crate) struct FiberInner {
    root: Weak<Root>,
    /// Where it was put; none for the root fiber.
    pub(crate) parent: Option<Scope>,
    pub(crate) isolate: Rc<Table<u64>>,
    pub(crate) intercept: Rc<Table<Value>>,
    uid: Cell<Option<u64>>,
    config: RefCell<Value>,
    pub(crate) inject: RefCell<Inject>,
    pub(crate) runtime: RefCell<Option<Rc<Runtime>>>,
    state: Cell<FiberState>,
    /// The implementations the execution now loaded was started with.
    pub(crate) committed: RefCell<Option<Needed>>,
    pub(crate) provisions: RefCell<Vec<Rc<Impl>>>,
    inertia: RefCell<Option<Rc<Gate>>>,
    disposables: RefCell<DisposableList<Disposer>>,
    failure: RefCell<Option<Rc<anyhow::Error>>>,
    revision: Cell<u64>,
    epoch: RefCell<String>,
    store: RefCell<Needed>,
    release: RefCell<Option<Rc<Gate>>>,
    remove: Cell<Option<i64>>,
    pending: RefCell<Vec<Update>>,
    update_hooks: RefCell<DisposableList<UpdateHook>>,
    options: FiberOptions,
    disposer: RefCell<Option<Disposer>>,
}

#[derive(Clone)]
pub struct Fiber(pub(crate) Rc<FiberInner>);

fn panic_text(panic: &Box<dyn std::any::Any + Send>) -> String {
    panic
        .downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| panic.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "(no message)".to_string())
}

fn log_error(what: &str, fiber: &Fiber, error: &dyn std::fmt::Display) {
    tracing::error!(fiber = %fiber.name(), "{what}: {error}");
}

/// Call a hook of the options whose failure is only logged, since it is called inside a transition (Cordis:
/// `_callback`). A hook has no error to give back: one that fails panics, and the transition goes on.
fn call_hook(what: &str, fiber: &Fiber, hook: impl FnOnce()) {
    if let Err(panic) = std::panic::catch_unwind(AssertUnwindSafe(hook)) {
        log_error(what, fiber, &panic_text(&panic));
    }
}

impl Fiber {
    pub(crate) fn root(
        root: &Rc<Root>,
        isolate: Rc<Table<u64>>,
        intercept: Rc<Table<Value>>,
    ) -> Fiber {
        Fiber(Rc::new(FiberInner {
            root: Rc::downgrade(root),
            parent: None,
            isolate,
            intercept,
            uid: Cell::new(Some(0)),
            config: RefCell::new(Value::Null),
            inject: RefCell::new(Inject::default()),
            runtime: RefCell::new(None),
            state: Cell::new(FiberState::Active),
            committed: RefCell::new(Some(Vec::new())),
            provisions: RefCell::new(Vec::new()),
            inertia: RefCell::new(None),
            disposables: RefCell::new(DisposableList::default()),
            failure: RefCell::new(None),
            revision: Cell::new(0),
            epoch: RefCell::new("0".to_string()),
            store: RefCell::new(Vec::new()),
            release: RefCell::new(None),
            remove: Cell::new(None),
            pending: RefCell::new(Vec::new()),
            update_hooks: RefCell::new(DisposableList::default()),
            options: FiberOptions::default(),
            disposer: RefCell::new(None),
        }))
    }

    pub(crate) fn new(
        parent: &Context,
        config: Value,
        inject: Inject,
        runtime: Rc<Runtime>,
        options: FiberOptions,
    ) -> Result<Fiber, KernelError> {
        let fiber = Fiber(Rc::new(FiberInner {
            root: Rc::downgrade(&parent.root),
            parent: Some(parent.scope.clone()),
            isolate: parent.scope.isolate.clone(),
            intercept: parent.scope.intercept.clone(),
            uid: Cell::new(Some(parent.root.registry.next_uid())),
            config: RefCell::new(config),
            inject: RefCell::new(inject),
            runtime: RefCell::new(Some(runtime.clone())),
            state: Cell::new(FiberState::Pending),
            committed: RefCell::new(None),
            provisions: RefCell::new(Vec::new()),
            inertia: RefCell::new(None),
            disposables: RefCell::new(DisposableList::default()),
            failure: RefCell::new(None),
            revision: Cell::new(0),
            epoch: RefCell::new(INACTIVE.to_string()),
            store: RefCell::new(Vec::new()),
            release: RefCell::new(None),
            remove: Cell::new(None),
            pending: RefCell::new(Vec::new()),
            update_hooks: RefCell::new(DisposableList::default()),
            options,
            disposer: RefCell::new(None),
        }));
        fiber.emit_plugin();
        for name in fiber.inject_names() {
            fiber.check_impl(&name);
        }
        let this = fiber.clone();
        let disposer = parent.scope.fiber.effect("ctx.use()", move || {
            this.0
                .remove
                .set(Some(runtime.fibers.borrow_mut().push(this.clone())));
            this.refresh();
            let this = this.clone();
            Ok(Some(Disposer::from_fn(move || {
                // (what Cordis does before the first `await` of this disposer)
                this.0.uid.set(None);
                *this.0.failure.borrow_mut() = None;
                // (a later update is refused by `update()`, so the list stays empty)
                for update in this.take_pending() {
                    update.settle(Err(KernelError::UpdateSuperseded));
                }
                this.emit_plugin();
                if let Some(runtime) = this.runtime() {
                    if let Some(key) = this.0.remove.take() {
                        runtime.fibers.borrow_mut().remove(key);
                    }
                    if runtime.fibers.borrow().len() == 0
                        && let Some(root) = this.0.root.upgrade()
                    {
                        root.registry.unregister(&runtime);
                    }
                }
                this.set_epoch(INACTIVE.to_string());
                if let Some(dispose) = &this.0.options.dispose {
                    call_hook("a dispose hook panicked", &this, || dispose(&this));
                }
                Some(Box::pin(async move {
                    while let Some(gate) = this.inertia() {
                        gate.wait().await;
                    }
                    // (`set_epoch` above returns early for a fiber that was not active, so the state it is in is
                    // worked out again now that it has no uid)
                    this.update_state(None);
                }) as LocalBoxFuture<()>)
            })))
        })?;
        *fiber.0.disposer.borrow_mut() = Some(disposer);
        Ok(fiber)
    }

    // ---------- what it is ----------

    pub fn same(&self, other: &Fiber) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }

    /// Its number among the fibers of this kernel; none once it is disposed. The root fiber's is 0.
    pub fn uid(&self) -> Option<u64> {
        self.0.uid.get()
    }

    pub fn state(&self) -> FiberState {
        self.0.state.get()
    }

    pub fn config(&self) -> Value {
        self.0.config.borrow().clone()
    }

    pub fn inject(&self) -> Inject {
        self.0.inject.borrow().clone()
    }

    fn inject_names(&self) -> Vec<String> {
        self.0.inject.borrow().names().map(str::to_string).collect()
    }

    pub fn runtime(&self) -> Option<Rc<Runtime>> {
        self.0.runtime.borrow().clone()
    }

    /// The fiber it was put in; none for the root.
    pub fn parent(&self) -> Option<Fiber> {
        self.0.parent.as_ref().map(|p| p.fiber.clone())
    }

    /// Its plugin's name, or that of the nearest one above it that has one; `root` at the top.
    pub fn name(&self) -> String {
        let mut fiber = self.clone();
        loop {
            if let Some(name) = fiber.runtime().and_then(|r| r.name.clone()) {
                return name;
            }
            match fiber.parent() {
                Some(parent) => fiber = parent,
                None => return "root".to_string(),
            }
        }
    }

    /// Why it failed, when it did.
    pub fn failure(&self) -> Option<Rc<anyhow::Error>> {
        self.0.failure.borrow().clone()
    }

    pub(crate) fn scope(&self) -> Scope {
        Scope {
            fiber: self.clone(),
            isolate: self.0.isolate.clone(),
            intercept: self.0.intercept.clone(),
        }
    }

    /// Its own context: what its plugin is handed.
    pub fn ctx(&self) -> Option<Context> {
        self.0.root.upgrade().map(|root| self.scope().ctx(&root))
    }

    pub(crate) fn inertia(&self) -> Option<Rc<Gate>> {
        self.0.inertia.borrow().clone()
    }

    pub fn assert_active(&self) -> Result<(), KernelError> {
        if self.0.uid.get().is_some() {
            Ok(())
        } else {
            Err(KernelError::InactiveEffect)
        }
    }

    fn take_pending(&self) -> Vec<Update> {
        std::mem::take(&mut *self.0.pending.borrow_mut())
    }

    fn emit_plugin(&self) {
        if let Some(ctx) = self.ctx()
            && let Err(e) = ctx.emit(&PluginEvent(self.clone()))
        {
            log_error("a listener failed", self, &e);
        }
    }

    // ---------- effects ----------

    /// Set something up as part of this fiber: `execute` does it and gives back what undoes it. It is undone when
    /// the fiber unloads, or earlier by the disposer that comes back. An effect set up inside `execute` and given
    /// back by it is undone with this one, and no longer by the fiber itself.
    pub fn effect(
        &self,
        label: &str,
        execute: impl FnOnce() -> anyhow::Result<Option<Disposer>>,
    ) -> Result<Disposer, KernelError> {
        self.assert_active()?;
        let inner: Rc<RefCell<Vec<Disposer>>> = Rc::new(RefCell::new(Vec::new()));
        let dispose_all = {
            let inner = inner.clone();
            move || -> Option<LocalBoxFuture<()>> {
                // (in reverse; one after another: what one leaves to wait for is waited for before the next)
                let list: Vec<Disposer> = inner.borrow_mut().drain(..).rev().collect();
                let mut rest = list.into_iter();
                while let Some(dispose) = rest.next() {
                    if let Some(task) = dispose.call() {
                        return Some(Box::pin(async move {
                            task.await;
                            for dispose in rest {
                                dispose.dispose().await;
                            }
                        }));
                    }
                }
                None
            }
        };
        let wrapper = Disposer::from_fn(dispose_all.clone()).labelled(label);
        match execute() {
            Ok(Some(dispose)) => {
                if let Some(key) = self.0.disposables.borrow().find(|d| d.same(&dispose)) {
                    self.0.disposables.borrow_mut().remove(key);
                }
                if let Some(meta) = dispose.meta() {
                    wrapper.add_child(meta);
                }
                inner.borrow_mut().push(dispose);
            }
            Ok(None) => {}
            Err(reason) => {
                dispose_all();
                return Err(reason.into());
            }
        }
        let key = self.0.disposables.borrow_mut().push(wrapper.clone());
        let this = self.clone();
        inner.borrow_mut().push(Disposer::new(move || {
            this.0.disposables.borrow_mut().remove(key);
        }));
        Ok(wrapper)
    }

    /// Something to undo when this fiber unloads, with nothing to set up first.
    pub fn defer(&self, dispose: Disposer) -> Result<Disposer, KernelError> {
        self.assert_active()?;
        self.0.disposables.borrow_mut().push(dispose.clone());
        Ok(dispose)
    }

    /// What a plugin's setting up gives back to be undone (in Cordis: what a component returns). Unlike `defer` it is
    /// taken whatever state the fiber is in: one handed over after the fiber was disposed, by a setting up that was
    /// still in flight, is undone by the unload that follows that load; with no phase in flight nothing would ever
    /// undo it, so it is undone at once.
    pub fn collect(&self, dispose: Disposer) -> Disposer {
        if self.0.uid.get().is_none() && self.0.inertia.borrow().is_none() {
            dispose.fire();
        } else {
            self.0.disposables.borrow_mut().push(dispose.clone());
        }
        dispose
    }

    /// No longer undo `dispose` with this fiber: whoever calls this undoes it. Whether it was this fiber's.
    pub fn leak(&self, dispose: &Disposer) -> bool {
        let key = self.0.disposables.borrow().find(|d| d.same(dispose));
        key.is_some_and(|key| self.0.disposables.borrow_mut().remove(key))
    }

    /// The effects now set up on it.
    pub fn effects(&self) -> Vec<EffectMeta> {
        self.0
            .disposables
            .borrow()
            .values()
            .iter()
            .filter_map(Disposer::meta)
            .collect()
    }

    // ---------- its state ----------

    fn is_available(state: FiberState) -> bool {
        matches!(state, FiberState::Active | FiberState::Updating)
    }

    /// Whether what it provides is there to be used.
    pub fn available(&self) -> bool {
        Self::is_available(self.state())
    }

    fn get_state(&self) -> FiberState {
        if self.0.uid.get().is_none() {
            FiberState::Disposed
        } else if self.0.failure.borrow().is_some() {
            FiberState::Failed
        } else if *self.0.epoch.borrow() != INACTIVE {
            FiberState::Active
        } else {
            FiberState::Pending
        }
    }

    fn update_state(&self, state: Option<FiberState>) {
        let old = self.0.state.get();
        let new = state.unwrap_or_else(|| self.get_state());
        self.0.state.set(new);
        if old == new {
            return;
        }
        let Some(root) = self.0.root.upgrade() else {
            return;
        };
        // (a listener cannot interrupt the transition that published the state)
        if let Err(e) = self.scope().ctx(&root).emit(&StatusEvent {
            fiber: self.clone(),
            old,
        }) {
            log_error("a listener failed", self, &e);
        }
        // (only a change of whether its services are there is told to those who need them)
        if Self::is_available(old) == Self::is_available(new) {
            return;
        }
        let provisions = self.0.provisions.borrow().clone();
        for provided in provisions {
            if !root.reflect.holds(&provided) {
                continue;
            }
            reflect::notify(&root, provided.isolate, &provided.name);
        }
    }

    pub(crate) fn check_impl(&self, name: &str) {
        let Some(root) = self.0.root.upgrade() else {
            return;
        };
        let scope = self.scope();
        let found =
            reflect::get_impl(&root, &scope, name, true).filter(|provided| match &provided.check {
                Some(check) => check(&scope.ctx(&root)),
                None => true,
            });
        let mut store = self.0.store.borrow_mut();
        store.retain(|(n, _)| n != name);
        if let Some(provided) = found {
            store.push((name.to_string(), provided));
        }
    }

    pub(crate) fn replace(&self, runtime: &Rc<Runtime>, inject: Inject) {
        let same = self.runtime().is_some_and(|r| Rc::ptr_eq(&r, runtime));
        if !same {
            if let (Some(old), Some(key)) = (self.runtime(), self.0.remove.take()) {
                old.fibers.borrow_mut().remove(key);
            }
            self.0
                .remove
                .set(Some(runtime.fibers.borrow_mut().push(self.clone())));
            *self.0.runtime.borrow_mut() = Some(runtime.clone());
        }
        *self.0.inject.borrow_mut() = inject;
        if let Some(ctx) = self.ctx()
            && let Err(e) = ctx.emit(&ReplaceEvent(self.clone()))
        {
            log_error("a listener failed", self, &e);
        }
        self.0.store.borrow_mut().clear();
        for name in self.inject_names() {
            self.check_impl(&name);
        }
        *self.0.failure.borrow_mut() = None;
        self.0.revision.set(self.0.revision.get() + 1);
        self.refresh();
    }

    pub(crate) fn refresh(&self) {
        if self.0.uid.get().is_none() {
            return;
        }
        let mut epoch = self.0.revision.get().to_string();
        for name in self.inject_names() {
            let found = self
                .0
                .store
                .borrow()
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, i)| i.uid);
            match found {
                Some(uid) => epoch.push_str(&format!(":{uid}")),
                None => {
                    epoch = INACTIVE.to_string();
                    break;
                }
            }
        }
        self.set_epoch(epoch);
    }

    fn set_epoch(&self, epoch: String) {
        let old = self.0.epoch.borrow().clone();
        if epoch == old {
            return;
        }
        // (a failed fiber only recovers through `update()` or `replace()`, which clear the failure)
        if self.0.failure.borrow().is_some() {
            return;
        }
        *self.0.epoch.borrow_mut() = epoch.clone();
        if self.0.inertia.borrow().is_some() {
            return;
        }
        if epoch != INACTIVE && old == INACTIVE {
            let phase = self.reload();
            *self.0.inertia.borrow_mut() = Some(phase);
            self.update_state(Some(FiberState::Loading));
        } else {
            let phase = self.unload();
            *self.0.inertia.borrow_mut() = Some(phase);
            self.update_state(Some(FiberState::Unloading));
        }
    }

    fn resolve(&self, config: Value) -> Result<Value, KernelError> {
        let runtime = self.runtime();
        let own = move |config: Value| -> Result<Value, KernelError> {
            match &runtime {
                Some(runtime) => {
                    let plugin = runtime.plugin.borrow().clone();
                    plugin.config(config).map_err(KernelError::Validation)
                }
                None => Ok(config),
            }
        };
        match &self.0.options.config {
            Some(hook) => hook(self, config, &own),
            None => own(config),
        }
    }

    /// Take the pending updates from the latest: the first one whose config is taken supersedes the earlier ones;
    /// one whose config is refused is told so. The outcome is that of taking them one by one as they came.
    fn resolve_update(&self) -> Option<Value> {
        loop {
            let update = self.0.pending.borrow_mut().pop()?;
            let config = match self.resolve(update.config.clone()) {
                Ok(config) => config,
                Err(error) => {
                    update.settle(Err(error));
                    continue;
                }
            };
            *self.0.config.borrow_mut() = update.config.clone();
            if let Some(commit) = &update.commit {
                call_hook("a commit hook panicked", self, || {
                    commit(self, &update.config)
                });
            }
            update.settle(Ok(()));
            for earlier in self.take_pending() {
                earlier.settle(Err(KernelError::UpdateSuperseded));
            }
            return Some(config);
        }
    }

    fn execute(&self) -> Result<Option<LocalBoxFuture<anyhow::Result<()>>>, KernelError> {
        let Some(runtime) = self.runtime() else {
            return Ok(None);
        };
        let config = match self.resolve_update() {
            Some(config) => config,
            None => self.resolve(self.0.config.borrow().clone())?,
        };
        let Some(ctx) = self.ctx() else {
            return Ok(None);
        };
        let plugin = runtime.plugin.borrow().clone();
        Ok(Some(plugin.apply(ctx, config)))
    }

    fn reload(&self) -> Rc<Gate> {
        let committed = self.0.store.borrow().clone();
        for (_, provided) in &committed {
            if provided.scope.fiber.same(self) {
                continue;
            }
            provided.add_dependent(self);
        }
        *self.0.committed.borrow_mut() = Some(committed);
        let old = self.0.epoch.borrow().clone();
        let phase = Gate::new();
        let (this, done) = (self.clone(), phase.clone());
        tokio::task::spawn_local(async move {
            crate::util::microtask().await;
            let mut failed: Option<anyhow::Error> = None;
            if *this.0.epoch.borrow() == old {
                // (a plugin that panics has failed, as one that returns an error has: the fiber is not left loading for ever)
                match std::panic::catch_unwind(AssertUnwindSafe(|| this.execute())) {
                    Ok(Ok(Some(task))) => match AssertUnwindSafe(task).catch_unwind().await {
                        Ok(Ok(())) => {}
                        Ok(Err(reason)) => failed = Some(reason),
                        Err(panic) => {
                            failed = Some(anyhow::anyhow!(
                                "the plugin panicked: {}",
                                panic_text(&panic)
                            ))
                        }
                    },
                    Ok(Ok(None)) => {}
                    Ok(Err(reason)) => failed = Some(anyhow::Error::new(reason)),
                    Err(panic) => {
                        failed = Some(anyhow::anyhow!(
                            "the plugin panicked: {}",
                            panic_text(&panic)
                        ))
                    }
                }
            }
            if let Some(reason) = failed {
                log_error("a plugin failed to load", &this, &format!("{reason:#}"));
                // (a load that was superseded still needs its cleaning up, but cannot fail what is aimed at now)
                if *this.0.epoch.borrow() == old {
                    *this.0.failure.borrow_mut() = Some(Rc::new(reason));
                    *this.0.epoch.borrow_mut() = INACTIVE.to_string();
                }
            }
            this.proceed(&old);
            done.open();
        });
        phase
    }

    /// When a load or an update of the execution of `epoch` ends: it is unloaded if it is no longer what is aimed
    /// at, and otherwise takes the pending updates, if any.
    fn proceed(&self, epoch: &str) {
        if *self.0.epoch.borrow() != epoch {
            let phase = self.unload();
            *self.0.inertia.borrow_mut() = Some(phase);
            self.update_state(Some(FiberState::Unloading));
            return;
        }
        if !self.0.pending.borrow().is_empty() {
            self.update_active();
        } else {
            *self.0.inertia.borrow_mut() = None;
            self.update_state(None);
        }
    }

    fn has_dependents(&self) -> bool {
        self.0
            .provisions
            .borrow()
            .iter()
            .any(|provided| provided.dependents_len() > 0)
    }

    pub(crate) fn release(&self) {
        if let Some(gate) = self.0.release.borrow().clone() {
            gate.open();
        }
    }

    fn unload(&self) -> Rc<Gate> {
        // (those that depend on this fiber are told when it leaves ACTIVE, but may still use its services while they
        // are taken down themselves: its own effects are undone only after every one of them has unloaded)
        let mut waiting = None;
        let mut list = None;
        if self.has_dependents() {
            let gate = Gate::new();
            *self.0.release.borrow_mut() = Some(gate.clone());
            waiting = Some(gate);
        } else {
            *self.0.release.borrow_mut() = None;
            list = Some(self.0.disposables.borrow_mut().clear());
        }
        let phase = Gate::new();
        let (this, done) = (self.clone(), phase.clone());
        tokio::task::spawn_local(async move {
            let list = match list {
                Some(list) => list,
                None => {
                    let mut gate = waiting.expect("a fiber with dependents waits at a gate");
                    loop {
                        gate.wait().await;
                        if !this.has_dependents() {
                            break;
                        }
                        gate = Gate::new();
                        *this.0.release.borrow_mut() = Some(gate.clone());
                    }
                    *this.0.release.borrow_mut() = None;
                    this.0.disposables.borrow_mut().clear()
                }
            };
            // (started in the reverse order of their setting up, and run side by side: the order does not make one
            // wait for another. Effects that depend on one another are one effect, or a service)
            let name = this.name();
            futures::future::join_all(list.into_iter().rev().map(|dispose| {
                let name = name.clone();
                async move {
                    crate::util::microtask().await;
                    // (one that panics is said so, and the others are still undone)
                    if let Err(panic) = AssertUnwindSafe(dispose.dispose()).catch_unwind().await {
                        tracing::error!(fiber = %name, "a disposer panicked: {}", panic_text(&panic));
                    }
                }
            }))
            .await;
            // (the providers waiting for this fiber to unload are let go)
            let committed = this.0.committed.borrow_mut().take();
            for (_, provided) in committed.unwrap_or_default() {
                if !provided.remove_dependent(&this) || provided.dependents_len() > 0 {
                    continue;
                }
                provided.open_release();
                provided.scope.fiber.release();
            }
            if *this.0.epoch.borrow() != INACTIVE {
                // (the pending updates are taken by the next load)
                let phase = this.reload();
                *this.0.inertia.borrow_mut() = Some(phase);
                this.update_state(Some(FiberState::Loading));
                done.open();
                return;
            }
            // (it settles on its stable state first; then an execution that is not loaded takes its updates)
            *this.0.inertia.borrow_mut() = None;
            this.update_state(None);
            if !this.0.pending.borrow().is_empty() {
                this.update_inactive();
            }
            done.open();
        });
        phase
    }

    /// Wait until the fiber is settled: active, pending, failed or disposed. An error is why it failed.
    pub async fn settled(&self) -> Result<(), Rc<anyhow::Error>> {
        while let Some(phase) = self.inertia() {
            phase.wait().await;
        }
        match self.failure() {
            Some(failure) => Err(failure),
            None => Ok(()),
        }
    }

    fn bump(&self) {
        self.0.revision.set(self.0.revision.get() + 1);
        self.refresh();
    }

    /// Unload and load again, with the config it has.
    pub fn restart(&self) -> Result<(), KernelError> {
        self.assert_active()?;
        self.bump();
        Ok(())
    }

    /// Undo it: its effects, and every fiber put in it. For the root fiber: everything in the kernel, which is then
    /// empty and ready again.
    pub async fn dispose(&self) {
        let disposer = self.0.disposer.borrow().clone();
        match disposer {
            Some(disposer) => disposer.dispose().await,
            None => {
                let _ = self.restart();
                let _ = self.settled().await;
            }
        }
    }

    // ---------- a new config ----------

    /// Something this fiber does with a new config in place of being loaded anew.
    pub(crate) fn on_update(
        &self,
        hook: UpdateHook,
        prepend: bool,
    ) -> Result<Disposer, KernelError> {
        let this = self.clone();
        self.effect("ctx.on(\"internal/update\")", move || {
            let removed = Rc::new(Cell::new(false));
            let guard = removed.clone();
            let wrapped: UpdateHook = Rc::new(move |fiber, config, next| {
                if guard.get() {
                    next()
                } else {
                    hook(fiber, config, next)
                }
            });
            let key = if prepend {
                this.0.update_hooks.borrow_mut().unshift(wrapped)
            } else {
                this.0.update_hooks.borrow_mut().push(wrapped)
            };
            let this = this.clone();
            Ok(Some(Disposer::new(move || {
                removed.set(true);
                this.0.update_hooks.borrow_mut().remove(key);
            })))
        })
    }

    fn update_chain(
        fiber: Fiber,
        config: Value,
        hooks: Rc<Vec<UpdateHook>>,
        index: usize,
    ) -> LocalBoxFuture<anyhow::Result<()>> {
        match hooks.get(index).cloned() {
            Some(hook) => {
                let (f, c, h) = (fiber.clone(), config.clone(), hooks.clone());
                hook(
                    fiber,
                    config,
                    Box::new(move || Self::update_chain(f, c, h, index + 1)),
                )
            }
            None => {
                // (what is done when nothing takes the config: the execution is restarted, and so unloaded after the chain)
                fiber.bump();
                Box::pin(async { Ok(()) })
            }
        }
    }

    /// The loaded execution takes the pending updates. An update is taken before the fiber is UPDATING; if none is
    /// taken, the state is left as it is.
    fn update_active(&self) {
        let epoch = self.0.epoch.borrow().clone();
        let phase = Gate::new();
        // (set before the updates are looked at, so that a call from within is kept pending)
        *self.0.inertia.borrow_mut() = Some(phase.clone());
        let Some(config) = self.resolve_update() else {
            self.proceed(&epoch);
            phase.open();
            return;
        };
        self.update_state(Some(FiberState::Updating));
        let hooks = Rc::new(self.0.update_hooks.borrow().values());
        let task = Self::update_chain(self.clone(), config, hooks, 0);
        let this = self.clone();
        tokio::task::spawn_local(async move {
            if let Err(reason) = task.await {
                log_error(
                    "a plugin failed to take its new config",
                    &this,
                    &format!("{reason:#}"),
                );
                // (a failure after the execution was superseded cannot fail what is aimed at now)
                if *this.0.epoch.borrow() == epoch {
                    *this.0.failure.borrow_mut() = Some(Rc::new(reason));
                    *this.0.epoch.borrow_mut() = INACTIVE.to_string();
                }
            }
            this.proceed(&epoch);
            phase.open();
        });
    }

    /// An execution that is not loaded, with nothing in flight, takes the pending updates. A fiber that failed is
    /// loaded again once an update is taken.
    fn update_inactive(&self) {
        // (set while the updates are looked at, so that a call from within is kept pending and a change of what is
        // aimed at starts no load before the update is taken)
        let marker = Gate::new();
        marker.open();
        *self.0.inertia.borrow_mut() = Some(marker);
        let taken = self.resolve_update().is_some();
        if taken && self.0.failure.borrow().is_some() {
            *self.0.failure.borrow_mut() = None;
            self.bump();
        }
        if *self.0.epoch.borrow() != INACTIVE {
            let phase = self.reload();
            *self.0.inertia.borrow_mut() = Some(phase);
            self.update_state(Some(FiberState::Loading));
            return;
        }
        *self.0.inertia.borrow_mut() = None;
        self.update_state(None);
        if !self.0.pending.borrow().is_empty() {
            self.update_inactive();
        }
    }

    /// Give the fiber a new config. Its plugin takes it by a hook of its own (`Context::on_update`), or is loaded
    /// anew with it. What comes back tells whether it was taken: refused when the plugin does not take the config,
    /// superseded when a later update came before this one was looked at.
    pub fn update(&self, config: Value) -> Updated {
        self.update_with(config, false)
    }

    pub fn update_with(&self, config: Value, no_commit: bool) -> Updated {
        let result = Rc::new(UpdateResult {
            gate: Gate::default(),
            value: RefCell::new(None),
        });
        let update = Update {
            config,
            commit: if no_commit {
                None
            } else {
                self.0.options.commit.clone()
            },
            result: result.clone(),
        };
        if self.0.uid.get().is_none() {
            update.settle(Err(KernelError::InactiveEffect));
            return Updated(result);
        }
        // (kept pending during a phase, and taken when the phase ends)
        self.0.pending.borrow_mut().push(update);
        if self.0.inertia.borrow().is_some() {
            return Updated(result);
        }
        if self.state() == FiberState::Active {
            self.update_active();
        } else {
            self.update_inactive();
        }
        Updated(result)
    }
}

impl std::fmt::Debug for Fiber {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Fiber <{}> {:?}", self.name(), self.state())
    }
}

impl Context {
    /// Set something up as part of this context's fiber (see `Fiber::effect`).
    pub fn effect(
        &self,
        label: &str,
        execute: impl FnOnce() -> anyhow::Result<Option<Disposer>>,
    ) -> Result<Disposer, KernelError> {
        self.scope.fiber.effect(label, execute)
    }

    /// Something to undo when this context's fiber unloads.
    pub fn defer(&self, dispose: impl FnOnce() + 'static) -> Result<Disposer, KernelError> {
        self.scope.fiber.defer(Disposer::new(dispose))
    }

    /// Work on the worker threads that ends with this context's fiber: it is aborted when the fiber unloads.
    pub fn spawn<F>(&self, task: F) -> Result<Disposer, KernelError>
    where
        F: std::future::Future<Output = ()> + Send + 'static,
    {
        self.scope.fiber.assert_active()?;
        let handle = tokio::spawn(task);
        self.scope
            .fiber
            .defer(Disposer::new(move || handle.abort()))
    }

    /// Work on the kernel's own thread that ends with this context's fiber. Not for anything heavy: nothing else of
    /// the kernel runs meanwhile.
    pub fn spawn_local<F>(&self, task: F) -> Result<Disposer, KernelError>
    where
        F: std::future::Future<Output = ()> + 'static,
    {
        self.scope.fiber.assert_active()?;
        let handle = tokio::task::spawn_local(task);
        self.scope
            .fiber
            .defer(Disposer::new(move || handle.abort()))
    }

    /// What this context's fiber does with a new config in place of being loaded anew.
    pub fn on_update(
        &self,
        hook: impl Fn(Fiber, Value, UpdateNext) -> LocalBoxFuture<anyhow::Result<()>> + 'static,
    ) -> Result<Disposer, KernelError> {
        self.scope.fiber.on_update(Rc::new(hook), false)
    }

    /// The same, heard before those already there when `prepend` is set.
    pub fn on_update_with(
        &self,
        prepend: bool,
        hook: impl Fn(Fiber, Value, UpdateNext) -> LocalBoxFuture<anyhow::Result<()>> + 'static,
    ) -> Result<Disposer, KernelError> {
        self.scope.fiber.on_update(Rc::new(hook), prepend)
    }

    /// What a plugin's setting up gives back to be undone, taken even after its fiber was disposed (see
    /// `Fiber::collect`).
    pub fn collect(&self, dispose: impl FnOnce() + 'static) -> Disposer {
        self.scope.fiber.collect(Disposer::new(dispose))
    }
}
