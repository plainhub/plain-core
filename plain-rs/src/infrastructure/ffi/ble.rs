use crate::infrastructure::protocols::ble as ble_wire;
use crate::infrastructure::protocols::ble::Assembler;
use std::{
    collections::{HashMap, VecDeque},
    sync::{
        LazyLock, Mutex,
        atomic::{AtomicU64, Ordering},
    },
};

enum Receiver {
    Fragments(Assembler),
    Stream {
        decoder: ble_wire::Decoder,
        ready: VecDeque<ble_wire::StreamFrame>,
        duplex: ble_wire::DuplexState,
    },
}

static HANDLES: LazyLock<Mutex<HashMap<u64, Receiver>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

struct Encoder {
    data: Vec<u8>,
    id: u32,
    sequence: u32,
    limit: usize,
}

static ENCODERS: LazyLock<Mutex<HashMap<u64, Encoder>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static NEXT: AtomicU64 = AtomicU64::new(1);

#[unsafe(no_mangle)]
pub extern "C" fn plain_ble_new(stream: bool) -> u64 {
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let receiver = if stream {
        Receiver::Stream {
            decoder: ble_wire::Decoder::default(),
            ready: VecDeque::new(),
            duplex: ble_wire::DuplexState::default(),
        }
    } else {
        Receiver::Fragments(Assembler::default())
    };
    HANDLES.lock().unwrap().insert(id, receiver);
    id
}

#[unsafe(no_mangle)]
pub extern "C" fn plain_ble_free(id: u64) {
    HANDLES.lock().unwrap().remove(&id);
    ENCODERS.lock().unwrap().remove(&id);
}

fn encoder(id: u32, limit: u32, data: &[u8]) -> Result<u64, String> {
    ble_wire::frame(data, id, 0, limit as usize).map_err(|error| error.to_string())?;
    let mut encoders = ENCODERS.lock().unwrap();
    if encoders.len() >= 32 {
        return Err("BLE encoder capacity exceeded".into());
    }
    let handle = NEXT.fetch_add(1, Ordering::Relaxed);
    encoders.insert(
        handle,
        Encoder {
            data: data.to_vec(),
            id,
            sequence: 0,
            limit: limit as usize,
        },
    );
    Ok(handle)
}

/// # Safety
/// `data` must reference `len` readable bytes for the duration of this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn plain_ble_encoder(
    id: u32,
    limit: u32,
    data: *const u8,
    len: usize,
) -> u64 {
    if data.is_null() || len > ble_wire::MAX_MESSAGE {
        return 0;
    }
    encoder(id, limit, unsafe { std::slice::from_raw_parts(data, len) }).unwrap_or(0)
}

#[unsafe(no_mangle)]
pub extern "C" fn plain_ble_info(id: u64) -> u64 {
    HANDLES
        .lock()
        .unwrap()
        .get(&id)
        .and_then(|receiver| match receiver {
            Receiver::Fragments(assembler) => Some(assembler.info()),
            Receiver::Stream { .. } => None,
        })
        .unwrap_or(0)
}

fn fragment(action: i32, handle: u64, data: &[u8]) -> Result<Option<Vec<u8>>, String> {
    match action {
        3 => {
            let mut handles = HANDLES.lock().unwrap();
            let Some(Receiver::Fragments(assembler)) = handles.get_mut(&handle) else {
                return Err("BLE assembler released".into());
            };
            assembler.push(data).map_err(|error| error.to_string())
        }
        4 => {
            let mut encoders = ENCODERS.lock().unwrap();
            let encoder = encoders
                .get_mut(&handle)
                .ok_or("BLE encoder released".to_string())?;
            let frame = ble_wire::frame(&encoder.data, encoder.id, encoder.sequence, encoder.limit)
                .map_err(|error| error.to_string())?;
            if frame.is_some() {
                encoder.sequence = encoder
                    .sequence
                    .checked_add(1)
                    .ok_or("BLE sequence overflow")?;
            }
            Ok(frame)
        }
        5 => {
            let mut handles = HANDLES.lock().unwrap();
            let Some(Receiver::Stream { decoder, ready, duplex }) = handles.get_mut(&handle) else {
                return Err("BLE stream decoder released".into());
            };
            if !data.is_empty() {
                if !ready.is_empty() {
                    return Err("Drain BLE stream messages before supplying more bytes".into());
                }
                for frame in decoder.push(data).map_err(|error| error.to_string())? {
                    if let ble_wire::StreamFrame::Duplex(frame) = &frame {
                        if !duplex.accept(frame) {
                            continue;
                        }
                    }
                    ready.push_back(frame);
                }
            }
            Ok(ready.pop_front().map(|frame| match frame {
                ble_wire::StreamFrame::Legacy(channel, payload) => {
                    let mut value = Vec::with_capacity(1 + payload.len());
                    value.push(channel as u8);
                    value.extend_from_slice(&payload);
                    value
                }
                ble_wire::StreamFrame::Duplex(frame) => {
                    let mut value = Vec::with_capacity(6 + frame.payload.len());
                    value.push(ble_wire::DUPLEX_MARKER);
                    value.push(frame.direction as u8);
                    value.extend_from_slice(&frame.id.to_le_bytes());
                    value.extend_from_slice(&frame.payload);
                    value
                }
            }))
        }
        6..=13 => {
            let mut handles = HANDLES.lock().unwrap();
            let Some(Receiver::Stream { duplex, .. }) = handles.get_mut(&handle) else {
                return Err("BLE stream decoder released".into());
            };
            match action {
                6 => {
                    let (id, wire) = duplex.request(data).map_err(|error| error.to_string())?;
                    let mut value = id.to_le_bytes().to_vec();
                    value.extend(wire);
                    Ok(Some(value))
                }
                7 | 8 => {
                    let id = data.get(..4).ok_or("Missing BLE duplex exchange ID")?;
                    let id = u32::from_le_bytes(id.try_into().unwrap());
                    if action == 7 {
                        duplex.reply(id, &data[4..]).map(Some).map_err(|error| error.to_string())
                    } else {
                        if data.len() != 4 {
                            return Err("Invalid BLE cancel exchange payload".into());
                        }
                        duplex.cancel(id);
                        Ok(None)
                    }
                }
                9 | 10 => {
                    let id = std::str::from_utf8(data).map_err(|error| error.to_string())?;
                    if action == 9 {
                        duplex.expect_peer(id).map_err(|error| error.to_string())?;
                    } else {
                        duplex.bind_peer(id).map_err(|error| error.to_string())?;
                    }
                    Ok(Some(vec![1]))
                }
                11 => Ok(duplex.verified_peer().map(|id| id.as_bytes().to_vec())),
                12 => Ok(Some(vec![u8::from(duplex.can_request(data))])),
                13 => Ok(Some(vec![u8::from(duplex.is_idle())])),
                _ => unreachable!(),
            }
        }
        _ => Err("Invalid BLE codec action".into()),
    }
}

fn call(action: i32, data: &[u8]) -> Result<Option<Vec<u8>>, String> {
    let result = match action {
        0 => ble_wire::nearby_message(&[], data).map(Some),
        1 => ble_wire::nearby_body(data).map(|body| Some(body.to_vec())),
        9 => {
            if data.len() > 1650 {
                return Err("BLE payload exceeds advertising limit".into());
            }
            let service_uuids: Vec<String> =
                plain_libs::serde_json::from_slice(data).map_err(|e| e.to_string())?;
            plain_libs::serde_json::to_vec(&crate::features::discovery::advertisement::decode_ble(
                &service_uuids,
            ))
            .map(Some)
            .map_err(Into::into)
        }
        10 => {
            let (channel, payload) = data.split_first().ok_or("Missing BLE channel")?;
            ble_wire::Channel::try_from(*channel)
                .and_then(|channel| ble_wire::encode(channel, payload))
                .map(Some)
        }
        _ => return Err("Invalid BLE codec action".into()),
    };
    result.map_err(|e| e.to_string())
}

#[repr(C)]
pub struct Buffer {
    data: *mut u8,
    len: usize,
    status: i32,
}

/// # Safety
/// A non-null `data` must reference `len` readable bytes for the duration of this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn plain_ble_call(action: i32, data: *const u8, len: usize) -> Buffer {
    let result = if len > ble_wire::MAX_MESSAGE + 32 || (data.is_null() && len != 0) {
        Err("Invalid BLE input".into())
    } else {
        call(
            action,
            if len == 0 {
                &[]
            } else {
                unsafe { std::slice::from_raw_parts(data, len) }
            },
        )
    };
    finish(result)
}

/// # Safety
/// `buffer` must be an unmodified, unfreed result of `plain_ble_call`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn plain_ble_fragment(
    action: i32,
    handle: u64,
    data: *const u8,
    len: usize,
) -> Buffer {
    let result = if len > ble_wire::MAX_MESSAGE + 32 || (data.is_null() && len != 0) {
        Err("Invalid BLE input".into())
    } else {
        fragment(
            action,
            handle,
            if len == 0 {
                &[]
            } else {
                unsafe { std::slice::from_raw_parts(data, len) }
            },
        )
    };
    finish(result)
}

fn finish(result: Result<Option<Vec<u8>>, String>) -> Buffer {
    let (value, status) = match result {
        Ok(Some(value)) => (value, 1),
        Ok(None) => {
            return Buffer {
                data: std::ptr::null_mut(),
                len: 0,
                status: 0,
            };
        }
        Err(error) => (error.into_bytes(), -1),
    };
    let mut value = value.into_boxed_slice();
    let out = Buffer {
        data: value.as_mut_ptr(),
        len: value.len(),
        status,
    };
    std::mem::forget(value);
    out
}

/// # Safety
/// `buffer` must be an unmodified, unfreed result of `plain_ble_call`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn plain_ble_buffer_free(buffer: Buffer) {
    if !buffer.data.is_null() {
        drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(buffer.data, buffer.len)) });
    }
}

#[cfg(target_os = "android")]
mod android {
    use super::*;
    use plain_libs::platform::jni_byte_array::{EnvPtr, Object, with_env};
    use std::ptr;

    #[unsafe(no_mangle)]
    unsafe extern "system" fn Java_com_ismartcoding_plain_rust_bridge_RustBleBridge_callNative(
        env: EnvPtr,
        _: Object,
        action: i32,
        data: Object,
    ) -> Object {
        unsafe {
            with_env(env, |env| {
                let Some(data) = env.read(data) else {
                    return ptr::null_mut();
                };
                match call(action, &data) {
                    Ok(Some(bytes)) => env.write(&bytes),
                    Ok(None) => ptr::null_mut(),
                    Err(error) => {
                        env.illegal_state(&error);
                        ptr::null_mut()
                    }
                }
            })
        }
    }

    #[unsafe(no_mangle)]
    unsafe extern "system" fn Java_com_ismartcoding_plain_rust_bridge_RustBleBridge_encoderNative(
        env: EnvPtr,
        _: Object,
        data: Object,
        id: i32,
        limit: i32,
    ) -> i64 {
        unsafe {
            with_env(env, |env| {
                let Some(bytes) = env.read(data) else {
                    return 0;
                };
                match encoder(id as u32, limit as u32, &bytes) {
                    Ok(handle) => handle as i64,
                    Err(error) => {
                        env.illegal_state(&error);
                        0
                    }
                }
            })
        }
    }

    #[unsafe(no_mangle)]
    extern "system" fn Java_com_ismartcoding_plain_rust_bridge_RustBleBridge_newNative(
        _: EnvPtr,
        _: Object,
        stream: u8,
    ) -> i64 {
        plain_ble_new(stream != 0) as i64
    }

    #[unsafe(no_mangle)]
    extern "system" fn Java_com_ismartcoding_plain_rust_bridge_RustBleBridge_freeNative(
        _: EnvPtr,
        _: Object,
        handle: i64,
    ) {
        plain_ble_free(handle as u64);
    }

    #[unsafe(no_mangle)]
    extern "system" fn Java_com_ismartcoding_plain_rust_bridge_RustBleBridge_infoNative(
        _: EnvPtr,
        _: Object,
        handle: i64,
    ) -> i64 {
        plain_ble_info(handle as u64) as i64
    }

    #[unsafe(no_mangle)]
    unsafe extern "system" fn Java_com_ismartcoding_plain_rust_bridge_RustBleBridge_fragmentNative(
        env: EnvPtr,
        _: Object,
        action: i32,
        handle: i64,
        data: Object,
    ) -> Object {
        unsafe {
            with_env(env, |env| {
                let Some(bytes) = env.read(data) else {
                    return ptr::null_mut();
                };
                match fragment(action, handle as u64, &bytes) {
                    Ok(Some(value)) => env.write(&value),
                    Ok(None) => ptr::null_mut(),
                    Err(error) => {
                        env.illegal_state(&error);
                        ptr::null_mut()
                    }
                }
            })
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/plain-rs/unit/infrastructure/ffi/ble.rs"]
mod tests;
