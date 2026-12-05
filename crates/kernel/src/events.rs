//! Events: how plugins are told of things without knowing one another.
//!
//! An event is a value of a type of its own. Listeners are heard in the order they were put (one put with `prepend`
//! first), and are taken away with the fiber that put them. There are five ways to send one, as in Cordis:
//! `emit` (every listener, now; nothing comes back), `parallel` (every listener, and what they leave to wait for is
//! waited for), `bail` (until one answers), `serial` (the same, waiting for each), and `waterfall` (each listener is
//! handed the next, the last what the sender gave).

use std::any::{Any, TypeId};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use crate::context::{Context, Scope};
use crate::disposer::{Disposer, LocalBoxFuture};
use crate::error::KernelError;
use crate::fiber::{Fiber, FiberState};
use crate::reflect::ServiceValue;

/// Something that happens. `Reply` is what a listener may answer with (`()` where nothing is asked).
pub trait Event: 'static {
    type Reply: 'static;
}

/// What a listener makes of an event.
pub enum Flow<R> {
    /// Heard; nothing to say.
    Pass,
    /// Its answer: `bail` and `serial` stop here.
    Reply(R),
    /// Something to wait for, which may end in an answer. `emit` lets it run and logs its failure; `bail` passes
    /// over it.
    Later(LocalBoxFuture<anyhow::Result<Option<R>>>),
}

#[derive(Clone, Copy, Default)]
pub struct EventOptions {
    /// Heard before those already there.
    pub prepend: bool,
    /// Heard whatever the sender's filter says.
    pub global: bool,
}

type Callback = Rc<dyn Fn(&dyn Any) -> anyhow::Result<Box<dyn Any>>>;
type ChainCallback = Rc<dyn Fn(&dyn Any, Box<dyn FnOnce() -> Box<dyn Any>>) -> Box<dyn Any>>;

struct Hook {
    scope: Scope,
    callback: Callback,
    global: bool,
    removed: Cell<bool>,
}

struct ChainHook {
    callback: ChainCallback,
    removed: Cell<bool>,
}

#[derive(Default)]
pub(crate) struct EventsState {
    hooks: RefCell<HashMap<TypeId, Vec<Rc<Hook>>>>,
    chains: RefCell<HashMap<TypeId, Vec<Rc<ChainHook>>>>,
}

/// The listeners that failed at one sending.
#[derive(Debug)]
pub struct ListenersFailed {
    pub event: &'static str,
    pub errors: Vec<anyhow::Error>,
}

impl std::fmt::Display for ListenersFailed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "one or more listeners of event {} failed", self.event)?;
        for e in &self.errors {
            write!(f, "\n  - {e:#}")?;
        }
        Ok(())
    }
}

impl std::error::Error for ListenersFailed {}

fn failed<E>(errors: Vec<anyhow::Error>) -> Result<(), ListenersFailed> {
    if errors.is_empty() {
        Ok(())
    } else {
        Err(ListenersFailed {
            event: std::any::type_name::<E>(),
            errors,
        })
    }
}

impl Context {
    fn hooks<E: Event>(&self) -> Vec<Rc<Hook>> {
        let all = self
            .root
            .events
            .hooks
            .borrow()
            .get(&TypeId::of::<E>())
            .cloned()
            .unwrap_or_default();
        match &self.filter {
            None => all,
            Some(filter) => all
                .into_iter()
                .filter(|hook| hook.global || filter(&hook.scope.ctx(&self.root)))
                .collect(),
        }
    }

    /// Listen for an event, for as long as this context's fiber is loaded.
    pub fn on<E: Event>(
        &self,
        listener: impl Fn(&E) -> anyhow::Result<Flow<E::Reply>> + 'static,
    ) -> Result<Disposer, KernelError> {
        self.on_with(EventOptions::default(), listener)
    }

    /// Listen for an event that asks nothing, with nothing that can go wrong.
    pub fn listen<E: Event>(
        &self,
        listener: impl Fn(&E) + 'static,
    ) -> Result<Disposer, KernelError> {
        self.on(move |event: &E| {
            listener(event);
            Ok(Flow::Pass)
        })
    }

    pub fn on_with<E: Event>(
        &self,
        options: EventOptions,
        listener: impl Fn(&E) -> anyhow::Result<Flow<E::Reply>> + 'static,
    ) -> Result<Disposer, KernelError> {
        self.scope.fiber.assert_active()?;
        let callback: Callback = Rc::new(move |event: &dyn Any| {
            let event = event
                .downcast_ref::<E>()
                .expect("an event is heard by the listeners of its own type");
            listener(event).map(|flow| Box::new(flow) as Box<dyn Any>)
        });
        let (root, scope) = (self.root.clone(), self.scope.clone());
        self.scope.fiber.effect(
            &format!("ctx.on({:?})", std::any::type_name::<E>()),
            move || {
                let hook = Rc::new(Hook {
                    scope,
                    callback,
                    global: options.global,
                    removed: Cell::new(false),
                });
                {
                    let mut hooks = root.events.hooks.borrow_mut();
                    let list = hooks.entry(TypeId::of::<E>()).or_default();
                    if options.prepend {
                        list.insert(0, hook.clone())
                    } else {
                        list.push(hook.clone())
                    }
                }
                Ok(Some(Disposer::new(move || {
                    hook.removed.set(true);
                    let mut hooks = root.events.hooks.borrow_mut();
                    if let Some(list) = hooks.get_mut(&TypeId::of::<E>()) {
                        list.retain(|h| !Rc::ptr_eq(h, &hook));
                        if list.is_empty() {
                            hooks.remove(&TypeId::of::<E>());
                        }
                    }
                })))
            },
        )
    }

    /// Listen for the next one only.
    pub fn once<E: Event>(
        &self,
        listener: impl Fn(&E) -> anyhow::Result<Flow<E::Reply>> + 'static,
    ) -> Result<Disposer, KernelError> {
        let slot: Rc<RefCell<Option<Disposer>>> = Rc::new(RefCell::new(None));
        let held = slot.clone();
        let dispose = self.on(move |event: &E| {
            if let Some(dispose) = held.borrow_mut().take() {
                dispose.call();
            }
            listener(event)
        })?;
        *slot.borrow_mut() = Some(dispose.clone());
        Ok(dispose)
    }

    fn call<E: Event>(hook: &Hook, event: &E) -> anyhow::Result<Flow<E::Reply>> {
        let flow = (hook.callback)(event)?;
        Ok(*flow
            .downcast::<Flow<E::Reply>>()
            .expect("a listener answers as its event's type says"))
    }

    /// Tell every listener, now. What a listener leaves to wait for runs on by itself.
    pub fn emit<E: Event>(&self, event: &E) -> Result<(), ListenersFailed> {
        let mut errors = Vec::new();
        for hook in self.hooks::<E>() {
            if hook.removed.get() {
                continue;
            }
            match Self::call(&hook, event) {
                Ok(Flow::Later(task)) => {
                    let name = hook.scope.fiber.name();
                    tokio::task::spawn_local(async move {
                        if let Err(e) = task.await {
                            tracing::error!(fiber = %name, "a listener failed: {e:#}");
                        }
                    });
                }
                Ok(_) => {}
                Err(e) => errors.push(e),
            }
        }
        failed::<E>(errors)
    }

    /// Tell every listener, and wait for what each leaves to wait for.
    pub async fn parallel<E: Event>(&self, event: &E) -> Result<(), ListenersFailed> {
        let mut errors = Vec::new();
        let mut tasks = Vec::new();
        for hook in self.hooks::<E>() {
            if hook.removed.get() {
                continue;
            }
            match Self::call(&hook, event) {
                Ok(Flow::Later(task)) => tasks.push(task),
                Ok(_) => {}
                Err(e) => errors.push(e),
            }
        }
        for result in futures::future::join_all(tasks).await {
            if let Err(e) = result {
                errors.push(e);
            }
        }
        failed::<E>(errors)
    }

    /// Ask the listeners one after another, until one answers.
    pub fn bail<E: Event>(&self, event: &E) -> anyhow::Result<Option<E::Reply>> {
        for hook in self.hooks::<E>() {
            if hook.removed.get() {
                continue;
            }
            if let Flow::Reply(reply) = Self::call(&hook, event)? {
                return Ok(Some(reply));
            }
        }
        Ok(None)
    }

    /// Ask the listeners one after another, waiting for each, until one answers.
    pub async fn serial<E: Event>(&self, event: &E) -> anyhow::Result<Option<E::Reply>> {
        for hook in self.hooks::<E>() {
            if hook.removed.get() {
                continue;
            }
            match Self::call(&hook, event)? {
                Flow::Reply(reply) => return Ok(Some(reply)),
                Flow::Later(task) => {
                    if let Some(reply) = task.await? {
                        return Ok(Some(reply));
                    }
                }
                Flow::Pass => {}
            }
        }
        Ok(None)
    }

    /// Stand in the way of something: each listener is handed the event and what would be done without it (`next`),
    /// and gives back what is to be the outcome. Heard in order; the last one's `next` is the sender's own.
    pub fn on_chain<E: Event>(
        &self,
        listener: impl Fn(&E, Box<dyn FnOnce() -> E::Reply>) -> E::Reply + 'static,
    ) -> Result<Disposer, KernelError> {
        self.scope.fiber.assert_active()?;
        let callback: ChainCallback = Rc::new(
            move |event: &dyn Any, next: Box<dyn FnOnce() -> Box<dyn Any>>| {
                let event = event
                    .downcast_ref::<E>()
                    .expect("an event is heard by the listeners of its own type");
                let next = Box::new(move || {
                    *next()
                        .downcast::<E::Reply>()
                        .expect("the next one answers as the event's type says")
                });
                Box::new(listener(event, next)) as Box<dyn Any>
            },
        );
        let root = self.root.clone();
        self.scope.fiber.effect(
            &format!("ctx.on_chain({:?})", std::any::type_name::<E>()),
            move || {
                let hook = Rc::new(ChainHook {
                    callback,
                    removed: Cell::new(false),
                });
                root.events
                    .chains
                    .borrow_mut()
                    .entry(TypeId::of::<E>())
                    .or_default()
                    .push(hook.clone());
                Ok(Some(Disposer::new(move || {
                    hook.removed.set(true);
                    if let Some(list) = root.events.chains.borrow_mut().get_mut(&TypeId::of::<E>())
                    {
                        list.retain(|h| !Rc::ptr_eq(h, &hook));
                    }
                })))
            },
        )
    }

    /// Do `inner`, with every listener of the chain standing in its way in turn.
    pub fn waterfall<E: Event + Clone>(
        &self,
        event: &E,
        inner: impl FnOnce() -> E::Reply + 'static,
    ) -> E::Reply {
        fn step<E: Event + Clone>(
            hooks: Rc<Vec<Rc<ChainHook>>>,
            mut index: usize,
            event: E,
            inner: Box<dyn FnOnce() -> E::Reply>,
        ) -> E::Reply {
            while hooks.get(index).is_some_and(|h| h.removed.get()) {
                index += 1;
            }
            let Some(hook) = hooks.get(index).cloned() else {
                return inner();
            };
            let (rest, ev) = (hooks.clone(), event.clone());
            let next: Box<dyn FnOnce() -> Box<dyn Any>> =
                Box::new(move || Box::new(step::<E>(rest, index + 1, ev, inner)) as Box<dyn Any>);
            *(hook.callback)(&event, next)
                .downcast::<E::Reply>()
                .expect("a listener answers as its event's type says")
        }
        let hooks = Rc::new(
            self.root
                .events
                .chains
                .borrow()
                .get(&TypeId::of::<E>())
                .cloned()
                .unwrap_or_default(),
        );
        step::<E>(hooks, 0, event.clone(), Box::new(inner))
    }
}

// ---------- what the kernel itself tells ----------

/// A fiber was made, or disposed (Cordis: `internal/plugin`).
pub struct PluginEvent(pub Fiber);
impl Event for PluginEvent {
    type Reply = ();
}

/// A fiber's plugin was replaced by another (Cordis: `internal/replace`).
pub struct ReplaceEvent(pub Fiber);
impl Event for ReplaceEvent {
    type Reply = ();
}

/// A fiber came into another state (Cordis: `internal/status`).
pub struct StatusEvent {
    pub fiber: Fiber,
    pub old: FiberState,
}
impl Event for StatusEvent {
    type Reply = ();
}

/// A service came, went or was replaced; heard by the listeners that mean that service by its name
/// (Cordis: `internal/service`).
pub struct ServiceEvent {
    pub name: String,
    pub value: Option<ServiceValue>,
}
impl Event for ServiceEvent {
    type Reply = ();
}
