use crate::hashbrown::hash_table::{self, HashTable};
use crate::hashlink::DefaultHashBuilder;
use alloc::boxed::Box;
use core::{
    borrow::Borrow,
    hash::{BuildHasher, Hash},
    marker::PhantomData,
    mem::{self, MaybeUninit},
    ptr::{self, NonNull},
};
pub struct LinkedHashMap<K, V, S = DefaultHashBuilder> {
    table: HashTable<NonNull<Node<K, V>>>,
    hash_builder: S,
    values: Option<NonNull<Node<K, V>>>,
    free: Option<NonNull<Node<K, V>>>,
}
impl<K, V> LinkedHashMap<K, V> {
    #[inline]
    pub fn new() -> Self {
        Self {
            hash_builder: DefaultHashBuilder::default(),
            table: HashTable::new(),
            values: None,
            free: None,
        }
    }
}
impl<K, V, S> LinkedHashMap<K, V, S> {
    #[inline]
    pub fn len(&self) -> usize {
        self.table.len()
    }
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    #[inline]
    pub fn clear(&mut self) {
        self.table.clear();
        if let Some(values) = self.values {
            unsafe {
                drop_value_nodes(values);
            }
        }
    }
    #[inline]
    pub fn iter(&self) -> Iter<'_, K, V> {
        let (head, tail) = if let Some(values) = self.values {
            unsafe {
                let ValueLinks { next, prev } = values.as_ref().links.value;
                (next.as_ptr(), prev.as_ptr())
            }
        } else {
            (ptr::null_mut(), ptr::null_mut())
        };
        Iter {
            head,
            tail,
            remaining: self.len(),
            marker: PhantomData,
        }
    }
}
impl<K, V, S> LinkedHashMap<K, V, S>
where
    K: Eq + Hash,
    S: BuildHasher,
{
    #[inline]
    pub fn insert(&mut self, k: K, v: V) -> Option<V> {
        match self.raw_entry_mut().from_key(&k) {
            RawEntryMut::Occupied(mut occupied) => {
                occupied.to_back();
                Some(occupied.replace_value(v))
            }
            RawEntryMut::Vacant(vacant) => {
                vacant.insert(k, v);
                None
            }
        }
    }
    #[inline]
    pub fn remove<Q>(&mut self, k: &Q) -> Option<V>
    where
        K: Borrow<Q>,
        Q: Hash + Eq + ?Sized,
    {
        match self.raw_entry_mut().from_key(k) {
            RawEntryMut::Occupied(occupied) => Some(occupied.remove()),
            RawEntryMut::Vacant(_) => None,
        }
    }
    #[inline]
    pub fn pop_front(&mut self) -> Option<(K, V)> {
        if self.is_empty() {
            return None;
        }
        unsafe {
            let front = (*self.values.as_ptr()).links.value.next;
            let hash = hash_node(&self.hash_builder, front);
            match self
                .raw_entry_mut()
                .from_hash(hash, |k| k.eq(front.as_ref().key_ref()))
            {
                RawEntryMut::Occupied(occupied) => Some(occupied.remove_entry()),
                RawEntryMut::Vacant(_) => None,
            }
        }
    }
}
impl<K, V, S> LinkedHashMap<K, V, S>
where
    S: BuildHasher,
{
    #[inline]
    pub fn raw_entry_mut(&mut self) -> RawEntryBuilderMut<'_, K, V, S> {
        RawEntryBuilderMut { map: self }
    }
}
impl<K, V, S> Drop for LinkedHashMap<K, V, S> {
    #[inline]
    fn drop(&mut self) {
        unsafe {
            if let Some(values) = self.values {
                drop_value_nodes(values);
                let _ = Box::from_raw(values.as_ptr());
            }
            drop_free_nodes(self.free);
        }
    }
}
unsafe impl<K: Send, V: Send, S: Send> Send for LinkedHashMap<K, V, S> {}
unsafe impl<K: Sync, V: Sync, S: Sync> Sync for LinkedHashMap<K, V, S> {}
pub struct RawEntryBuilderMut<'a, K, V, S> {
    map: &'a mut LinkedHashMap<K, V, S>,
}
impl<'a, K, V, S> RawEntryBuilderMut<'a, K, V, S>
where
    S: BuildHasher,
{
    #[inline]
    pub fn from_key<Q>(self, k: &Q) -> RawEntryMut<'a, K, V, S>
    where
        K: Borrow<Q>,
        Q: Hash + Eq + ?Sized,
    {
        let hash = hash_key(&self.map.hash_builder, k);
        self.from_key_hashed_nocheck(hash, k)
    }
    #[inline]
    pub fn from_key_hashed_nocheck<Q>(self, hash: u64, k: &Q) -> RawEntryMut<'a, K, V, S>
    where
        K: Borrow<Q>,
        Q: Hash + Eq + ?Sized,
    {
        self.from_hash(hash, move |o| k.eq(o.borrow()))
    }
    #[inline]
    pub fn from_hash(
        self,
        hash: u64,
        mut is_match: impl FnMut(&K) -> bool,
    ) -> RawEntryMut<'a, K, V, S> {
        let entry = self
            .map
            .table
            .find_entry(hash, move |k| is_match(unsafe { (*k).as_ref().key_ref() }));
        match entry {
            Ok(occupied) => RawEntryMut::Occupied(RawOccupiedEntryMut {
                free: &mut self.map.free,
                values: &mut self.map.values,
                entry: occupied,
            }),
            Err(absent) => RawEntryMut::Vacant(RawVacantEntryMut {
                hash_builder: &self.map.hash_builder,
                values: &mut self.map.values,
                free: &mut self.map.free,
                entry: absent,
            }),
        }
    }
}
pub enum RawEntryMut<'a, K, V, S> {
    Occupied(RawOccupiedEntryMut<'a, K, V>),
    Vacant(RawVacantEntryMut<'a, K, V, S>),
}
pub struct RawOccupiedEntryMut<'a, K, V> {
    free: &'a mut Option<NonNull<Node<K, V>>>,
    values: &'a mut Option<NonNull<Node<K, V>>>,
    entry: hash_table::OccupiedEntry<'a, NonNull<Node<K, V>>>,
}
impl<'a, K, V> RawOccupiedEntryMut<'a, K, V> {
    #[inline]
    pub fn into_mut(self) -> &'a mut V {
        self.into_key_value().1
    }
    #[inline]
    pub fn into_key_value(self) -> (&'a mut K, &'a mut V) {
        unsafe {
            let node = *self.entry.into_mut();
            let (key, value) = (*node.as_ptr()).entry_mut();
            (key, value)
        }
    }
    #[inline]
    pub fn to_back(&mut self) {
        unsafe {
            let node = *self.entry.get_mut();
            detach_node(node);
            attach_before(node, NonNull::new_unchecked(self.values.as_ptr()));
        }
    }
    #[inline]
    pub fn replace_value(&mut self, value: V) -> V {
        unsafe {
            let mut node = *self.entry.get_mut();
            mem::replace(&mut node.as_mut().entry_mut().1, value)
        }
    }
    #[inline]
    pub fn remove(self) -> V {
        self.remove_entry().1
    }
    #[inline]
    pub fn remove_entry(self) -> (K, V) {
        let node = self.entry.remove().0;
        unsafe { remove_node(self.free, node) }
    }
}
pub struct RawVacantEntryMut<'a, K, V, S> {
    hash_builder: &'a S,
    values: &'a mut Option<NonNull<Node<K, V>>>,
    free: &'a mut Option<NonNull<Node<K, V>>>,
    entry: hash_table::AbsentEntry<'a, NonNull<Node<K, V>>>,
}
impl<'a, K, V, S> RawVacantEntryMut<'a, K, V, S> {
    #[inline]
    pub fn insert(self, key: K, value: V) -> (&'a mut K, &'a mut V)
    where
        K: Hash,
        S: BuildHasher,
    {
        let hash = hash_key(self.hash_builder, &key);
        self.insert_hashed_nocheck(hash, key, value)
    }
    #[inline]
    pub fn insert_hashed_nocheck(self, hash: u64, key: K, value: V) -> (&'a mut K, &'a mut V)
    where
        K: Hash,
        S: BuildHasher,
    {
        let hash_builder = self.hash_builder;
        self.insert_with_hasher(hash, key, value, |k| hash_key(hash_builder, k))
    }
    #[inline]
    pub fn insert_with_hasher(
        self,
        hash: u64,
        key: K,
        value: V,
        hasher: impl Fn(&K) -> u64,
    ) -> (&'a mut K, &'a mut V)
    where
        S: BuildHasher,
    {
        self.insert_entry_with_hasher(hash, key, value, hasher)
            .into_key_value()
    }
    #[inline]
    pub fn insert_entry_with_hasher(
        self,
        hash: u64,
        key: K,
        value: V,
        hasher: impl Fn(&K) -> u64,
    ) -> RawOccupiedEntryMut<'a, K, V>
    where
        S: BuildHasher,
    {
        unsafe {
            ensure_guard_node(self.values);
            let mut new_node = allocate_node(self.free);
            new_node.as_mut().put_entry((key, value));
            attach_before(new_node, NonNull::new_unchecked(self.values.as_ptr()));
            let node = self
                .entry
                .into_table()
                .insert_unique(hash, new_node, move |k| hasher((*k).as_ref().key_ref()));
            RawOccupiedEntryMut {
                free: self.free,
                values: self.values,
                entry: node,
            }
        }
    }
}
pub struct Iter<'a, K, V> {
    head: *const Node<K, V>,
    tail: *const Node<K, V>,
    remaining: usize,
    marker: PhantomData<(&'a K, &'a V)>,
}
impl<'a, K, V> Iterator for Iter<'a, K, V> {
    type Item = (&'a K, &'a V);
    #[inline]
    fn next(&mut self) -> Option<(&'a K, &'a V)> {
        if self.remaining == 0 {
            None
        } else {
            self.remaining -= 1;
            unsafe {
                let (key, value) = (*self.head).entry_ref();
                self.head = (*self.head).links.value.next.as_ptr();
                Some((key, value))
            }
        }
    }
    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.remaining, Some(self.remaining))
    }
}
impl<'a, K, V> DoubleEndedIterator for Iter<'a, K, V> {
    #[inline]
    fn next_back(&mut self) -> Option<(&'a K, &'a V)> {
        if self.remaining == 0 {
            None
        } else {
            self.remaining -= 1;
            unsafe {
                let tail = self.tail;
                self.tail = (*tail).links.value.prev.as_ptr();
                let (key, value) = (*tail).entry_ref();
                Some((key, value))
            }
        }
    }
}
struct ValueLinks<K, V> {
    next: NonNull<Node<K, V>>,
    prev: NonNull<Node<K, V>>,
}
impl<K, V> Clone for ValueLinks<K, V> {
    #[inline]
    fn clone(&self) -> Self {
        *self
    }
}
impl<K, V> Copy for ValueLinks<K, V> {}
struct FreeLink<K, V> {
    next: Option<NonNull<Node<K, V>>>,
}
impl<K, V> Clone for FreeLink<K, V> {
    #[inline]
    fn clone(&self) -> Self {
        *self
    }
}
impl<K, V> Copy for FreeLink<K, V> {}
union Links<K, V> {
    value: ValueLinks<K, V>,
    free: FreeLink<K, V>,
}
struct Node<K, V> {
    entry: MaybeUninit<(K, V)>,
    links: Links<K, V>,
}
impl<K, V> Node<K, V> {
    #[inline]
    unsafe fn put_entry(&mut self, entry: (K, V)) {
        unsafe { self.entry.as_mut_ptr().write(entry) }
    }
    #[inline]
    unsafe fn entry_ref(&self) -> &(K, V) {
        unsafe { &*self.entry.as_ptr() }
    }
    #[inline]
    unsafe fn key_ref(&self) -> &K {
        unsafe { &(*self.entry.as_ptr()).0 }
    }
    #[inline]
    unsafe fn entry_mut(&mut self) -> &mut (K, V) {
        unsafe { &mut *self.entry.as_mut_ptr() }
    }
    #[inline]
    unsafe fn take_entry(&mut self) -> (K, V) {
        unsafe { self.entry.as_ptr().read() }
    }
}
trait OptNonNullExt<T> {
    fn as_ptr(self) -> *mut T;
}
impl<T> OptNonNullExt<T> for Option<NonNull<T>> {
    #[inline]
    fn as_ptr(self) -> *mut T {
        match self {
            Some(ptr) => ptr.as_ptr(),
            None => ptr::null_mut(),
        }
    }
}
#[inline]
unsafe fn ensure_guard_node<K, V>(head: &mut Option<NonNull<Node<K, V>>>) {
    if head.is_none() {
        let mut p = unsafe {
            NonNull::new_unchecked(Box::into_raw(Box::new(Node {
                entry: MaybeUninit::uninit(),
                links: Links {
                    value: ValueLinks {
                        next: NonNull::dangling(),
                        prev: NonNull::dangling(),
                    },
                },
            })))
        };
        unsafe { p.as_mut().links.value = ValueLinks { next: p, prev: p } };
        *head = Some(p);
    }
}
#[inline]
unsafe fn attach_before<K, V>(mut to_attach: NonNull<Node<K, V>>, mut node: NonNull<Node<K, V>>) {
    unsafe {
        to_attach.as_mut().links.value = ValueLinks {
            prev: node.as_ref().links.value.prev,
            next: node,
        };
        node.as_mut().links.value.prev = to_attach;
        (*to_attach.as_mut().links.value.prev.as_ptr())
            .links
            .value
            .next = to_attach;
    }
}
#[inline]
unsafe fn detach_node<K, V>(mut node: NonNull<Node<K, V>>) {
    unsafe {
        node.as_mut().links.value.prev.as_mut().links.value.next = node.as_ref().links.value.next;
        node.as_mut().links.value.next.as_mut().links.value.prev = node.as_ref().links.value.prev;
    }
}
#[inline]
unsafe fn push_free<K, V>(
    free_list: &mut Option<NonNull<Node<K, V>>>,
    mut node: NonNull<Node<K, V>>,
) {
    unsafe { node.as_mut().links.free.next = *free_list };
    *free_list = Some(node);
}
#[inline]
unsafe fn pop_free<K, V>(
    free_list: &mut Option<NonNull<Node<K, V>>>,
) -> Option<NonNull<Node<K, V>>> {
    if let Some(free) = *free_list {
        *free_list = unsafe { free.as_ref().links.free.next };
        Some(free)
    } else {
        None
    }
}
#[inline]
unsafe fn allocate_node<K, V>(free_list: &mut Option<NonNull<Node<K, V>>>) -> NonNull<Node<K, V>> {
    if let Some(mut free) = unsafe { pop_free(free_list) } {
        unsafe {
            free.as_mut().links.value = ValueLinks {
                next: NonNull::dangling(),
                prev: NonNull::dangling(),
            };
        }
        free
    } else {
        unsafe {
            NonNull::new_unchecked(Box::into_raw(Box::new(Node {
                entry: MaybeUninit::uninit(),
                links: Links {
                    value: ValueLinks {
                        next: NonNull::dangling(),
                        prev: NonNull::dangling(),
                    },
                },
            })))
        }
    }
}
#[inline]
unsafe fn drop_value_nodes<K, V>(mut guard: NonNull<Node<K, V>>) {
    let cur = unsafe { guard.as_ref().links.value.prev };
    unsafe {
        guard.as_mut().links.value = ValueLinks {
            prev: guard,
            next: guard,
        };
    }
    struct Remainder<K, V> {
        cur: NonNull<Node<K, V>>,
        guard: NonNull<Node<K, V>>,
    }
    impl<K, V> Drop for Remainder<K, V> {
        fn drop(&mut self) {
            while self.cur != self.guard {
                unsafe {
                    let prev = self.cur.as_ref().links.value.prev;
                    let _ = self.cur.as_mut().take_entry();
                    let _ = Box::from_raw(self.cur.as_ptr());
                    self.cur = prev;
                }
            }
        }
    }
    let mut rem = Remainder { cur, guard };
    while rem.cur != guard {
        let prev = unsafe { rem.cur.as_ref().links.value.prev };
        let entry = unsafe { rem.cur.as_mut().take_entry() };
        let _ = unsafe { Box::from_raw(rem.cur.as_ptr()) };
        rem.cur = prev;
        drop(entry);
    }
}
#[inline]
unsafe fn drop_free_nodes<K, V>(mut free: Option<NonNull<Node<K, V>>>) {
    while let Some(some_free) = free {
        let next_free = unsafe { some_free.as_ref().links.free.next };
        let _ = unsafe { Box::from_raw(some_free.as_ptr()) };
        free = next_free;
    }
}
#[inline]
unsafe fn remove_node<K, V>(
    free_list: &mut Option<NonNull<Node<K, V>>>,
    mut node: NonNull<Node<K, V>>,
) -> (K, V) {
    unsafe {
        detach_node(node);
        push_free(free_list, node);
        node.as_mut().take_entry()
    }
}
#[inline]
unsafe fn hash_node<S, K, V>(s: &S, node: NonNull<Node<K, V>>) -> u64
where
    S: BuildHasher,
    K: Hash,
{
    hash_key(s, unsafe { node.as_ref().key_ref() })
}
#[inline]
fn hash_key<S, Q>(s: &S, k: &Q) -> u64
where
    S: BuildHasher,
    Q: Hash + ?Sized,
{
    s.hash_one(k)
}
