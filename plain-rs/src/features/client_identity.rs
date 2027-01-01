use plain_libs::utils::uuid::Uuid;

pub const DISCOVERY_UUID: &str = "706c6169-0000-8000-8000-000000000000";
pub const DISCOVERY_UUID_MASK: &str = "ffffffff-0000-f000-c000-000000000000";

pub(crate) const MIGRATED_ID_BASE: u128 = 0x706c6169_0001_8000_8000_000000000000;
pub(crate) const MIGRATED_ID_MASK: u128 = !((1u128 << 64) | ((1u128 << 62) - 1));

pub fn generate() -> String {
    generate_with(Uuid::new_v4)
}

fn generate_with(mut random: impl FnMut() -> Uuid) -> String {
    loop {
        let mut bytes = *random().as_bytes();
        bytes[..4].copy_from_slice(b"plai");
        bytes[6] = (bytes[6] & 0x0f) | 0x80;
        let id = Uuid::from_bytes(bytes);
        if id.as_u128() & MIGRATED_ID_MASK != MIGRATED_ID_BASE {
            return id.into_string();
        }
    }
}

pub fn is_valid(value: &str) -> bool {
    value.len() == 36 && Uuid::parse_str(value).is_ok_and(|id| id.into_string() == value)
}

pub fn parse(value: &str) -> Option<Uuid> {
    let uuid = Uuid::parse_str(value).ok()?;
    let bytes = uuid.as_bytes();
    (bytes[..4] == *b"plai" && bytes[6] >> 4 == 8 && bytes[8] & 0xc0 == 0x80).then_some(uuid)
}

#[cfg(test)]
#[path = "../../../tests/plain-rs/unit/features/client_identity.rs"]
mod tests;
