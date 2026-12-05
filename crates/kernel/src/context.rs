//! The context: what a plugin is handed, and everything it sets up goes through.
//!
//! A context is a fiber seen from a place: the fiber whose effects it adds to, which services of a name it means
//! (`isolate`), and what it says to the services it uses (`intercept`). Cloning one is cheap.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use serde_json::Value;

use crate::events::EventsState;
use crate::fiber::Fiber;
use crate::reflect::ReflectState;
use crate::registry::Registry;
use crate::util::unique;

/// Names to values, with what is not named here looked for in the table this one was made from (where Cordis uses an
/// object and its prototype chain).
pub(crate) struct Table<V> {
    pub(crate) parent: Option<Rc<Table<V>>>,
    pub(crate) own: RefCell<HashMap<String, V>>,
}

impl<V: Clone> Table<V> {
    pub(crate) fn root() -> Rc<Self> {
        Rc::new(Table {
            parent: None,
            own: RefCell::new(HashMap::new()),
        })
    }

    pub(crate) fn child(parent: &Rc<Self>, name: &str, value: V) -> Rc<Self> {
        Rc::new(Table {
            parent: Some(parent.clone()),
            own: RefCell::new(HashMap::from([(name.to_string(), value)])),
        })
    }

    pub(crate) fn get(&self, name: &str) -> Option<V> {
        if let Some(v) = self.own.borrow().get(name) {
            return Some(v.clone());
        }
        self.parent.as_ref().and_then(|p| p.get(name))
    }

    pub(crate) fn has_own(&self, name: &str) -> bool {
        self.own.borrow().contains_key(name)
    }

    pub(crate) fn has(&self, name: &str) -> bool {
        self.has_own(name) || self.parent.as_ref().is_some_and(|p| p.has(name))
    }
}

/// What all contexts of one kernel share.
pub(crate) struct Root {
    pub(crate) registry: Registry,
    pub(crate) reflect: ReflectState,
    pub(crate) events: EventsState,
    pub(crate) root_fiber: RefCell<Option<Fiber>>,
    pub(crate) isolate: Rc<Table<u64>>,
    pub(crate) intercept: Rc<Table<Value>>,
}

/// A place in the tree of fibers, without the kernel it is in: what the kernel itself keeps of a context, so that
/// what it keeps does not hold the kernel in turn.
#[derive(Clone)]
pub(crate) struct Scope {
    pub(crate) fiber: Fiber,
    pub(crate) isolate: Rc<Table<u64>>,
    pub(crate) intercept: Rc<Table<Value>>,
}

impl Scope {
    pub(crate) fn ctx(&self, root: &Rc<Root>) -> Context {
        Context {
            root: root.clone(),
            scope: self.clone(),
            filter: None,
        }
    }

    pub(crate) fn key(&self, name: &str) -> Option<u64> {
        self.isolate.get(name)
    }
}

pub(crate) type Filter = Rc<dyn Fn(&Context) -> bool>;

/// What tells one service of a name from another of the same name (Cordis: the symbol a context is isolated with).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IsolateLabel(pub(crate) u64);

impl IsolateLabel {
    /// A label no context has yet.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        IsolateLabel(unique())
    }
}

#[derive(Clone)]
pub struct Context {
    pub(crate) root: Rc<Root>,
    pub(crate) scope: Scope,
    /// Which listeners an event sent from here reaches (Cordis: `Context.filter`).
    pub(crate) filter: Option<Filter>,
}

impl Context {
    /// A kernel of its own: the root context, with nothing in it.
    pub fn new() -> Context {
        let isolate = Table::root();
        let intercept = Table::root();
        let root = Rc::new(Root {
            registry: Registry::default(),
            reflect: ReflectState::default(),
            events: EventsState::default(),
            root_fiber: RefCell::new(None),
            isolate: isolate.clone(),
            intercept: intercept.clone(),
        });
        let fiber = Fiber::root(&root, isolate.clone(), intercept.clone());
        *root.root_fiber.borrow_mut() = Some(fiber.clone());
        Context {
            root,
            scope: Scope {
                fiber,
                isolate,
                intercept,
            },
            filter: None,
        }
    }

    /// The fiber this context adds to.
    pub fn fiber(&self) -> Fiber {
        self.scope.fiber.clone()
    }

    /// The root context of this kernel.
    pub fn root(&self) -> Context {
        let fiber = self
            .root
            .root_fiber
            .borrow()
            .clone()
            .expect("a kernel has its root fiber");
        Context {
            root: self.root.clone(),
            scope: Scope {
                fiber,
                isolate: self.root.isolate.clone(),
                intercept: self.root.intercept.clone(),
            },
            filter: None,
        }
    }

    /// A context of the same fiber for which the service `name` is another one than for the rest: what is provided
    /// under that name from it is seen only from it and what is made from it.
    pub fn isolate(&self, name: &str) -> Context {
        self.isolate_as(name, unique())
    }

    /// A context for which the service `name` is the one `label` stands for: two contexts isolated with one label
    /// mean the same service by that name, wherever they are.
    pub fn isolate_with(&self, name: &str, label: IsolateLabel) -> Context {
        self.isolate_as(name, label.0)
    }

    /// Which service this context means by `name`, as a label another context can be isolated with; none when no
    /// service of that name was ever provided or isolated.
    pub fn isolate_label(&self, name: &str) -> Option<IsolateLabel> {
        self.scope.key(name).map(IsolateLabel)
    }

    pub(crate) fn isolate_as(&self, name: &str, label: u64) -> Context {
        let mut ctx = self.clone();
        ctx.scope.isolate = Table::child(&self.scope.isolate, name, label);
        ctx
    }

    /// A context of the same fiber that says `config` to the service `name` whenever it uses it; what was said
    /// further out is merged under it.
    pub fn intercept(&self, name: &str, config: Value) -> Context {
        let mut ctx = self.clone();
        ctx.scope.intercept = Table::child(&self.scope.intercept, name, config);
        ctx
    }

    pub(crate) fn with_filter(&self, filter: Filter) -> Context {
        let mut ctx = self.clone();
        ctx.filter = Some(filter);
        ctx
    }

    /// Whether two contexts are the same place: the same fiber, meaning the same services.
    pub fn same(&self, other: &Context) -> bool {
        self.scope.fiber.same(&other.scope.fiber)
            && Rc::ptr_eq(&self.scope.isolate, &other.scope.isolate)
            && Rc::ptr_eq(&self.scope.intercept, &other.scope.intercept)
    }
}

impl Default for Context {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for Context {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Context <{}>", self.scope.fiber.name())
    }
}
