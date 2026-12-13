use crate::infrastructure::db::DChannel;
use crate::infrastructure::db::Db;
use crate::infrastructure::db::repositories::channel::CHANNEL_COLS;
use crate::infrastructure::db::repositories::channel::row_to_channel;
use crate::infrastructure::db::repositories::chat_store::SaveMode;
use crate::infrastructure::db::repositories::chat_store::validate;
use plain_libs::anyhow::{Result, bail};
use plain_libs::rusqlite::{OptionalExtension, params};
pub fn get(db: &Db, id: &str) -> Result<Option<DChannel>> {
    Ok(db.with_conn(|c| {
        c.query_row(
            &format!("SELECT {CHANNEL_COLS} FROM chat_channels WHERE id=?1"),
            [id],
            row_to_channel,
        )
        .optional()
    })?)
}
pub fn all(db: &Db) -> Result<Vec<DChannel>> {
    Ok(db.with_conn(|c| {
        let mut s = c.prepare(&format!(
            "SELECT {CHANNEL_COLS} FROM chat_channels ORDER BY created_at,id"
        ))?;
        s.query_map([], row_to_channel)?
            .collect::<plain_libs::rusqlite::Result<Vec<_>>>()
    })?)
}
pub fn save(db: &Db, rows: &[DChannel], mode: SaveMode) -> Result<()> {
    for row in rows {
        validate(&row.id, &row.created_at, &row.updated_at)?;
        plain_libs::serde_json::from_str::<Vec<crate::features::chat::channels::messages::ChannelMember>>(
            &row.members,
        )?;
        if row.version < 0 {
            bail!("negative channel version");
        }
    }
    super::save_rows(db,rows,mode,"chat_channels",["id","name","owner_id","members","version","status","created_at","updated_at"],"channels record missing",|row|Ok([
        row.id.clone().into(),
        row.name.clone().into(),
        row.owner_id.as_deref().filter(|value|!value.is_empty()).map(str::to_owned).into(),
        row.members.clone().into(),
        row.version.clone().into(),
        row.status.to_string().into(),
        plain_libs::utils::dbtime::normalize(&row.created_at)?.into(),
        plain_libs::utils::dbtime::normalize(&row.updated_at)?.into()
    ]))
}
pub fn delete(db: &Db, ids: &[String]) -> Result<usize> {
    db.with_conn(|c| -> Result<usize> {
        let tx = c.unchecked_transaction()?;
        let ids = crate::infrastructure::db::json_param(ids)?;
        let n = tx.execute("DELETE FROM chat_channels WHERE id IN (SELECT value FROM json_each(?))",[ids])?;
        tx.commit()?;
        Ok(n)
    })
}
pub fn patch(db: &Db, before: &DChannel, after: &DChannel) -> Result<DChannel> {
    if before.id != after.id {
        bail!("channel patch identity mismatch");
    }
    validate(&after.id, &after.created_at, &after.updated_at)?;
    plain_libs::serde_json::from_str::<Vec<crate::features::chat::channels::messages::ChannelMember>>(
        &after.members,
    )?;
    if after.version < before.version {
        bail!("channel version moved backwards");
    }
    db.with_conn(|c| -> Result<DChannel> {
        let tx=c.unchecked_transaction()?;
        if tx.execute("UPDATE chat_channels SET name=?2,owner_id=?3,members=?4,version=?5,status=?6,updated_at=?7 WHERE id=?1 AND version=?8 AND updated_at=?9",params![after.id,after.name,after.owner_id.as_deref().filter(|value|!value.is_empty()),after.members,after.version,after.status,plain_libs::utils::dbtime::normalize(&after.updated_at)?,before.version,plain_libs::utils::dbtime::normalize(&before.updated_at)?])?!=1 { bail!("channel changed during mutation"); }
        let row=tx.query_row(&format!("SELECT {CHANNEL_COLS} FROM chat_channels WHERE id=?1"),[&after.id],row_to_channel)?;
        tx.commit()?;
        Ok(row)
    })
}
