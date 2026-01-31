use std::{
    fmt::Debug,
    marker::PhantomData,
    mem::ManuallyDrop,
    ptr::{self, null},
};

#[derive(Debug)]
pub(crate) struct Node<T> {
    payload: ManuallyDrop<T>,
    ptr: usize, // ptr == prev ^ next
}

impl<T> Node<T> {
    fn new(payload: T) -> Self {
        Self {
            payload: ManuallyDrop::new(payload),
            ptr: null::<Node<T>>() as usize,
        }
    }

    unsafe fn cleanup(&mut self) {
        unsafe {
            ManuallyDrop::drop(&mut self.payload);
        }
    }
}

impl<T> Drop for Node<T> {
    fn drop(&mut self) {
        // payload was dropped by list
    }
}

/// a list over nodes containing prev ^ next
/// to get next: next = xored ^ prev, to get prev: prev = xored ^ next
/// ->
/// start at head
/// head -> next = head.xored ^ 0
/// next -> next - next.xored ^ head
/// continue
pub struct List<T> {
    head: *const Node<T>, // head technically is next ^ 0
    end: *const Node<T>,  // end technically is prev ^ 0
    len: usize,
}

impl<T> List<T> {
    pub fn new() -> Self {
        Self {
            head: null(),
            end: null(),
            len: 0,
        }
    }

    fn get_node(&self, idx: usize) -> Option<*const Node<T>> {
        if self.head.is_null() || idx >= self.len {
            return None;
        }

        let mut prev: *const Node<T> = ptr::null();
        let mut current = self.head;

        for _ in 0..idx {
            let node = unsafe { &*current };
            let next = node.ptr ^ prev as usize;
            prev = current;
            current = next as *const Node<T>;

            if current.is_null() {
                return None;
            }
        }

        Some(current)
    }

    pub fn get(&self, idx: usize) -> Option<&T> {
        let current_node = self.get_node(idx)?;
        Some(&unsafe { &*current_node }.payload)
    }

    pub fn get_mut(&mut self, idx: usize) -> Option<&mut T> {
        let current_node = self.get_node(idx)?;
        Some(&mut unsafe { &mut *(current_node as *mut Node<T>) }.payload)
    }

    pub fn insert(&mut self, idx: usize, payload: T) {
        if idx > self.len {
            return;
        }
        if self.head.is_null() {
            assert!(self.end.is_null());
            let node = Box::into_raw(Box::new(Node::new(payload)));
            self.head = node;
            self.end = node;
            // node ptr is self ^ self == 0
            self.len += 1;
            return;
        }

        let next_node = self.get_node(idx);
        let prev_node = if idx > 0 {
            self.get_node(idx - 1).unwrap()
        } else {
            null()
        };

        let next_node_ptr = next_node.unwrap_or(null());

        let ptr = next_node_ptr as usize ^ prev_node as usize;
        let mut node = Node::new(payload);
        node.ptr = ptr;

        let node_ptr = Box::into_raw(Box::new(node)) as usize;

        if let Some(node) = next_node {
            unsafe { &mut *(node as *mut Node<T>) }.ptr ^= node_ptr ^ prev_node as usize;
        } else {
            self.end = node_ptr as *const Node<T>;
        }
        if idx > 0 {
            unsafe { &mut *(prev_node as *mut Node<T>) }.ptr ^= node_ptr ^ next_node_ptr as usize;
        } else {
            self.head = node_ptr as *const Node<T>;
        }

        self.len += 1;
    }

    pub fn remove(&mut self, idx: usize) -> Option<T> {
        if self.head.is_null() {
            return None;
        }

        let node = self.get_node(idx)?;
        let next_node = self.get_node(idx + 1);
        let prev_node = if idx > 0 {
            self.get_node(idx - 1).unwrap()
        } else {
            null()
        };

        // next node: ptr ^= node ^ prev_node
        // prev_node: ptr ^= node ^ next

        if let Some(next_node) = next_node {
            unsafe { &mut *(next_node as *mut Node<T>) }.ptr ^= node as usize ^ prev_node as usize;
        } else {
            self.end = prev_node;
        }
        if idx > 0 {
            unsafe { &mut *(prev_node as *mut Node<T>) }.ptr ^=
                node as usize ^ next_node.unwrap_or(null()) as usize;
        } else {
            self.head = next_node.unwrap_or(null());
        }

        let node = unsafe { &mut *(node as *mut Node<T>) };
        let payload = unsafe { ManuallyDrop::take(&mut node.payload) };
        self.len -= 1;
        Some(payload)
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.head.is_null()
    }
}

impl<T> Default for List<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Debug> Debug for List<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let iter = self.iter();

        f.debug_struct("List")
            .field("head", &self.head)
            .field("tail", &self.end)
            .finish()?;

        f.write_str("\ndata: [\n")?;
        for item in iter {
            writeln!(f, "\t{:?},", item)?;
        }
        writeln!(f, "]")?;
        Ok(())
    }
}

pub struct ListIter<'a, T> {
    list: PhantomData<&'a List<T>>,
    next: *const Node<T>,      // starts at end
    one_back: *const Node<T>,  // one behind next
    prev: *const Node<T>,      // starts at head
    one_ahead: *const Node<T>, // one behind prev
}

impl<T> List<T> {
    pub fn iter(&self) -> ListIter<'_, T> {
        ListIter {
            list: PhantomData,
            next: self.head,
            one_back: null(),
            prev: self.end,
            one_ahead: null(),
        }
    }
}

impl<'a, T> IntoIterator for &'a List<T> {
    type IntoIter = ListIter<'a, T>;
    type Item = &'a T;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<'a, T> DoubleEndedIterator for ListIter<'a, T> {
    fn next_back(&mut self) -> Option<Self::Item> {
        if self.prev.is_null() || ptr::addr_eq(self.next, self.prev) {
            None
        } else {
            let next_node = unsafe { &*self.prev };
            let next_ptr = next_node.ptr ^ self.one_ahead as usize;
            self.one_ahead = self.prev;
            self.prev = next_ptr as *const Node<T>;
            Some(&next_node.payload)
        }
    }
}

impl<'a, T> Iterator for ListIter<'a, T> {
    type Item = &'a T;

    fn next(&mut self) -> Option<Self::Item> {
        if self.next.is_null() || ptr::addr_eq(self.next, self.prev) {
            None
        } else {
            let next_node = unsafe { &*self.next };
            let next_ptr = next_node.ptr ^ self.one_back as usize;
            self.one_back = self.next;
            self.next = next_ptr as *const Node<T>;
            Some(&next_node.payload)
        }
    }
}

impl<T> Drop for List<T> {
    fn drop(&mut self) {
        let mut prev: *const Node<T> = std::ptr::null();
        let mut current = self.head;

        while !current.is_null() {
            let node = unsafe { &mut *(current as *mut Node<T>) };
            let next = node.ptr ^ prev as usize;

            unsafe { node.cleanup() };
            _ = unsafe { Box::from_raw(node) };

            prev = current;
            current = next as *const Node<T>;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{mem::ManuallyDrop, sync::atomic::AtomicU16};

    use crate::List;

    #[test]
    fn test_get_node() {
        let mut l: List<i32> = List::new();
        assert!(l.get_node(0).is_none());
        assert!(l.get_node(42).is_none());

        l.insert(0, 42);
        assert!(
            l.get_node(0)
                .is_some_and(|node| unsafe { &*node }.payload == ManuallyDrop::new(42))
        );
        assert!(l.get_node(1).is_none());
        l.insert(1, 4242);
        assert!(
            l.get_node(1)
                .is_some_and(|node| unsafe { &*node }.payload == ManuallyDrop::new(4242))
        );
        assert!(
            l.get_node(0)
                .is_some_and(|node| unsafe { &*node }.payload == ManuallyDrop::new(42))
        );
        assert!(l.get_node(2).is_none());
    }

    #[test]
    fn drops() {
        #[derive(Debug)]
        struct Droppable<'a> {
            count: &'a AtomicU16,
        }

        impl<'a> Drop for Droppable<'a> {
            fn drop(&mut self) {
                self.count
                    .fetch_add(1, std::sync::atomic::Ordering::Release);
            }
        }

        let counter = AtomicU16::new(0);

        let mut list: List<Droppable<'_>> = List::new();

        list.insert(0, Droppable { count: &counter });
        list.insert(1, Droppable { count: &counter });
        list.insert(1, Droppable { count: &counter });
        assert!(list.get(0).is_some());
        assert!(list.remove(0).is_some());

        drop(list);
        assert_eq!(counter.load(std::sync::atomic::Ordering::Acquire), 3);
    }

    #[test]
    fn insert() {
        let mut l = List::new();

        l.insert(0, 0);

        assert_eq!(l.len(), 1);
        assert_eq!(*l.get(0).unwrap(), 0);
        assert!(l.get(1).is_none());

        l.insert(1, 2);

        assert_eq!(l.len(), 2);
        assert_eq!(*l.get(0).unwrap(), 0);
        assert_eq!(*l.get(1).unwrap(), 2);
        assert!(l.get(2).is_none());

        l.insert(0, 42);
        l.insert(50, 50);

        assert_eq!(l.len(), 3);
        assert_eq!(*l.get(0).unwrap(), 42);
        assert_eq!(*l.get(1).unwrap(), 0);
        assert_eq!(*l.get(2).unwrap(), 2);
        assert!(l.get(3).is_none());
    }

    #[test]
    fn iter() {
        let mut l = List::new();

        for i in 0..10 {
            l.insert(i, i);
        }

        for (i, item) in l.iter().enumerate() {
            assert_eq!(i, *item);
        }

        for (item, i) in l.iter().rev().zip((0..l.len()).rev()) {
            assert_eq!(i, *item);
        }
    }
}
