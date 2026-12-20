use crate::runtime::Runtime as CoreRuntime;
use std::sync::atomic::Ordering;

pub(super) fn active_port(state: &CoreRuntime) -> Option<u16> {
    if *state.stop.borrow() || !state.peer_status.public_active.load(Ordering::SeqCst) {
        return None;
    }
    u16::try_from(state.http_server.snapshot().http_port)
        .ok()
        .filter(|port| *port > 0)
}

pub async fn device_name(state: &CoreRuntime) -> Result<String, String> {
    let settings = crate::features::prefs::settings::snapshot(&state.prefs)
        .map_err(|error| error.to_string())?;
    if !settings.device_name.is_empty() {
        return Ok(settings.device_name);
    }
    Ok(state.host.startup().name.clone())
}

fn http_base(ip: &str, port: u16) -> Result<String, String> {
    let ip: std::net::Ipv4Addr = ip.parse().map_err(|_| "Invalid cast address")?;
    if port == 0 {
        return Err("Active HTTP port required for casting".into());
    }
    Ok(if port == 80 {
        format!("http://{ip}")
    } else {
        format!("http://{ip}:{port}")
    })
}

pub async fn http_address(state: &CoreRuntime) -> Result<(String, String), String> {
    let port = active_port(state).ok_or("Active HTTP port required for casting")?;
    let (ip, name) = tokio::try_join!(
        crate::infrastructure::platform::network::host::ipv4(&state.host),
        device_name(state)
    )?;
    Ok((http_base(&ip, port)?, name))
}

#[cfg(test)]
#[path = "../../../../../tests/plain-rs/unit/features/services/casting/address.rs"]
mod tests;
