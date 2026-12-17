use super::*;
#[test]
fn rejects_duplicate_stale_overflow_and_invalid_nonce_formats() {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let path = dir.path().join("replay.sqlite");
    let db = Db::open(&path).unwrap();
    let wrap = |timestamp: i64, nonce: &str| format!("{timestamp}|{nonce}|{{\"query\":\"a|b\"}}");
    let valid = "00112233445566778899aabbccddeeff";
    assert_eq!(
        admit_at(&db, "a", &wrap(100000, valid), Ok(100000)).unwrap(),
        "{\"query\":\"a|b\"}"
    );
    assert!(admit_at(&db, "a", &wrap(100000, &valid.to_uppercase()), Ok(100000)).is_err());
    assert!(admit_at(&db, "b", &wrap(100000, valid), Ok(100000)).is_ok());
    for nonce in [
        "",
        "nonce",
        "00112233445566778899aabbccddeeff0011223344556677",
        "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff",
        "{00112233-4455-4677-8899-aabbccddeeff}",
        "urn:uuid:00112233-4455-4677-8899-aabbccddeeff",
        "g0112233445566778899aabbccddeeff",
        "00112233-4455-6677-8899-aabbccddeefff",
    ] {
        assert!(admit_at(&db, "a", &wrap(100000, nonce), Ok(100000)).is_err());
    }
    assert!(
        admit_at(
            &db,
            "a",
            &wrap(100000, "00112233-4455-4677-8899-aabbccddeeff"),
            Ok(100000)
        )
        .is_ok()
    );
    assert!(admit_at(&db, "a", &wrap(i64::MIN, valid), Ok(100000)).is_err());
    assert!(
        admit_at(
            &db,
            "a",
            &format!("99999999999999999999|{valid}|{{}}"),
            Ok(100000)
        )
        .is_err()
    );
    assert!(admit_at(&db, "a", &wrap(39999, valid), Ok(100000)).is_err());
    assert!(admit_at(&db, "a", &wrap(40000, valid), Ok(100000)).is_ok());
    assert!(admit_at(&db, "a", "{}", Ok(100000)).is_err());
    drop(db);
    let db = Db::open(&path).unwrap();
    assert!(admit_at(&db, "a", &wrap(100000, valid), Ok(100000)).is_err());
}

#[test]
fn unavailable_clock_rejects_without_consuming_the_nonce() {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let db = Db::open(&dir.path().join("replay.sqlite")).unwrap();
    let plain = "0|00112233445566778899aabbccddeeff|body";
    let unavailable = Err(std::io::Error::other("no clock"));
    assert!(admit_at(&db, "a", plain, unavailable).is_err());
    assert_eq!(admit_at(&db, "a", plain, Ok(0)), Ok("body"));
    assert!(admit_at(&db, "a", plain, Ok(0)).is_err());
}
