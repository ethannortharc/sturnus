//! Small things the kernel is made of.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::task::Poll;

thread_local! {
    static NEXT: Cell<u64> = const { Cell::new(0) };
}

/// A number no other thing of this thread's kernel has (Cordis uses a `Symbol` or a counter where this is used).
pub(crate) fn unique() -> u64 {
    NEXT.with(|n| {
        n.set(n.get() + 1);
        n.get()
    })
}

/// Let what is ready to run on this thread run first, in the order it became ready, then go on: what
/// `await Promise.resolve()` does in JavaScript, where the rest of an async function is a microtask queued behind those
/// already queued. (`tokio::task::yield_now` will not do: it hands the waker to the scheduler, which wakes the tasks
/// that yielded last in, first out, so a phase started later would go on before one started earlier.)
pub(crate) async fn microtask() {
    let mut yielded = false;
    std::future::poll_fn(|cx| {
        if yielded {
            return Poll::Ready(());
        }
        yielded = true;
        // (a task of a `LocalSet` woken while it runs is put at the back of the queue once it returns)
        cx.waker().wake_by_ref();
        Poll::Pending
    })
    .await
}

/// An ordered list whose entries are removed by the handle given when they were put in (Cordis's `DisposableList`).
/// What is put in front comes before what was put in front earlier; what is pushed comes after all that was pushed.
pub(crate) struct DisposableList<T> {
    sn: i64,
    items: BTreeMap<i64, T>,
}

impl<T> Default for DisposableList<T> {
    fn default() -> Self {
        Self {
            sn: 0,
            items: BTreeMap::new(),
        }
    }
}

impl<T: Clone> DisposableList<T> {
    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn push(&mut self, value: T) -> i64 {
        self.sn += 1;
        self.items.insert(self.sn, value);
        self.sn
    }

    pub fn unshift(&mut self, value: T) -> i64 {
        self.sn += 1;
        self.items.insert(-self.sn, value);
        -self.sn
    }

    pub fn remove(&mut self, key: i64) -> bool {
        self.items.remove(&key).is_some()
    }

    pub fn clear(&mut self) -> Vec<T> {
        std::mem::take(&mut self.items).into_values().collect()
    }

    pub fn values(&self) -> Vec<T> {
        self.items.values().cloned().collect()
    }

    pub fn find(&self, pred: impl Fn(&T) -> bool) -> Option<i64> {
        self.items.iter().find(|(_, v)| pred(v)).map(|(k, _)| *k)
    }
}

/// Something that happens once and can be waited for: a phase of a fiber in flight, a provider waiting for its
/// dependents (where Cordis keeps a promise and its `resolve`).
#[derive(Default)]
pub(crate) struct Gate {
    open: Cell<bool>,
    notify: tokio::sync::Notify,
}

impl Gate {
    pub fn new() -> Rc<Self> {
        Rc::new(Self::default())
    }

    pub fn open(&self) {
        self.open.set(true);
        self.notify.notify_waiters();
    }

    pub async fn wait(&self) {
        loop {
            let notified = self.notify.notified();
            if self.open.get() {
                return;
            }
            notified.await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_keeps_its_order_and_gives_up_what_is_removed() {
        let mut l = DisposableList::default();
        let a = l.push("a");
        l.push("b");
        l.unshift("y");
        l.unshift("x");
        assert_eq!(l.values(), ["x", "y", "a", "b"]);
        assert!(l.remove(a));
        assert!(!l.remove(a));
        assert_eq!(l.len(), 3);
        assert_eq!(l.clear(), ["x", "y", "b"]);
        assert_eq!(l.len(), 0);
    }
}
