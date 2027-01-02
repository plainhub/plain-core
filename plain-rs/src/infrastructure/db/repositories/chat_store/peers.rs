use crate::infrastructure::db::key_blob;
use crate::infrastructure::db::DPeer;
use crate::infrastructure::db::Db;
use crate::infrastructure::db::repositories::chat_store::SaveMode;
use crate::infrastructure::db::repositories::chat_store::validate;
use crate::infrastructure::db::repositories::peer::PEER_COLS;
use crate::infrastructure::db::repositories::peer::row_to_peer;
use plain_libs::anyhow::{Result, bail};
use plain_libs::rusqlite::{OptionalExtension, params};
pub fn update_name(
    connection: &plain_libs::rusqlite::Connection,
    id: &str,
    name: &str,
) -> plain_libs::rusqlite::Result<usize> {
    connection.execute(
        "UPDATE peers SET name=?1, updated_at=?2 WHERE id=?3",
        params![name, crate::infrastructure::db::now_iso(), id],
    )
}

pub fn update_address(db: &Db, id: &str, ip: &str, port: u16) -> Result<bool> {
    Ok(db.with_conn(|c| {
        c.execute(
            "UPDATE peers SET ip=?2, port=?3, updated_at=?4 WHERE id=?1 AND status='PAIRED'",
            params![id, ip, port, crate::infrastructure::db::now_iso()],
        )
    })? == 1)
}

pub fn get(db: &Db, id: &str) -> Result<Option<DPeer>> {
    Ok(db.with_reader(|c| {
        c.query_row(
            &format!("SELECT {PEER_COLS} FROM peers WHERE id=?1"),
            [id],
            row_to_peer,
        )
        .optional()
    })?)
}
pub fn all(db: &Db) -> Result<Vec<DPeer>> {
    Ok(db.with_reader(|c| {
        let mut s = c.prepare(&format!(
            "SELECT {PEER_COLS} FROM peers ORDER BY created_at,id"
        ))?;
        s.query_map([], row_to_peer)?
            .collect::<plain_libs::rusqlite::Result<Vec<_>>>()
    })?)
}
pub fn save(db: &Db, rows: &[DPeer], mode: SaveMode) -> Result<()> {
    for row in rows {
        validate(&row.id, &row.created_at, &row.updated_at)?;
    }
    super::save_rows(db,rows,mode,"peers",["id","name","ip","chat_token","signature_public_key","status","port","device_type","manage_token","created_at","updated_at","encryption_public_key"],"peers record missing",|row|Ok([
        row.id.clone().into(),
        row.name.clone().into(),
        row.ip.clone().into(),
        key_blob::optional(&row.key)?.map(Vec::from).into(),
        key_blob::optional(&row.public_key)?.map(Vec::from).into(),
        row.status.to_string().into(),
        row.port.clone().into(),
        row.device_type.to_string().into(),
        key_blob::optional(&row.token)?.map(Vec::from).into(),
        plain_libs::utils::dbtime::normalize(&row.created_at)?.into(),
        plain_libs::utils::dbtime::normalize(&row.updated_at)?.into(),
        row.encryption_public_key.map(Vec::from).into()
    ]))
}
pub fn delete(db: &Db, ids: &[String]) -> Result<usize> {
    db.with_conn(|c| -> Result<usize> {
        let tx = c.unchecked_transaction()?;
        let ids = crate::infrastructure::db::json_param(ids)?;
        tx.execute("DELETE FROM chat_receipts WHERE peer_id IN (SELECT value FROM json_each(?))",[&ids])?;
        let n = tx.execute("DELETE FROM peers WHERE id IN (SELECT value FROM json_each(?))",[ids])?;
        tx.commit()?;
        Ok(n)
    })
}
pub fn patch(db: &Db, before: &DPeer, after: &DPeer) -> Result<Option<DPeer>> {
    if before.id != after.id {
        bail!("peer patch identity mismatch");
    }
    validate(&after.id, &after.created_at, &after.updated_at)?;
    db.with_conn(|c|->Result<Option<DPeer>>{
 let tx=c.unchecked_transaction()?;
 tx.execute("UPDATE peers SET name=CASE WHEN ?2 THEN ?3 ELSE name END,ip=CASE WHEN ?4 THEN ?5 ELSE ip END,chat_token=CASE WHEN ?6 THEN ?7 ELSE chat_token END,signature_public_key=CASE WHEN ?8 THEN ?9 ELSE signature_public_key END,status=CASE WHEN ?10 THEN ?11 ELSE status END,port=CASE WHEN ?12 THEN ?13 ELSE port END,device_type=CASE WHEN ?14 THEN ?15 ELSE device_type END,updated_at=CASE WHEN ?16 THEN ?17 ELSE updated_at END WHERE id=?1",params![before.id,before.name!=after.name,after.name,before.ip!=after.ip,after.ip,before.key!=after.key,key_blob::optional(&after.key)?,before.public_key!=after.public_key,key_blob::optional(&after.public_key)?,before.status!=after.status,after.status,before.port!=after.port,after.port,before.device_type!=after.device_type,after.device_type,plain_libs::utils::dbtime::normalize(&before.updated_at)?!=plain_libs::utils::dbtime::normalize(&after.updated_at)?,plain_libs::utils::dbtime::normalize(&after.updated_at)?])?;
 let row=tx.query_row(&format!("SELECT {PEER_COLS} FROM peers WHERE id=?1"),[&before.id],row_to_peer).optional()?;
 tx.commit()?;Ok(row)
 })
}

pub fn unpair(db: &Db, id: &str) -> Result<bool> {
    Ok(db.with_conn(|c| {
        c.execute(
            "UPDATE peers SET status='UNPAIRED',manage_token=NULL,updated_at=?2 WHERE id=?1",
            params![id, crate::infrastructure::db::now_iso()],
        )
    })? == 1)
}

pub fn discovered(
    db: &Db,
    id: &str,
    ip: &str,
    port: u16,
    name: &str,
    device_type: crate::features::chat::enums::DeviceType,
) -> Result<Option<DPeer>> {
    db.with_conn(|c| -> Result<Option<DPeer>> {
        let tx = c.unchecked_transaction()?;
        let current = tx
            .query_row(
                &format!("SELECT {PEER_COLS} FROM peers WHERE id=?1"),
                [id],
                row_to_peer,
            )
            .optional()?;
        let Some(peer) = current else {
            return Ok(None);
        };
        if peer.status != crate::features::chat::enums::PeerStatus::Paired {
            return Ok(None);
        }
        // Keep a manually pinned Tailscale address when LAN mDNS sees the same peer.
        let keep_tailscale_address =
            crate::infrastructure::platform::network::lan::is_tailscale_host(&peer.ip)
                && !crate::infrastructure::platform::network::lan::is_tailscale_host(ip);
        let (next_ip, next_port) = if keep_tailscale_address {
            (peer.ip.as_str(), peer.port.unwrap_or(port))
        } else {
            (ip, port)
        };
        if peer.ip == next_ip
            && peer.port == Some(next_port)
            && peer.name == name
            && peer.device_type == device_type
        {
            return Ok(None);
        }
        tx.execute(
            "UPDATE peers SET ip=?2,port=?3,name=?4,device_type=?5,updated_at=?6 WHERE id=?1",
            params![
                id,
                next_ip,
                next_port,
                name,
                device_type,
                crate::infrastructure::db::now_iso()
            ],
        )?;
        let row = tx.query_row(
            &format!("SELECT {PEER_COLS} FROM peers WHERE id=?1"),
            [id],
            row_to_peer,
        )?;
        tx.commit()?;
        Ok(Some(row))
    })
}
