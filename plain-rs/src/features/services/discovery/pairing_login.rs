use crate::features::peers::pairing::security::same_public_key;
use crate::features::services::discovery::pairing_error::PairingFailure;
use crate::features::services::discovery::pairing_attempts::Resolved;
use crate::runtime::Runtime as CoreRuntime;
use futures_util::{SinkExt, StreamExt};
use plain_libs::anyhow::{Result, ensure};
use plain_libs::protocols::http_client;
use plain_libs::serde_json::{Value, json};
use plain_libs::utils::base64::base64_decode;
use plain_libs::utils::base64::base64_encode;
use sha2::{Digest, Sha256};
use std::time::Duration;

pub(super) async fn run(
    state: &CoreRuntime,
    peer_id: &str,
    target: Resolved,
    password: Option<String>,
) -> Result<()> {
    let base = target
        .url
        .as_ref()
        .ok_or_else(|| plain_libs::anyhow::anyhow!("No management address available"))?;
    let client_id = state
        .native_client_id()
        .map_err(plain_libs::anyhow::Error::msg)?;
    let saved = if target.target.device_id.is_empty() {
        None
    } else {
        crate::infrastructure::db::chat_store::peers::get(&state.db, &target.target.device_id)?
    };
    let response = state
        .lan
        .client
        .post(base.join("init")?)
        .header("c-id", &client_id)
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .map_err(|_| plain_libs::anyhow::anyhow!(PairingFailure::FailedConnect))?;
    ensure!(response.status().is_success(), PairingFailure::RemoteAccessDisabled);
    let init: Value = plain_libs::serde_json::from_slice(
        &crate::features::services::peers::peer_lan::limited(response, 8192).await?,
    )?;
    let public_key = init["signaturePublicKey"]
        .as_str()
        .filter(|k| base64_decode(k).len() == 32)
        .ok_or_else(|| plain_libs::anyhow::anyhow!(PairingFailure::SignatureVerificationFailed))?
        .to_owned();
    if let Some(saved) = saved
        .as_ref()
        .filter(|p| !p.token.is_empty() && p.is_paired() && same_public_key(&p.public_key, &public_key)
            && p.encryption_public_key.is_some())
    {
        if let Ok(metadata) = metadata(state, base, &client_id, &base64_decode(&saved.token)).await
        {
            check_identity(
                &saved.id,
                &saved.public_key,
                text(&metadata, "clientId")?,
                &public_key,
            )?;
            let _commit = state.pairing_runtime.commit.lock().unwrap();
            ensure!(
                state.pairing_runtime.attempts.contains(peer_id),
                PairingFailure::Canceled
            );
            let name = text(&metadata, "deviceName")?;
            let changed = state.db.with_conn(|connection| {
                crate::infrastructure::db::chat_store::peers::update_name(
                    connection, &saved.id, name,
                )
            })?;
            if changed > 0 {
                let _ = state
                    .events
                    .send(crate::infrastructure::events::WsEvent::broadcast(
                        crate::features::chat::events::WS_PEER_UPDATED,
                        json!({"id":saved.id}).to_string(),
                    ));
            }
            let mut peer = saved.clone();
            peer.name = name.into();
            crate::features::services::discovery::pairing_runtime::success(
                state,
                &plain_libs::serde_json::to_value(&peer)?,
                &peer.ip,
                None,
            );
            return Ok(());
        }
    }
    let password_required = init["passwordRequired"]
        .as_bool()
        .ok_or_else(|| plain_libs::anyhow::anyhow!(PairingFailure::InvalidAuthResponse))?;
    ensure!(
        !password_required || password.is_some(),
        PairingFailure::PasswordRequired
    );
    if saved.as_ref().is_some_and(|peer| {
        !peer.public_key.is_empty() && !same_public_key(&peer.public_key, &public_key)
    }) {
        let digest: [u8; 32] = Sha256::digest(base64_decode(&public_key)).into();
        let code = super::super::confirmation_channel::verification_code(&digest);
        let mut trust = state
            .pairing_runtime
            .attempts
            .request_confirmation(peer_id)?;
        super::pairing_confirmation::publish_notice(
            state,
            peer_id,
            &target.target.device_name,
            base.host_str().unwrap_or_default(),
            target.device_type,
            &code,
            true,
        );
        while !*trust.borrow_and_update() {
            trust
                .changed()
                .await
                .map_err(|_| plain_libs::anyhow::anyhow!(PairingFailure::Canceled))?;
        }
    }
    let password = if password_required {
        Some(password.ok_or_else(|| plain_libs::anyhow::anyhow!(PairingFailure::PasswordRequired))?)
    } else {
        None
    };
    let local = crate::features::services::discovery::pairing_runtime::local_device(state).await?;
    ensure!(local.port != 0, PairingFailure::ChatPairingUnavailable);
    let signing = crate::features::prefs::security::signing_keypair(&state.prefs)?;
    let encryption = crate::features::prefs::security::encryption_public_key(&state.prefs)?;
    let startup = state.host.startup();
    let request = json!({
        "appName":"PlainApp","appVersion":startup.app_version,
        "osName":startup.os_name,"osVersion":startup.os_version,
        "peer":{"deviceName":local.name,"port":local.port,"deviceType":local.device_type,"ips":local.ips,
            "signaturePublicKey":base64_encode(&signing[32..]),"encryptionPublicKey":base64_encode(&encryption)}
    });
    let mut url = base.join("auth")?;
    url.set_scheme(if base.scheme() == "https" {
        "wss"
    } else {
        "ws"
    })
    .map_err(|_| plain_libs::anyhow::anyhow!("Invalid management address"))?;
    url.query_pairs_mut().append_pair("cid", &client_id);

    let mut socket = crate::features::services::peers::status_socket::connect(url.as_str())
        .await
        .map_err(|_| plain_libs::anyhow::anyhow!(PairingFailure::FailedConnectWs))?;
    let protection = if let Some(password) = password {
        let client = plain_libs::auth::client::OpaqueLogin::start(password.into_bytes())?;
        socket
            .send(plain_libs::tokio_tungstenite::tungstenite::Message::Binary(
                client.request().into(),
            ))
            .await?;
        let reply = next_binary(&mut socket).await?;
        let result = client
            .finish(
                &reply,
                &client_id,
                &base64_decode(&public_key),
                &base64_decode(text(&init, "opaquePublicKey")?),
            )?;
        let key: [u8; 32] = result
            .api_key
            .as_slice()
            .try_into()
            .map_err(|_| plain_libs::anyhow::anyhow!("Invalid session key"))?;
        let encrypted = plain_libs::crypto::xchacha_encrypt_raw_with_aad(
            &key,
            &plain_libs::serde_json::to_vec(&request)?,
            &result.request_aad,
        )
        .ok_or_else(|| plain_libs::anyhow::anyhow!("Encryption failed"))?;
        let mut finish = result.ke3;
        finish.extend(encrypted);
        socket
            .send(plain_libs::tokio_tungstenite::tungstenite::Message::Binary(
                finish.into(),
            ))
            .await?;
        Protection::Password {
            key,
            aad: result.response_aad,
        }
    } else {
        let (client, hello) =
            crate::features::services::confirmation_channel::Client::start(&client_id)?;
        socket
            .send(plain_libs::tokio_tungstenite::tungstenite::Message::Text(
                plain_libs::serde_json::to_string(&hello)?.into(),
            ))
            .await?;
        let response = loop {
            use plain_libs::tokio_tungstenite::tungstenite::Message;
            match socket
                .next()
                .await
                .ok_or_else(|| plain_libs::anyhow::anyhow!(PairingFailure::FailedConnectWs))??
            {
                Message::Text(text) => {
                    break plain_libs::serde_json::from_str::<
                        crate::features::services::confirmation_channel::ServerHello,
                    >(&text)?;
                }
                Message::Ping(bytes) => socket.send(Message::Pong(bytes)).await?,
                _ => plain_libs::anyhow::bail!(PairingFailure::InvalidAuthResponse),
            }
        };
        let now = plain_libs::utils::dbtime::try_now_millis()?;
        let channel = client.accept(
            &response,
            &public_key,
            &target.target.device_id,
            now,
        )?;
        let encrypted = channel.encrypt_request(
            &plain_libs::serde_json::to_vec(&request)?,
            now,
        )?;
        socket
            .send(plain_libs::tokio_tungstenite::tungstenite::Message::Binary(
                encrypted.into(),
            ))
            .await?;
        Protection::Confirmation(channel)
    };
    let mut awaiting_remote_approval = false;
    let response = loop {
        let frame = socket
            .next()
            .await
            .ok_or_else(|| plain_libs::anyhow::anyhow!(PairingFailure::FailedConnectWs))?
            .map_err(|_| plain_libs::anyhow::anyhow!(PairingFailure::FailedConnectWs))?;
        use plain_libs::tokio_tungstenite::tungstenite::Message;
        match frame {
            Message::Binary(data) => {
                let plain = protection.decrypt(&data)?;
                let response: Value = plain_libs::serde_json::from_slice(&plain)
                    .map_err(|_| plain_libs::anyhow::anyhow!(PairingFailure::InvalidAuthResponse))?;
                if response["status"] == "PENDING" {
                    if !awaiting_remote_approval {
                        awaiting_remote_approval = true;
                        let verification_code = match &protection {
                            Protection::Confirmation(channel) => {
                                Some(channel.verification_code.as_str())
                            }
                            Protection::Password { .. } => None,
                        };
                        crate::features::services::discovery::pairing_runtime::event(
                            state,
                            crate::features::chat::events::WS_PAIRING_STARTED,
                            json!({
                                "deviceId": peer_id,
                                "deviceName": target.target.device_name,
                                "verificationCode": verification_code,
                            }),
                        );
                    }
                    continue;
                }
                break response;
            }
            Message::Ping(data) => socket
                .send(Message::Pong(data))
                .await
                .map_err(|_| plain_libs::anyhow::anyhow!(PairingFailure::FailedConnectWs))?,
            Message::Close(reason) => {
                let reason = reason.map(|r| r.reason.to_string()).unwrap_or_default();
                plain_libs::anyhow::bail!(reason.parse::<crate::features::services::auth_error::AuthErrorCode>().map_err(|_| PairingFailure::InvalidAuthResponse)?);
            }
            _ => plain_libs::anyhow::bail!(PairingFailure::InvalidAuthResponse),
        }
    };
    let remote_id = verify_response(&response, &target.target.device_id)?;
    let shared = protection.key();
    let metadata = metadata(state, base, &client_id, &shared).await?;
    ensure!(
        text(&metadata, "clientId")? == remote_id,
        PairingFailure::PeerIdentityChanged
    );
    let chat_key = crate::features::peers::pairing::security::login_chat_key(&shared);
    let token = base64_encode(&shared);
    let _commit = state.pairing_runtime.commit.lock().unwrap();
    ensure!(
        state.pairing_runtime.attempts.contains(peer_id),
        PairingFailure::Canceled
    );
    let current = crate::infrastructure::db::chat_store::peers::get(&state.db, &remote_id)?;
    let identity_ok = match (&saved, &current) {
        (Some(saved), Some(current)) => saved.public_key == current.public_key,
        (None, None) => true,
        // When pairing by explicit host:port, the peer ID wasn't known upfront.
        // Allow updating an already-paired peer only if its signing key matches.
        (None, Some(current)) if target.target.device_id.is_empty() => {
            !current.public_key.is_empty() && same_public_key(&current.public_key, &public_key)
        }
        _ => false,
    };
    ensure!(identity_ok, PairingFailure::PeerIdentityChanged);
    let expected_key = saved
        .as_ref()
        .or_else(|| current.as_ref().filter(|_| target.target.device_id.is_empty()))
        .map(|peer| peer.public_key.as_str());

    let device_type = text(&metadata, "deviceType")?
        .parse()
        .unwrap_or(target.device_type);
    let port = if base.scheme() == "http" {
        metadata["httpsPort"]
            .as_u64()
            .and_then(|port| u16::try_from(port).ok())
            .filter(|port| *port != 0)
            .ok_or_else(|| plain_libs::anyhow::anyhow!("No secure peer address available"))?
    } else {
        target.target.device_port
    };
    use crate::features::peers::pairing::peer_store::{self, Facts};
    let peer = peer_store::save_confirmed(
        &state.db,
        Facts {
            id: remote_id,
            name: text(&metadata, "deviceName")?.into(),
            ip: base.host_str().unwrap_or_default().trim_matches(&['[', ']'][..]).into(),
            port,
            device_type,
            key: chat_key,
            public_key,
            encryption_public_key: text(&response, "encryptionPublicKey")?.into(),
        },
        expected_key,
        Some(&token),
    )?;
    crate::features::services::discovery::pairing_runtime::success(
        state,
        &plain_libs::serde_json::to_value(&peer)?,
        &peer.ip,
        None,
    );
    Ok(())
}
fn text<'a>(value: &'a Value, field: &str) -> Result<&'a str> {
    value[field]
        .as_str()
        .ok_or_else(|| plain_libs::anyhow::anyhow!(PairingFailure::InvalidAuthResponse))
}
fn check_identity(expected_id: &str, expected_key: &str, id: &str, key: &str) -> Result<()> {
    ensure!(
        (expected_id.is_empty() || expected_id == id)
            && (expected_key.is_empty() || same_public_key(expected_key, key)),
        PairingFailure::PeerIdentityChanged
    );
    Ok(())
}
fn verify_response(response: &Value, expected: &str) -> Result<String> {
    let id = text(response, "deviceId")?;
    ensure!(
        !id.is_empty() && id.len() <= 256 && (expected.is_empty() || expected == id),
        PairingFailure::PeerIdentityChanged
    );
    ensure!(
        response["status"] == "COMPLETED" && response["chatPaired"] == true,
        PairingFailure::ChatPairingUnavailable
    );
    Ok(id.into())
}
enum Protection {
    Password { key: [u8; 32], aad: Vec<u8> },
    Confirmation(crate::features::services::confirmation_channel::Channel),
}
impl Protection {
    fn key(&self) -> [u8; 32] {
        match self {
            Self::Password { key, .. } => *key,
            Self::Confirmation(c) => c.api_key(),
        }
    }
    fn decrypt(&self, data: &[u8]) -> Result<Vec<u8>> {
        match self {
            Self::Password { key, aad } => {
                plain_libs::crypto::xchacha_decrypt_raw_with_aad(key, data, aad)
                    .ok_or_else(|| plain_libs::anyhow::anyhow!(PairingFailure::InvalidAuthResponse))
            }
            Self::Confirmation(c) => c.decrypt_response(
                data,
                plain_libs::utils::dbtime::try_now_millis()?,
            ),
        }
    }
}
async fn next_binary<S>(
    socket: &mut plain_libs::tokio_tungstenite::WebSocketStream<S>,
) -> Result<Vec<u8>>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    use plain_libs::tokio_tungstenite::tungstenite::Message;
    loop {
        match socket
            .next()
            .await
            .ok_or_else(|| plain_libs::anyhow::anyhow!(PairingFailure::FailedConnectWs))??
        {
            Message::Binary(bytes) => return Ok(bytes.to_vec()),
            Message::Ping(bytes) => socket.send(Message::Pong(bytes)).await?,
            _ => plain_libs::anyhow::bail!(PairingFailure::InvalidAuthResponse),
        }
    }
}
async fn metadata(
    state: &CoreRuntime,
    base: &http_client::Url,
    client_id: &str,
    key: &[u8],
) -> Result<Value> {
    let data = crate::features::services::peers::management_http::query(
        state,
        base,
        client_id,
        key,
        json!({"query":"{ app { clientId deviceName deviceType httpsPort } }"}),
        65536,
    )
    .await
    .map_err(|error| {
        if error.downcast_ref::<http_client::Error>().is_some() {
            plain_libs::anyhow::anyhow!(PairingFailure::FailedConnect)
        } else {
            plain_libs::anyhow::anyhow!(PairingFailure::InvalidSession)
        }
    })?;
    ensure!(data["app"].is_object(), PairingFailure::InvalidSession);
    Ok(data["app"].clone())
}

#[cfg(test)]
#[path = "../../../../../tests/plain-rs/unit/features/services/discovery/pairing_login.rs"]
mod tests;
