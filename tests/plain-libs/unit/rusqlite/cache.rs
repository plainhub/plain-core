use super::*;
#[test]
fn cache_recency_and_checked_out_duplicates() {
    let c = Connection::open_in_memory().unwrap();
    let keys = || {
        c.cache
            .0
            .borrow()
            .iter()
            .map(|(k, _)| k.to_string())
            .collect::<Vec<_>>()
    };
    for i in 0..16 {
        drop(c.prepare_cached(&format!("SELECT {i}")).unwrap());
    }
    let one = c.prepare_cached(" SELECT 0  ").unwrap();
    assert_eq!(keys().len(), 15);
    let duplicate = c.prepare_cached("SELECT 0").unwrap();
    drop(one);
    drop(c.prepare_cached("SELECT 16").unwrap());
    drop(duplicate);
    let mut expected = (2..=16).map(|i| format!("SELECT {i}")).collect::<Vec<_>>();
    expected.push("SELECT 0".into());
    assert_eq!(keys(), expected);
    assert!(c.prepare_cached("SELECT WHERE").is_err());
    assert_eq!(keys(), expected);
    c.prepare_cached("SELECT 0").unwrap().discard();
    assert_eq!(keys().len(), 15);
    c.flush_prepared_statement_cache();
    assert!(keys().is_empty());
}
#[test]
fn cached_bindings_are_removed_on_return() {
    let c = Connection::open_in_memory().unwrap();
    let sql = "SELECT ?1";
    let mut stmt = c.prepare_cached(sql).unwrap();
    let value: i64 = stmt.query_row([42], |r| r.get(0)).unwrap();
    assert_eq!(value, 42);
    drop(stmt);
    let mut second = c.prepare_cached(sql).unwrap();
    let mut rows = second.raw_query();
    let value: Option<i64> = rows.next().unwrap().unwrap().get(0).unwrap();
    assert_eq!(value, None);
}
