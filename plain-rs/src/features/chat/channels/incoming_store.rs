use crate::features::chat::channels::messages::ChannelMember;
use crate::features::chat::channels::messages::MemberSnapshot;
use crate::features::chat::enums::PeerStatus;
use crate::features::peers::pairing::peer_store;
use crate::infrastructure::db::CHANNEL_COLS;
use crate::infrastructure::db::DChannel;
use crate::infrastructure::db::DPeer;
use crate::infrastructure::db::PEER_COLS;
use crate::infrastructure::db::now_iso;
use crate::infrastructure::db::row_to_channel;
use crate::infrastructure::db::row_to_peer;
use plain_libs::anyhow::{Result, bail};
use plain_libs::rusqlite::{Connection, OptionalExtension, params};

pub(crate) fn channel(c: &Connection, id: &str) -> Result<Option<DChannel>> {
    Ok(c.query_row(
        &format!("SELECT {CHANNEL_COLS} FROM chat_channels WHERE id=?1"),
        [id],
        row_to_channel,
    )
    .optional()?)
}
pub(crate) fn peer(c: &Connection, id: &str) -> Result<Option<DPeer>> {
    Ok(c.query_row(
        &format!("SELECT {PEER_COLS} FROM peers WHERE id=?1"),
        [id],
        row_to_peer,
    )
    .optional()?)
}
pub(crate) fn members(raw: &str) -> Result<Vec<ChannelMember>> {
    Ok(plain_libs::serde_json::from_str(raw)?)
}
pub(crate) fn ensure_peers(c: &Connection, items: &[MemberSnapshot], actor: &str) -> Result<()> {
    use plain_libs::rusqlite::{params_from_iter, types::Value};
    let ids = items.iter().map(|item| &item.peer_id).collect::<Vec<_>>();
    let existing = c.prepare(&format!("SELECT {PEER_COLS} FROM peers WHERE id IN (SELECT value FROM json_each(?))"))?
        .query_map([crate::infrastructure::db::json_param(&ids)?], row_to_peer)?
        .map(|row| row.map(|peer| (peer.id.clone(), peer))).collect::<plain_libs::rusqlite::Result<std::collections::HashMap<_,_>>>()?;
    let now = now_iso();
    let mut rows = Vec::<[Value; 10]>::new();
    for item in items {
        let signature = peer_store::signature_key(&item.signature_public_key)?;
        let encryption = peer_store::encryption_key(&item.encryption_public_key)?;
        if item.peer_id == actor { continue; }
        if let Some(peer) = existing.get(&item.peer_id) {
            peer_store::verify_identity(peer, &signature, &encryption)
                .map_err(|_| plain_libs::anyhow::anyhow!("Channel member identity changed"))?;
            if !peer.public_key.is_empty() && peer.encryption_public_key.is_some() { continue; }
        }
        let device = item.device_type.unwrap_or(crate::features::chat::enums::DeviceType::Unknown);
        rows.push([item.peer_id.clone().into(), item.name.clone().unwrap_or_default().into(), item.ip.clone().unwrap_or_default().into(),
            signature.to_vec().into(), encryption.to_vec().into(), PeerStatus::Channel.to_string().into(),
            item.port.clone().into(), device.to_string().into(), now.clone().into(), now.clone().into()]);
    }
    for batch in rows.chunks(99) {
        let values = vec!["(?,?,?,?,?,?,?,?,?,?)"; batch.len()].join(",");
        let sql = format!("INSERT INTO peers(id,name,ip,signature_public_key,encryption_public_key,status,port,device_type,created_at,updated_at)
            VALUES {values} ON CONFLICT(id) DO UPDATE SET signature_public_key=excluded.signature_public_key,encryption_public_key=excluded.encryption_public_key");
        let params = batch.iter().flatten();
        if c.execute(&sql, params_from_iter(params))? != batch.len() { bail!("Member peer insert failed"); }
    }
    Ok(())
}
pub(crate) fn save(c: &Connection, channel: &DChannel, new: bool) -> Result<()> {
    let sql = if new {
        "INSERT INTO chat_channels(id,name,owner_id,members,version,status,created_at,updated_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)"
    } else {
        "UPDATE chat_channels SET name=?2,owner_id=?3,members=?4,version=?5,status=?6,created_at=?7,updated_at=?8 WHERE id=?1"
    };
    if c.execute(
        sql,
        params![
            channel.id,
            channel.name,
            channel
                .owner_id
                .as_deref()
                .filter(|value| !value.is_empty()),
            channel.members,
            channel.version,
            channel.status,
            plain_libs::utils::dbtime::normalize(&channel.created_at)?,
            plain_libs::utils::dbtime::normalize(&channel.updated_at)?
        ],
    )? != 1
    {
        bail!("Channel receive write failed");
    }
    Ok(())
}
