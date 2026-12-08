use crate::features::client_identity::{DISCOVERY_UUID, DISCOVERY_UUID_MASK};
use crate::infrastructure::protocols::ble::{
    CCC_DESCRIPTOR_UUID, Channel, HTTP_CHAR_UUID, NEARBY_CHAR_UUID, PSM_CHAR_UUID,
};

pub fn kotlin_uuids_source() -> String {
    format!(
        r#"// GENERATED from plain-rs protocols/ble UUID constants. Do not edit by hand.
// Regenerate: cargo run -p plain-rs --no-default-features --features ble --example ble_uuids
package com.ismartcoding.plain.platform.network.ble

object BleUuids {{
    const val DISCOVERY_UUID = "{DISCOVERY_UUID}"
    const val DISCOVERY_UUID_MASK = "{DISCOVERY_UUID_MASK}"
    const val PSM_CHAR_UUID = "{PSM_CHAR_UUID}"
    const val NEARBY_CHAR_UUID = "{NEARBY_CHAR_UUID}"
    const val HTTP_CHAR_UUID = "{HTTP_CHAR_UUID}"
    const val CCC_DESCRIPTOR_UUID = "{CCC_DESCRIPTOR_UUID}"
    const val NEARBY = {nearby}
    const val HTTP = {http}

    fun charUuid(channel: Int): String = when (channel) {{
        NEARBY -> NEARBY_CHAR_UUID
        HTTP -> HTTP_CHAR_UUID
        else -> throw IllegalArgumentException("Invalid BLE channel")
    }}

    fun channelName(charUuid: String): String? = when (charUuid.lowercase()) {{
        NEARBY_CHAR_UUID -> "nearby"
        HTTP_CHAR_UUID -> "http"
        else -> null
    }}
}}
"#,
        nearby = Channel::Nearby as u8,
        http = Channel::Http as u8,
    )
}

#[cfg(test)]
#[path = "../../../../../tests/plain-rs/unit/infrastructure/protocols/ble/print.rs"]
mod tests;
