use crate::features::discovery::advertisement;
use crate::features::discovery::advertisement::Facts;
use crate::runtime::Runtime as CoreRuntime;
use plain_libs::anyhow::Result;
use plain_libs::serde_json::{Value, json};
pub enum Request {
    Reply {},
    Mdns {},
}
pub async fn execute(state: &CoreRuntime, request: Request) -> Result<Value> {
    let id = state
        .prefs
        .get::<String>(crate::features::prefs::pref_keys::CLIENT_ID)?
        .unwrap_or_default();
    let settings = crate::features::prefs::settings::snapshot(&state.prefs)?;
    let name = settings.device_name;
    let port = state.public_ports().await.map(|ports| ports.1).unwrap_or(0);
    let mut reply = advertisement::reply(&id, &name, port, settings.remote_access, facts(state).await?)?;
    reply.signature_public_key = crate::features::prefs::security::snapshot(&state.prefs)?.signature_public_key;
    match request {
        Request::Reply {} => Ok(plain_libs::serde_json::to_value(reply)?),
        Request::Mdns {} => Ok(plain_libs::serde_json::to_value(advertisement::mdns(
            &reply,
            &crate::features::prefs::ensure_mdns_hostname(&state.prefs),
        )?)?),
    }
}
pub fn device_type(state: &CoreRuntime) -> crate::features::chat::enums::DeviceType {
    state.host.startup().device_type
}

async fn aware_flags(state: &CoreRuntime) -> Result<(bool, bool)> {
    let supported = state.host.startup().wifi_aware_supported;
    if !supported {
        return Ok((false, false));
    }
    let sample = state
        .host
        .call("systemProperties", json!({"names":["wifiAwareRunning"]}))
        .await
        .map_err(plain_libs::anyhow::Error::msg)?;
    let running = sample["wifiAwareRunning"]
        .as_bool()
        .ok_or_else(|| plain_libs::anyhow::anyhow!("Invalid Wi-Fi Aware state reading"))?;
    Ok((true, running && crate::features::prefs::settings::snapshot(&state.prefs)?.wifi_aware_enabled))
}
async fn facts(state: &CoreRuntime) -> Result<Facts> {
    let name = state.host.startup().name.clone();
    let device_type = device_type(state);
    let version = state.host.startup().app_version.clone();
    let include_tailscale = state
        .prefs
        .get_or(crate::features::prefs::pref_keys::TAILSCALE_ENABLED, false);
    let (addresses, (aware_supported, aware_running)) = tokio::try_join!(
        async {
            crate::infrastructure::platform::network::host::lan_ipv4_addresses_with_tailscale(
                &state.host,
                include_tailscale,
            )
            .await
            .map_err(plain_libs::anyhow::Error::msg)
        },
        aware_flags(state),
    )?;
    Ok(Facts {
        name,
        device_type,
        version,
        platform: std::env::consts::OS.to_uppercase(),
        ips: addresses,
        aware_supported,
        aware_running,
    })
}

#[cfg(test)]
#[path = "../../../../../tests/plain-rs/unit/features/services/discovery/discovery_advertisement.rs"]
mod tests;
