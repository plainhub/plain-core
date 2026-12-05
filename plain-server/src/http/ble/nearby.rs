use crate::server::ServerState;
use plain_libs::anyhow::Result;
use plain_rs::features::discovery::nearby_wire::{DISCOVER_REQUEST, Message};
use plain_rs::features::services::discovery::discovery_advertisement;
use plain_rs::features::services::discovery::pairing_runtime;
use plain_rs::infrastructure::protocols::ble;

pub(super) async fn dispatch(
    state: &ServerState,
    address: String,
    bytes: &[u8],
) -> Result<Vec<u8>> {
    let (metadata, body) = ble::nearby_parts(bytes)?;
    let body = std::str::from_utf8(body)?;
    if body == DISCOVER_REQUEST {
        plain_libs::anyhow::ensure!(metadata.is_empty(), "Invalid Nearby metadata");
        let reply =
            discovery_advertisement::execute(state, discovery_advertisement::Request::Reply {})
                .await?;
        return ble::nearby_message(&[], reply.to_string().as_bytes());
    }
    let message = match Message::parse(body) {
        Ok(message) => message,
        Err(error) if !metadata.is_empty() => return Err(error),
        Err(_) => return ble::nearby_message(&[], &[]),
    };
    plain_libs::anyhow::ensure!(
        metadata.is_empty() || matches!(&message, Message::PairRequest(_)),
        "Invalid Nearby metadata"
    );
    let request = match message {
        Message::PairRequest(payload) => pairing_runtime::Request::ReceiveRequest {
            payload,
            client_id: std::str::from_utf8(metadata)?.to_owned(),
            address,
            ble: true,
        },
        Message::PairingAccept(response) => pairing_runtime::Request::Complete {
            response: plain_rs::features::peers::pairing::protocol::PairingReply::Accept(response),
            sender_ip: address,
        },
        Message::PairingReject(response) => pairing_runtime::Request::Complete {
            response: plain_rs::features::peers::pairing::protocol::PairingReply::Reject(response),
            sender_ip: address,
        },
        Message::PairCancel(cancel) => pairing_runtime::Request::ReceiveCancel { cancel },
    };
    pairing_runtime::execute(state, request).await?;
    ble::nearby_message(&[], b"1")
}
