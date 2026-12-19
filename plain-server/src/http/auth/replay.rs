use plain_rs::infrastructure::db::Db;

pub(crate) fn admit<'a>(db: &Db, client: &str, plain: &'a str) -> Result<&'a str, ()> {
    admit_at(
        db,
        client,
        plain,
        plain_libs::utils::dbtime::try_now_millis(),
    )
}

fn admit_at<'a>(
    db: &Db,
    client: &str,
    plain: &'a str,
    now: std::io::Result<u64>,
) -> Result<&'a str, ()> {
    let mut parts = plain.splitn(3, '|');
    let timestamp = parts.next().ok_or(())?.parse::<i64>().map_err(|_| ())?;
    let nonce = parts.next().ok_or(())?;
    let body = parts.next().ok_or(())?;
    if !matches!(nonce.len(), 32 | 36) || plain_libs::utils::uuid::Uuid::parse_str(nonce).is_err() {
        return Err(());
    }
    db.replay()
        .admit(
            "main",
            client,
            timestamp,
            nonce.to_ascii_lowercase().as_bytes(),
            now.map_err(|_| ())? as i64,
        )
        .then_some(body)
        .ok_or(())
}

#[cfg(test)]
#[path = "../../../../tests/plain-server/unit/http/auth/replay.rs"]
mod tests;
