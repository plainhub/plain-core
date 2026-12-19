use super::*;
use crate::infrastructure::db::Db;
fn fixture() -> (plain_libs::temporary::TempDir, Db) {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let db = Db::open(&dir.path().join("db.sqlite")).unwrap();
    (dir, db)
}
#[test]
fn independent_connections_claim_a_request_only_once() {
    let (dir, first) = fixture();
    let second = Db::open(&dir.path().join("db.sqlite")).unwrap();
    let barrier = std::sync::Arc::new(std::sync::Barrier::new(8));
    let workers = (0..8)
        .map(|index| {
            let db = if index % 2 == 0 {
                first.clone()
            } else {
                second.clone()
            };
            let barrier = barrier.clone();
            std::thread::spawn(move || {
                barrier.wait();
                db.replay().admit("main", "a", 100000, b"nonce", 100000)
            })
        })
        .collect::<Vec<_>>();
    assert_eq!(
        workers
            .into_iter()
            .map(|w| w.join().unwrap())
            .filter(|accepted| *accepted)
            .count(),
        1
    );
}

#[test]
fn inclusive_boundaries_and_rollback_do_not_revive_expired_requests() {
    let cache = ReplayCache::default();
    let admit = |time, now| cache.admit("main", "a", time, b"nonce", now);
    assert!(admit(160000, 100000));
    assert!(!admit(160001, 100000));
    assert!(admit(220000, 220000));
    assert!(!admit(160000, 220000));
    assert_eq!(cache.0.lock().unwrap().entries.len(), 2);
    assert!(admit(220001, 220001));
    assert_eq!(cache.0.lock().unwrap().entries.len(), 2);
    assert!(!admit(160000, 160000));
    assert!(admit(220002, 220000));
}

#[test]
fn read_only_database_does_not_prevent_replay_checks() {
    let (_dir, db) = fixture();
    db.with_conn(|c| c.execute_batch("PRAGMA query_only=ON;"))
        .unwrap();
    assert!(db.replay().admit("main", "a", 100000, b"nonce", 100000));
    assert!(!db.replay().admit("main", "a", 100000, b"nonce", 100000));
}
