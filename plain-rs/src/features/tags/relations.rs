use crate::features::enums::DataType;
use crate::infrastructure::db::Db;
use crate::infrastructure::db::tag;
use crate::infrastructure::error::DomainError;
use crate::infrastructure::error::DomainResult;

pub fn update_relations(
    db: &Db,
    kind: DataType,
    keys: &[String],
    add: &[String],
    remove: &[String],
) -> DomainResult<()> {
    if keys.iter().any(|key| key.trim().is_empty()) {
        return Err(DomainError::Other("empty tag key".into()));
    }
    db.with_conn(|conn| {
        let tx = conn.unchecked_transaction()?;
        use crate::infrastructure::db::json_param;
        use plain_libs::rusqlite::params;
        let adding = json_param(add)?;
        let valid: i64 = tx.query_row("SELECT count(*) FROM tags WHERE type=?1 AND id IN
            (SELECT value FROM json_each(?2) UNION ALL SELECT value FROM json_each(?3))",
            params![kind,adding,json_param(remove)?],|r|r.get(0))?;
        if valid as usize != add.iter().chain(remove).collect::<std::collections::HashSet<_>>().len() {
            return Err(DomainError::Other("tag type mismatch".into()));
        }
        if !add.is_empty() {
            tx.execute("INSERT INTO tag_relations(tag_id,target_key,created_at)
                SELECT t.value,k.value,?3 FROM json_each(?1) t CROSS JOIN json_each(?2) k WHERE true
                ON CONFLICT(tag_id,target_key) DO NOTHING",
                params![adding,json_param(keys)?,plain_libs::utils::dbtime::now_iso_millis()])?;
        }
        tag::io::remove_relations(&tx, keys, remove)?;
        tx.commit()?;
        Ok(())
    })
}

#[cfg(test)]
#[path = "../../../../tests/plain-rs/unit/features/tags/relations.rs"]
mod tests;
