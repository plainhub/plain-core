use plain_libs::utils::uuid::Uuid;

const MAX_MILLIS: u64 = (1 << 48) - 1;

pub fn generate() -> String {
    from_unix_millis(plain_libs::utils::dbtime::now_millis_or_zero().min(MAX_MILLIS)).to_string()
}

#[cfg(feature = "chat")]
pub(crate) fn request_id() -> Result<String, &'static str> {
    let millis = plain_libs::utils::dbtime::try_now_millis().map_err(|_| "Invalid system time")?;
    if millis > MAX_MILLIS {
        return Err("Invalid system time");
    }
    Ok(from_unix_millis(millis).to_string())
}

pub fn parse(value: &str) -> Option<Uuid> {
    if value.len() != 36 {
        return None;
    }
    let id = Uuid::parse_str(value).ok()?;
    let bytes = id.as_bytes();
    (bytes[6] >> 4 == 7 && bytes[8] & 0xc0 == 0x80).then_some(id)
}

fn from_unix_millis(millis: u64) -> Uuid {
    let mut bytes = *Uuid::new_v4().as_bytes();
    bytes[..6].copy_from_slice(&millis.to_be_bytes()[2..]);
    bytes[6] = (bytes[6] & 0x0f) | 0x70;
    Uuid::from_bytes(bytes)
}

#[cfg(test)]
#[path = "../../../tests/plain-rs/unit/features/record_id.rs"]
mod tests;
