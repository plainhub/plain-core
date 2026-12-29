use super::*;
#[test]
fn cached_statements_borrow_text_blobs_and_rollback_failed_transactions() {
    let mut connection = Connection::open_in_memory().unwrap();
    connection
        .execute_batch(
            "CREATE TABLE values_test(id INTEGER PRIMARY KEY, text_value TEXT, blob_value BLOB)",
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO values_test VALUES (?1,?2,?3)",
            params![1, "sample", &[1_u8, 2, 3]],
        )
        .unwrap();
    let mut statement = connection
        .prepare_cached("SELECT text_value,blob_value FROM values_test")
        .unwrap();
    let mut rows = statement.query([]).unwrap();
    let row = rows.next().unwrap().unwrap();
    assert_eq!(row.get_ref(0).unwrap().as_str().unwrap(), "sample");
    assert_eq!(row.get_ref(1).unwrap().as_blob().unwrap(), &[1, 2, 3]);
    drop(rows);
    drop(statement);
    {
        let transaction = connection.transaction().unwrap();
        transaction
            .execute("INSERT INTO values_test VALUES (2,'rollback',NULL)", [])
            .unwrap();
        assert!(
            transaction
                .execute("INSERT INTO values_test VALUES (1,'duplicate',NULL)", [])
                .is_err()
        );
    }
    assert_eq!(
        connection
            .query_row("SELECT count(*) FROM values_test", [], |row| row
                .get::<_, i64>(0))
            .unwrap(),
        1
    );
}

#[test]
fn query_map_reports_conversion_errors_without_skipping_later_rows() {
    let connection = Connection::open_in_memory().unwrap();
    connection
        .execute_batch("CREATE TABLE items(value); INSERT INTO items VALUES (1), ('text'), (3);")
        .unwrap();
    let mut stmt = connection
        .prepare("SELECT value FROM items ORDER BY rowid")
        .unwrap();
    let mut rows = stmt.query_map([], |row| row.get::<_, i64>(0)).unwrap();
    assert_eq!(rows.next().unwrap().unwrap(), 1);
    assert!(matches!(
        rows.next(),
        Some(Err(Error::InvalidColumnType(..)))
    ));
    assert_eq!(rows.next().unwrap().unwrap(), 3);
    assert!(rows.next().is_none());
}

#[test]
fn sqlite_hooks_keep_callback_arguments_and_transaction_effects() {
    use hooks::{Action, AuthContext, Authorization};
    use std::sync::mpsc::channel;
    let mut db = Connection::open_in_memory().unwrap();
    db.execute_batch("CREATE TABLE items(id INTEGER PRIMARY KEY)")
        .unwrap();
    let (updates, rows) = channel();
    db.update_hook(Some(move |op: Action, db: &str, table: &str, id: i64| {
        updates
            .send((op, db.to_owned(), table.to_owned(), id))
            .unwrap();
    }))
    .unwrap();
    let (commit, commits) = channel();
    db.commit_hook(Some(move || {
        commit.send(()).unwrap();
        false
    }))
    .unwrap();
    let (rollback, rollbacks) = channel();
    db.rollback_hook(Some(move || rollback.send(()).unwrap()))
        .unwrap();
    db.execute_batch(
        "INSERT INTO items VALUES (1); BEGIN; DELETE FROM items WHERE id = 1; ROLLBACK;",
    )
    .unwrap();
    assert_eq!(commits.try_iter().count(), 1);
    assert_eq!(rollbacks.try_iter().count(), 1);
    assert_eq!(
        rows.try_iter().collect::<Vec<_>>(),
        [
            (Action::SQLITE_INSERT, "main".into(), "items".into(), 1),
            (Action::SQLITE_DELETE, "main".into(), "items".into(), 1),
        ]
    );
    db.authorizer(Some(|_: AuthContext<'_>| Authorization::Deny))
        .unwrap();
    assert!(db.prepare("SELECT id FROM items").is_err());
    db.authorizer(None::<fn(AuthContext<'_>) -> Authorization>)
        .unwrap();
    db.progress_handler(1, Some(|| true)).unwrap();
    assert!(db.execute_batch("SELECT id FROM items").is_err());
    db.progress_handler(0, None::<fn() -> bool>).unwrap();
    let mut stmt = db.prepare("SELECT id FROM items WHERE id = ?1").unwrap();
    assert_eq!(stmt.query_row([1], |r| r.get::<_, i64>(0)).unwrap(), 1);
    assert_eq!(
        stmt.expanded_sql().as_deref(),
        Some("SELECT id FROM items WHERE id = 1")
    );
    assert!(stmt.get_status(StatementStatus::VmStep) > 0);
}

#[test]
fn moving_a_connection_preserves_its_cached_statement_and_data() {
    let db = Connection::open_in_memory().unwrap();
    db.execute_batch("CREATE TABLE items (id INTEGER); INSERT INTO items VALUES (7)")
        .unwrap();
    let sql = "SELECT id FROM items";
    let mut statement = db.prepare_cached(sql).unwrap();
    assert_eq!(
        statement.query_row([], |row| row.get::<_, i64>(0)).unwrap(),
        7
    );
    drop(statement);
    std::thread::spawn(move || {
        let mut cached = db.prepare_cached(sql).unwrap();
        assert_eq!(cached.get_status(StatementStatus::Run), 1);
        assert_eq!(cached.query_row([], |row| row.get::<_, i64>(0)).unwrap(), 7);
    })
    .join()
    .unwrap();
}

#[test]
fn prepare_and_step_errors_preserve_statement_reuse_and_pragma_validation() {
    let db = Connection::open_in_memory().unwrap();
    assert!(db.prepare("SELECT FROM").is_err());
    let mut stmt = db.prepare("SELECT ?1").unwrap();
    assert!(matches!(
        stmt.execute([7]),
        Err(Error::ExecuteReturnedResults)
    ));
    assert_eq!(stmt.query_row([9], |row| row.get::<_, i32>(0)).unwrap(), 9);

    db.pragma_update(Some("main"), "user_version", 42).unwrap();
    assert!(db.pragma_update(None, "user_version=0; --", 0).is_err());
    let version: i32 = db
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap();
    assert_eq!(version, 42);
}
