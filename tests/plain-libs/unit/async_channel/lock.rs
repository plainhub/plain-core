use super::Lock;
#[test]
fn smoke() {
    let a = Lock::new(1);
    let mut a1 = a.try_lock().unwrap();
    assert!(a.try_lock().is_none());
    assert_eq!(*a1, 1);
    *a1 = 2;
    drop(a1);
    assert_eq!(*a.try_lock().unwrap(), 2);
    assert_eq!(*a.try_lock().unwrap(), 2);
}

#[test]
fn contention_across_threads_leaves_the_guard_owner_in_control() {
    let lock = Lock::new(0);
    let mut guard = lock.try_lock().unwrap();
    std::thread::scope(|scope| {
        scope.spawn(|| assert!(lock.try_lock().is_none()));
    });
    *guard = 42;
    drop(guard);
    assert_eq!(*lock.try_lock().unwrap(), 42);
}
