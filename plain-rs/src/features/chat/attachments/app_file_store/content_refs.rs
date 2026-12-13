use plain_libs::anyhow::{Result, bail};
use plain_libs::rusqlite::{Transaction, params};
use plain_libs::serde_json::Value;
use crate::infrastructure::db::json_param;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};
const USED_REFS: &str = "SELECT (CASE WHEN instr(substr(j.atom,5),'.')=0 THEN substr(j.atom,5) ELSE substr(j.atom,5,instr(substr(j.atom,5),'.')-1) END) AS file_key,count(*) FROM chats c,json_tree(c.content) j WHERE j.type='text' AND json_extract(c.content,'$.type')='MESSAGE' AND ((j.key='uri' AND j.path GLOB '$.value.items[[]*].attachment') OR (j.key='image' AND j.path GLOB '$.value.linkPreviews[[]*]')) AND substr(j.atom,1,4)='fid:' AND file_key IN (SELECT key FROM json_each(?1)) GROUP BY file_key";
fn references(tx: &Transaction<'_>, ids: &BTreeMap<String,i64>) -> Result<BTreeMap<String,(i64,i64)>> {
    let keys = json_param(ids)?;
    let mut counts = tx.prepare("SELECT id,ref_count FROM app_files WHERE id IN (SELECT key FROM json_each(?))")?
        .query_map([&keys], |r| Ok((r.get::<_,String>(0)?,(r.get::<_,i64>(1)?,0))))?
        .collect::<plain_libs::rusqlite::Result<BTreeMap<_,_>>>()?;
    for row in tx.prepare(USED_REFS)?.query_map([keys],|r|Ok((r.get::<_,String>(0)?,r.get::<_,i64>(1)?)))? {
        let (id, used) = row?;
        if let Some(pair) = counts.get_mut(&id) { pair.1 = used; }
    }
    Ok(counts)
}
pub fn collect(content: &Value) -> BTreeMap<String, i64> {
    let mut refs = BTreeMap::new();
    if content["type"] != "MESSAGE" {
        return refs;
    }
    let value = &content["value"];
    let attachments = value["items"].as_array().into_iter().flatten()
        .filter_map(|item| item["attachment"]["uri"].as_str());
    let previews = value["linkPreviews"].as_array().into_iter().flatten()
        .filter_map(|preview| preview["image"].as_str());
    for uri in attachments.chain(previews) {
        if let Some(suffix) = uri.strip_prefix("fid:") {
            let id = suffix.split('.').next().unwrap_or_default();
            if !id.is_empty() {
                *refs.entry(id.into()).or_default() += 1;
            }
        }
    }
    refs
}
pub fn claim(tx: &Transaction<'_>, additions: BTreeMap<String, i64>) -> Result<()> {
    if additions.is_empty() { return Ok(()); }
    let counts = references(tx,&additions)?;
    let mut updates = BTreeMap::new();
    for (id, count) in additions {
        let &(refs,used) = counts.get(&id).ok_or_else(|| plain_libs::anyhow::anyhow!("Unknown app file reference"))?;
        let reserved = refs
            .checked_sub(used)
            .filter(|n| *n >= 0)
            .ok_or_else(|| plain_libs::anyhow::anyhow!("App file reference accounting failed"))?;
        let extra = count.saturating_sub(reserved).max(0);
        let next = refs
            .checked_add(extra)
            .filter(|n| *n <= i64::from(i32::MAX))
            .ok_or_else(|| plain_libs::anyhow::anyhow!("App file reference count overflow"))?;
        if extra > 0 { updates.insert(id,next); }
    }
    if !updates.is_empty() {
        tx.execute("UPDATE app_files SET ref_count=j.value,updated_at=?2 FROM json_each(?1) j WHERE app_files.id=j.key",
            params![json_param(&updates)?,crate::infrastructure::db::now_iso()])?;
    }
    Ok(())
}
pub fn release(
    tx: &Transaction<'_>,
    directory: &Path,
    releases: BTreeMap<String, i64>,
    staged: &mut Vec<(PathBuf, PathBuf)>,
) -> Result<()> {
    if releases.is_empty() { return Ok(()); }
    let changes = json_param(&releases)?;
    let mut removed = Vec::new();
    {
        let mut stmt = tx.prepare("SELECT app_files.id,real_path FROM json_each(?) j JOIN app_files ON app_files.id=j.key WHERE ref_count<=j.value ORDER BY j.key")?;
        for row in stmt.query_map([&changes],|r| Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?)))? {
            let (id,relative) = row?;
            removed.push(id);
            let path = crate::features::chat::attachments::app_file_store::owned_path(
                directory, &relative,
            )?;
            match fs::symlink_metadata(&path) {
                Ok(metadata) => {
                    if !metadata.is_file() {
                        bail!("attachment is not a regular file");
                    }
                    let quarantine = path
                        .with_file_name(format!(".release-{}", plain_libs::utils::uuid::Uuid::new_v4().into_string()));
                    fs::rename(&path, &quarantine)?;
                    staged.push((path, quarantine));
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(error.into()),
            }
        }
    }
    tx.execute("DELETE FROM app_files WHERE id IN (SELECT value FROM json_each(?))",[json_param(&removed)?])?;
    tx.execute("UPDATE app_files SET ref_count=ref_count-j.value,updated_at=?2 FROM json_each(?1) j WHERE app_files.id=j.key",
        params![changes,crate::infrastructure::db::now_iso()])?;
    Ok(())
}
pub fn finish<T>(result: Result<T>, staged: Vec<(PathBuf, PathBuf)>) -> Result<T> {
    match result {
        Ok(value) => {
            let mut failures = Vec::new();
            for (_, quarantine) in staged {
                if let Err(error) = fs::remove_file(&quarantine) {
                    failures.push(format!("{}: {error}", quarantine.display()));
                }
            }
            if !failures.is_empty() {
                bail!("attachment cleanup failed: {}", failures.join("; "));
            }
            Ok(value)
        }
        Err(error) => {
            let mut failures = Vec::new();
            for (path, quarantine) in staged.into_iter().rev() {
                if let Err(restore) = fs::rename(&quarantine, &path) {
                    failures.push(format!("{}: {restore}", path.display()));
                }
            }
            if !failures.is_empty() {
                bail!(
                    "{error}; attachment restore failed: {}",
                    failures.join("; ")
                );
            }
            Err(error)
        }
    }
}

pub fn release_unbound(
    db: &crate::infrastructure::db::Db,
    directory: &Path,
    imports: BTreeMap<String, i64>,
) -> Result<()> {
    if imports.is_empty() { return Ok(()); }
    let _files = db.app_files_lock()?;
    let mut staged = vec![];
    let result=db.with_conn(|c| -> Result<()> {
        let tx=c.unchecked_transaction()?;
        let mut releases=BTreeMap::new();
        let counts = references(&tx,&imports)?;
        for (id,count) in imports {
            let Some(&(refs,used))=counts.get(&id) else {continue};
            let count=count.min(refs.saturating_sub(used)).max(0);
            if count>0 { releases.insert(id,count); }
        }
        release(&tx,directory,releases,&mut staged)?;
        tx.commit()?; Ok(())
    });
    finish(result, staged)
}
