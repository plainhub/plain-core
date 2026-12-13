pub mod channels;
pub mod messages;
pub mod nearby;
pub mod peers;
use plain_libs::anyhow::{Result, bail};
use serde::Deserialize;
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SaveMode {
    Insert,
    Update,
    Upsert,
}
fn validate(id: &str, created: &str, updated: &str) -> Result<()> {
    if id.trim().is_empty() {
        bail!("record id required");
    }
    plain_libs::chrono::DateTime::parse_from_rfc3339(created)?;
    plain_libs::chrono::DateTime::parse_from_rfc3339(updated)?;
    Ok(())
}

#[cfg(test)]
#[path = "../../../../../tests/plain-rs/unit/infrastructure/db/repositories/chat_store.rs"]
mod tests;

fn save_rows<T, const N: usize>(
    db: &super::super::Db, rows: &[T], mode: SaveMode, table: &str, columns: [&str; N], missing: &str,
    values: impl Fn(&T) -> Result<[plain_libs::rusqlite::types::Value; N]>,
) -> Result<()> {
    let names = columns.join(",");
    let tuple = format!("({})", vec!["?";N].join(","));
    let updates = columns.iter().skip(1).filter(|&&name| name!="manage_token" && (name!="created_at" || matches!(mode,SaveMode::Update)))
        .map(|name|format!("{name}=excluded.{name}")).collect::<Vec<_>>().join(",");
    db.with_conn(|c| {
        let tx = c.unchecked_transaction()?;
        for chunk in rows.chunks(999/N) {
            let mut input = chunk.iter().map(&values).collect::<Result<Vec<_>>>()?;
            if matches!(mode,SaveMode::Update) {
                let mut seen = std::collections::HashSet::new();
                input.reverse();
                input.retain(|row|seen.insert(match &row[0] { plain_libs::rusqlite::types::Value::Text(id)=>id.clone(), _=>unreachable!() }));
            }
            let placeholders = vec![tuple.as_str();input.len()].join(",");
            let sql = match mode {
                SaveMode::Insert => format!("INSERT INTO {table}({names}) VALUES {placeholders}"),
                SaveMode::Update => format!("WITH excluded({names}) AS (VALUES {placeholders}) UPDATE {table} SET {updates} FROM excluded WHERE {table}.id=excluded.id"),
                SaveMode::Upsert => format!("INSERT INTO {table}({names}) VALUES {placeholders} ON CONFLICT(id) DO UPDATE SET {updates}"),
            };
            let changed = tx.execute(&sql,plain_libs::rusqlite::params_from_iter(input.iter().flatten()))?;
            if changed != input.len() { bail!("{missing}"); }
        }
        tx.commit()?;
        Ok(())
    })
}
