use plain_libs::serde_json;
use serde::{Deserialize, Serialize};
use std::io::{self, ErrorKind};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

pub(super) const OPEN: u8 = 0x10;
pub(super) const DATA: u8 = 0x11;
pub(super) const FIN: u8 = 0x12;
pub(super) const ABORT: u8 = 0x13;
pub(super) const CREDIT: u8 = 0x14;
pub(super) const HELLO: u8 = 1;
pub(super) const HELLO_ACK: u8 = 2;
pub(super) const CHUNK: usize = 64 * 1024;
pub(super) const USB_TRANSFER: usize = 16 * 1024;
const PREFIX: &[u8; 5] = b"PUSB\x01";
const HEADER: usize = 14;

pub(super) struct Frame {
    pub kind: u8,
    pub id: u32,
    pub payload: Vec<u8>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Identity {
    client_id: String,
}

pub(super) fn invalid() -> io::Error {
    io::Error::new(ErrorKind::InvalidData, "Invalid PlainApp USB frame")
}

pub(super) fn valid_id(id: &str) -> bool {
    use crate::features::client_identity;
    client_identity::is_valid(id) && client_identity::parse(id).is_some()
}

impl Frame {
    pub(super) async fn read(reader: &mut (impl AsyncRead + Unpin)) -> io::Result<Option<Self>> {
        let mut header = [0; HEADER];
        if reader.read(&mut header[..1]).await? == 0 {
            return Ok(None);
        }
        reader.read_exact(&mut header[1..]).await?;
        let kind = header[5];
        let id = u32::from_le_bytes(header[6..10].try_into().unwrap());
        let len = u32::from_le_bytes(header[10..].try_into().unwrap()) as usize;
        let valid = match kind {
            HELLO | HELLO_ACK => id == 0 && (1..=256).contains(&len),
            OPEN | FIN | ABORT => id != 0 && len == 0,
            DATA => id != 0 && (1..=CHUNK).contains(&len),
            CREDIT => id != 0 && len == 4,
            _ => false,
        };
        if !header.starts_with(PREFIX) || !valid {
            return Err(invalid());
        }
        let mut payload = vec![0; len];
        reader.read_exact(&mut payload).await?;
        Ok(Some(Self { kind, id, payload }))
    }

    pub(super) fn identity(&self, expected: u8) -> io::Result<String> {
        if self.kind != expected {
            return Err(invalid());
        }
        let value: Identity = serde_json::from_slice(&self.payload).map_err(|_| invalid())?;
        valid_id(&value.client_id)
            .then_some(value.client_id)
            .ok_or_else(invalid)
    }

    pub(super) async fn write_identity(
        writer: &mut (impl AsyncWrite + Unpin),
        kind: u8,
        id: String,
    ) -> io::Result<()> {
        let payload = serde_json::to_vec(&Identity { client_id: id }).map_err(io::Error::other)?;
        Self::write(writer, kind, 0, &payload).await
    }

    pub(super) async fn write(
        writer: &mut (impl AsyncWrite + Unpin),
        kind: u8,
        id: u32,
        mut payload: &[u8],
    ) -> io::Result<()> {
        let mut first = [0; USB_TRANSFER];
        first[..5].copy_from_slice(PREFIX);
        first[5] = kind;
        first[6..10].copy_from_slice(&id.to_le_bytes());
        first[10..HEADER].copy_from_slice(&(payload.len() as u32).to_le_bytes());
        let take = payload.len().min(USB_TRANSFER - HEADER);
        first[HEADER..HEADER + take].copy_from_slice(&payload[..take]);
        writer.write_all(&first[..HEADER + take]).await?;
        payload = &payload[take..];
        for chunk in payload.chunks(USB_TRANSFER) {
            writer.write_all(chunk).await?;
        }
        writer.flush().await
    }
}
