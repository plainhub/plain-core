use super::mounted_path;
use crate::infrastructure::db::Db;
use plain_libs::serde_json::Value;

pub fn mount_id(mount: &Value) -> String {
    bookmark_id(mount)
        .or_else(|| mount["id"].as_str().filter(|id| !id.is_empty()))
        .map(str::to_owned)
        .unwrap_or_else(|| format!("path:{}", mount["path"].as_str().unwrap_or_default()))
}

fn bookmark_id(mount: &Value) -> Option<&str> {
    mount["bookmarkId"].as_str()
}

pub fn apply_aliases(db: &Db, facts: Value) -> Result<Value, String> {
    let Value::Array(mounts) = facts else {
        return Err("Invalid storage volume facts".into());
    };
    let aliases = db.volume_aliases().map_err(|error| error.to_string())?;
    let mut resolved = Vec::with_capacity(mounts.len());
    for mut mount in mounts {
        let bookmark = bookmark_id(&mount);
        let alias = if mount["driveType"] == "APP" {
            ""
        } else if let Some(id) = bookmark {
            let Some(alias) = aliases.bookmarks.get(id) else {
                continue;
            };
            alias.as_str()
        } else {
            let location = mounted_path(&mount)
                .map(crate::infrastructure::db::files::available_location)
                .transpose()
                .map_err(|error| error.to_string())?
                .flatten();
            location.and_then(|location| aliases.filesystems.get(&location.volume.identity))
                .map(String::as_str)
                .unwrap_or_default()
        };
        let display_name = if alias.is_empty() && bookmark.is_some() {
            mount["name"].as_str().unwrap_or_default()
        } else {
            alias
        };
        mount["displayName"] = Value::String(display_name.to_owned());
        mount["alias"] = Value::String(alias.to_owned());
        resolved.push(mount);
    }
    Ok(Value::Array(resolved))
}

pub fn set_alias(db: &Db, facts: &Value, id: &str, alias: &str) -> Result<(), String> {
    let mount = facts
        .as_array()
        .ok_or("Invalid storage volume facts")?
        .iter()
        .find(|mount| mount_id(mount) == id)
        .ok_or("Mount not found")?;
    if mount["driveType"] == "APP" {
        return Err("App Data cannot be renamed".into());
    }
    let bookmark = bookmark_id(mount);
    let volume_id = if let Some(id) = bookmark {
        id.to_owned()
    } else {
        let path = mounted_path(mount).ok_or("Mounted filesystem volume required")?;
        db.register_volume(path)
            .map_err(|error| error.to_string())?
            .ok_or("Filesystem volume is unavailable")?
    };
    if !db
        .set_volume_alias(&volume_id, alias, bookmark.is_some())
        .map_err(|error| error.to_string())?
    {
        return Err("Volume not found".into());
    }
    Ok(())
}

#[cfg(test)]
#[path = "../../../../../../tests/plain-rs/unit/features/services/files/mounts/aliases.rs"]
mod tests;
