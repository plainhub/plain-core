use super::*;
#[test]
fn contention_drop_and_mutation_preserve_exclusion() {
    let lock = TryLock::new(1);
    let mut guard = lock.try_lock().unwrap();
    assert!(lock.try_lock().is_none());
    *guard = 7;
    drop(guard);
    assert_eq!(*lock.try_lock().unwrap(), 7);
}

#[test]
fn explicit_ordering_preserves_exclusion_and_rejects_invalid_pairs() {
    use Ordering::{Acquire, Relaxed, Release, SeqCst};
    for (acquire, release) in [(Relaxed, Release), (Acquire, Relaxed)] {
        assert!(
            std::panic::catch_unwind(|| {
                let lock = TryLock::new(0);
                drop(lock.try_lock_explicit(acquire, release));
            })
            .is_err()
        );
    }
    let lock = TryLock::new(0);
    let mut guard = lock.try_lock_explicit(SeqCst, SeqCst).unwrap();
    assert!(lock.try_lock().is_none());
    *guard = 42;
    drop(guard);
    assert_eq!(*lock.try_lock().unwrap(), 42);
}
