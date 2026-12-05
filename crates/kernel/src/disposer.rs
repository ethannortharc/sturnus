//! What undoes something that was set up: called once, and what it leaves to wait for.

use std::cell::{Cell, RefCell};
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;

use crate::util::unique;

/// A future of the kernel's own thread.
pub type LocalBoxFuture<T> = Pin<Box<dyn Future<Output = T> + 'static>>;

type DisposeFn = Box<dyn FnOnce() -> Option<LocalBoxFuture<()>>>;

/// What an effect is made of, for looking at: its label and the effects set up inside it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EffectMeta {
    pub label: String,
    pub children: Vec<EffectMeta>,
}

struct Inner {
    id: u64,
    f: RefCell<Option<DisposeFn>>,
    label: RefCell<Option<String>>,
    children: RefCell<Vec<EffectMeta>>,
    called: Cell<bool>,
}

/// A disposer: cloning it gives the same one. Calling it a second time does nothing.
#[derive(Clone)]
pub struct Disposer(Rc<Inner>);

impl Disposer {
    fn make(f: DisposeFn) -> Self {
        Disposer(Rc::new(Inner {
            id: unique(),
            f: RefCell::new(Some(f)),
            label: RefCell::new(None),
            children: RefCell::new(Vec::new()),
            called: Cell::new(false),
        }))
    }

    /// One that is done when it returns.
    pub fn new(f: impl FnOnce() + 'static) -> Self {
        Self::make(Box::new(move || {
            f();
            None
        }))
    }

    /// One that leaves something to wait for.
    pub fn new_async<F: Future<Output = ()> + 'static>(f: impl FnOnce() -> F + 'static) -> Self {
        Self::make(Box::new(move || Some(Box::pin(f()) as LocalBoxFuture<()>)))
    }

    /// One that may or may not leave something to wait for.
    pub fn from_fn(f: impl FnOnce() -> Option<LocalBoxFuture<()>> + 'static) -> Self {
        Self::make(Box::new(f))
    }

    pub(crate) fn labelled(self, label: &str) -> Self {
        *self.0.label.borrow_mut() = Some(label.to_string());
        self
    }

    pub(crate) fn add_child(&self, meta: EffectMeta) {
        self.0.children.borrow_mut().push(meta);
    }

    pub fn same(&self, other: &Disposer) -> bool {
        self.0.id == other.0.id
    }

    pub fn called(&self) -> bool {
        self.0.called.get()
    }

    /// What it is, when it is an effect's: its label and the effects inside it.
    pub fn meta(&self) -> Option<EffectMeta> {
        self.0.label.borrow().as_ref().map(|label| EffectMeta {
            label: label.clone(),
            children: self.0.children.borrow().clone(),
        })
    }

    /// Undo it. What is still to be waited for comes back; `None` when it is done, or was called before.
    pub fn call(&self) -> Option<LocalBoxFuture<()>> {
        self.0.called.set(true);
        let f = self.0.f.borrow_mut().take()?;
        f()
    }

    /// Undo it and wait until it is done.
    pub async fn dispose(&self) {
        if let Some(rest) = self.call() {
            rest.await;
        }
    }

    /// Undo it and let what it leaves to wait for run on by itself (as calling a disposer without `await` does in
    /// JavaScript). Only on the kernel's thread.
    pub fn fire(&self) {
        if let Some(rest) = self.call() {
            tokio::task::spawn_local(rest);
        }
    }
}

impl std::fmt::Debug for Disposer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Disposer#{}", self.0.id)
    }
}
