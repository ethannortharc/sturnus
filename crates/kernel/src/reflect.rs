//! Services: what plugins provide to one another by name.
//!
//! A service is provided from a context and is then there for every context that means the same service by that name
//! (see `Context::isolate`). A fiber may use it only when it, or a fiber it was put in, says so in its `inject`: that
//! is what makes the kernel know to unload the user before the provider. The root context, which is no plugin's, may
//! use anything.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use serde_json::{Map, Value};

use crate::context::{Context, Root, Scope};
use crate::disposer::{Disposer, LocalBoxFuture};
use crate::error::KernelError;
use crate::events::ServiceEvent;
use crate::fiber::Fiber;
use crate::util::Gate;

/// A service as it is kept: usable from any thread.
pub type ServiceValue = Arc<dyn Any + Send + Sync>;

/// Whether a service is there for a context that asks (Cordis: `Service[check]`).
pub type ServiceCheck = Rc<dyn Fn(&Context) -> bool>;

/// One providing of a service.
pub(crate) struct Impl {
    pub(crate) uid: u64,
    pub(crate) name: String,
    /// Where it was provided from.
    pub(crate) scope: Scope,
    dependents: RefCell<Vec<Fiber>>,
    release: RefCell<Option<Rc<Gate>>>,
    pub(crate) value: RefCell<Option<ServiceValue>>,
    pub(crate) check: Option<ServiceCheck>,
    /// Which service of its name it is.
    pub(crate) isolate: u64,
}

impl Impl {
    pub(crate) fn add_dependent(&self, fiber: &Fiber) {
        let mut deps = self.dependents.borrow_mut();
        if !deps.iter().any(|f| f.same(fiber)) {
            deps.push(fiber.clone());
        }
    }

    pub(crate) fn remove_dependent(&self, fiber: &Fiber) -> bool {
        let mut deps = self.dependents.borrow_mut();
        let before = deps.len();
        deps.retain(|f| !f.same(fiber));
        deps.len() != before
    }

    pub(crate) fn dependents_len(&self) -> usize {
        self.dependents.borrow().len()
    }

    pub(crate) fn open_release(&self) {
        if let Some(gate) = self.release.borrow().clone() {
            gate.open();
        }
    }
}

#[derive(Default)]
pub(crate) struct ReflectState {
    store: RefCell<HashMap<u64, Rc<Impl>>>,
    counter: Cell<u64>,
}

impl ReflectState {
    /// Whether this providing is the one now there under its name.
    pub(crate) fn holds(&self, provided: &Rc<Impl>) -> bool {
        self.store
            .borrow()
            .get(&provided.isolate)
            .is_some_and(|i| Rc::ptr_eq(i, provided))
    }
}

/// The providing a place means by `name`. `strict`: only one whose provider is loaded.
pub(crate) fn get_impl(
    root: &Rc<Root>,
    scope: &Scope,
    name: &str,
    strict: bool,
) -> Option<Rc<Impl>> {
    let key = scope.key(name)?;
    let provided = root.reflect.store.borrow().get(&key).cloned()?;
    if strict && !provided.scope.fiber.available() {
        return None;
    }
    Some(provided)
}

pub(crate) struct Located {
    pub(crate) fiber: Option<Fiber>,
    pub(crate) provided: Option<Rc<Impl>>,
}

/// Where a use of the service `name` from `scope` leads, walking up its fibers (Cordis: `locate`).
/// - a fiber provides it itself, in the same isolation: that providing;
/// - a fiber says it needs it: what that fiber was loaded with, or nothing when it is not loaded;
/// - none: no fiber says it needs it, or the walk comes to a context that isolates the name again.
pub(crate) fn locate(scope: &Scope, name: &str) -> Option<Located> {
    let key = scope.key(name);
    let mut table = Some(scope.isolate.clone());
    let mut fiber = scope.fiber.clone();
    loop {
        let own = fiber
            .0
            .provisions
            .borrow()
            .iter()
            .rev()
            .find(|p| p.name == name && p.scope.key(name) == key)
            .cloned();
        if own.is_some() {
            return Some(Located {
                fiber: None,
                provided: own,
            });
        }
        loop {
            match &table {
                Some(t) if Rc::ptr_eq(t, &fiber.0.isolate) => break,
                Some(t) if t.has_own(name) => return None,
                Some(t) => table = t.parent.clone(),
                None => return None,
            }
        }
        let committed = fiber
            .0
            .committed
            .borrow()
            .as_ref()
            .and_then(|c| c.iter().find(|(n, _)| n == name).map(|(_, i)| i.clone()));
        if committed.is_some() || fiber.0.inject.borrow().has(name) {
            return Some(Located {
                fiber: Some(fiber),
                provided: committed,
            });
        }
        fiber.runtime()?;
        fiber = fiber.parent()?;
    }
}

/// Tell those who need the service `name` (the one of isolation `key`) that it came, went or was replaced: each fiber
/// that says it needs it looks again at what is there and moves accordingly; then the listeners are told.
pub(crate) fn notify(root: &Rc<Root>, key: u64, name: &str) {
    for runtime in root.registry.values() {
        for fiber in runtime.fibers() {
            if !fiber.0.inject.borrow().has(name) || fiber.scope().key(name) != Some(key) {
                continue;
            }
            fiber.check_impl(name);
            fiber.refresh();
        }
    }
    let value = root
        .reflect
        .store
        .borrow()
        .get(&key)
        .and_then(|i| i.value.borrow().clone());
    let Some(root_fiber) = root.root_fiber.borrow().clone() else {
        return;
    };
    let name_ = name.to_string();
    let from = root_fiber
        .scope()
        .ctx(root)
        .with_filter(Rc::new(move |target: &Context| {
            target.scope.key(&name_) == Some(key)
        }));
    if let Err(e) = from.emit(&ServiceEvent {
        name: name.to_string(),
        value,
    }) {
        tracing::error!("a listener failed: {e}");
    }
}

impl Context {
    /// Provide the service `name` from here, for as long as this context's fiber is loaded. What comes back takes
    /// it away earlier; that waits until the fibers that use it have unloaded.
    pub fn provide<T: Any + Send + Sync>(
        &self,
        name: &str,
        value: Arc<T>,
    ) -> Result<Disposer, KernelError> {
        self.provide_any(name, Some(value as ServiceValue), None)
    }

    /// Say that the service `name` is provided from here, with its value given later by `set`.
    pub fn declare(&self, name: &str) -> Result<Disposer, KernelError> {
        self.provide_any(name, None, None)
    }

    pub fn provide_any(
        &self,
        name: &str,
        value: Option<ServiceValue>,
        check: Option<ServiceCheck>,
    ) -> Result<Disposer, KernelError> {
        let (root, scope, name) = (self.root.clone(), self.scope.clone(), name.to_string());
        self.scope
            .fiber
            .effect(&format!("ctx.provide({name:?})"), move || {
                root.isolate
                    .own
                    .borrow_mut()
                    .entry(name.clone())
                    .or_insert_with(crate::util::unique);
                let key = scope
                    .key(&name)
                    .expect("the root names every service that was provided");
                if let Some(there) = root.reflect.store.borrow().get(&key) {
                    anyhow::bail!(
                        "service \"{name}\" has been registered at <{}>",
                        there.scope.fiber.name()
                    );
                }
                root.reflect.counter.set(root.reflect.counter.get() + 1);
                let provided = Rc::new(Impl {
                    uid: root.reflect.counter.get(),
                    name: name.clone(),
                    scope: scope.clone(),
                    dependents: RefCell::new(Vec::new()),
                    release: RefCell::new(None),
                    value: RefCell::new(value),
                    check,
                    isolate: key,
                });
                root.reflect
                    .store
                    .borrow_mut()
                    .insert(key, provided.clone());
                scope.fiber.0.provisions.borrow_mut().push(provided.clone());
                if scope.fiber.available() {
                    notify(&root, key, &name);
                }
                Ok(Some(Disposer::from_fn(move || {
                    if root.reflect.holds(&provided) {
                        root.reflect.store.borrow_mut().remove(&provided.isolate);
                    }
                    notify(&root, provided.isolate, &name);
                    // (what is taken away can gain no new user. It waits only for those that have it to clean up, and
                    // yields even with none, so that the cleaning up of a fiber put inside can still use the service it
                    // inherited before its providing is gone)
                    let gate = Gate::new();
                    *provided.release.borrow_mut() = Some(gate.clone());
                    if provided.dependents_len() == 0 {
                        gate.open();
                    }
                    Some(Box::pin(async move {
                        crate::util::microtask().await;
                        gate.wait().await;
                        *provided.release.borrow_mut() = None;
                        // (its own fiber can use it until what depends on it is cleaned up)
                        scope
                            .fiber
                            .0
                            .provisions
                            .borrow_mut()
                            .retain(|p| !Rc::ptr_eq(p, &provided));
                    }) as LocalBoxFuture<()>)
                })))
            })
    }

    /// Give the service `name`, provided from this fiber, its value.
    pub fn set<T: Any + Send + Sync>(&self, name: &str, value: Arc<T>) -> Result<(), KernelError> {
        let provided = self
            .scope
            .key(name)
            .and_then(|key| self.root.reflect.store.borrow().get(&key).cloned());
        let Some(provided) = provided else {
            return Err(KernelError::Access(format!(
                "cannot set property \"{name}\" without provide"
            )));
        };
        if !provided.scope.fiber.same(&self.scope.fiber) {
            return Err(KernelError::Access(format!(
                "cannot set property \"{name}\" in multiple fibers"
            )));
        }
        *provided.value.borrow_mut() = Some(value);
        Ok(())
    }

    /// The service `name`, as whatever it is.
    pub fn get_any(&self, name: &str) -> Result<ServiceValue, KernelError> {
        let none = || KernelError::Access(format!("service \"{name}\" is not there"));
        // (the root context is no plugin's and can say no `inject`: it may use what is there)
        if self.scope.fiber.runtime().is_none() {
            let provided = get_impl(&self.root, &self.scope, name, false).ok_or_else(none)?;
            return provided.value.borrow().clone().ok_or_else(none);
        }
        match locate(&self.scope, name) {
            None => Err(KernelError::Access(format!(
                "cannot get property \"{name}\" without inject"
            ))),
            Some(Located {
                provided: Some(provided),
                ..
            }) => provided.value.borrow().clone().ok_or_else(none),
            Some(_) => Err(KernelError::Access(format!(
                "cannot get required service \"{name}\" in inactive context"
            ))),
        }
    }

    /// The service `name`. It is had only where this context's fiber, or one it was put in, says it needs it, and
    /// while that fiber is loaded.
    pub fn get<T: Any + Send + Sync>(&self, name: &str) -> Result<Arc<T>, KernelError> {
        self.get_any(name)?.downcast::<T>().map_err(|_| {
            KernelError::Access(format!(
                "service \"{name}\" is not a {}",
                std::any::type_name::<T>()
            ))
        })
    }

    /// The service `name` when it can be had here, else nothing.
    pub fn try_get<T: Any + Send + Sync>(&self, name: &str) -> Option<Arc<T>> {
        self.get(name).ok()
    }

    /// Whether a loaded provider of the service `name` is there for this context, used or not.
    pub fn has(&self, name: &str) -> bool {
        get_impl(&self.root, &self.scope, name, true).is_some()
    }

    /// What is said to the service `name` from here: what the fiber that needs it says in its `inject`, with what
    /// `intercept` said on the way down laid over it, the nearest last. The service reads it when it is used.
    pub fn intercepted(&self, name: &str) -> Map<String, Value> {
        let mut values: Vec<Value> = Vec::new();
        let mut table = Some(self.scope.intercept.clone());
        while let Some(t) = table {
            if !t.has(name) {
                break;
            }
            if let Some(v) = t.own.borrow().get(name) {
                values.insert(0, v.clone());
            }
            table = t.parent.clone();
        }
        let said = locate(&self.scope, name)
            .and_then(|l| l.fiber)
            .and_then(|f| f.0.inject.borrow().get(name).cloned());
        if let Some(v) = said.filter(|v| !v.is_null()) {
            values.insert(0, v);
        }
        let mut merged = Map::new();
        for v in values {
            if let Value::Object(o) = v {
                merged.extend(o);
            }
        }
        merged
    }
}
