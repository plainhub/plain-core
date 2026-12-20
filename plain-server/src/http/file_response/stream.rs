use plain_libs::axum::{
    body::{Body, Bytes},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use plain_libs::utils::http::{RangeParse, parse_range_header};
use plain_rs::{
    features::services::files::{archives::TaskArchive, previews::Temporary},
    infrastructure::host::resource_stream::NativeResourceFile,
};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::PathBuf,
    sync::{Arc, Mutex},
};

pub(crate) enum Source {
    Path(PathBuf),
    Temporary(Temporary),
    Archive(TaskArchive),
    Native(NativeResourceFile),
}

impl Source {
    pub(crate) async fn respond(self, mime: &str, headers: &HeaderMap) -> Response {
        let range = headers.get(header::RANGE).cloned();
        let mime = mime.to_owned();
        tokio::task::spawn_blocking(move || {
            let (file, guard): (_, Option<Box<dyn Send>>) = match self {
                Self::Native(input) => {
                    let Ok(size) = u64::try_from(input.length) else {
                        return StatusCode::BAD_GATEWAY.into_response();
                    };
                    return range_response(
                        input.file,
                        input.offset as u64,
                        size,
                        None,
                        &mime,
                        range,
                    );
                }
                Self::Path(path) => (File::open(path), None),
                Self::Temporary(file) => (File::open(&file.0), Some(Box::new(file))),
                Self::Archive(archive) => (File::open(archive.path()), Some(Box::new(archive))),
            };
            let Ok(file) = file else {
                return StatusCode::NOT_FOUND.into_response();
            };
            let Ok(metadata) = file.metadata() else {
                return StatusCode::NOT_FOUND.into_response();
            };
            if !metadata.is_file() {
                return StatusCode::NOT_FOUND.into_response();
            }
            range_response(file, 0, metadata.len(), guard, &mime, range)
        })
        .await
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
    }
}

const FIRST_BLOCK: u64 = 64 * 1024;
const STREAM_BLOCK: u64 = 256 * 1024;

struct FileBlock {
    bytes: Vec<u8>,
    spare: Arc<Mutex<Vec<u8>>>,
}

impl AsRef<[u8]> for FileBlock {
    fn as_ref(&self) -> &[u8] {
        &self.bytes
    }
}

impl Drop for FileBlock {
    fn drop(&mut self) {
        // HTTP/2 can retain several frames. Only recycle storage after the last slice is gone.
        std::mem::swap(&mut self.bytes, &mut self.spare.lock().unwrap());
    }
}

fn range_response(
    mut file: impl Read + Seek + Send + 'static,
    base: u64,
    size: u64,
    guard: Option<Box<dyn Send>>,
    mime: &str,
    range: Option<HeaderValue>,
) -> Response {
    let range = range
        .as_ref()
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    let (status, start, length, end) = match parse_range_header(range, size) {
        RangeParse::Full => (StatusCode::OK, 0, size, None),
        RangeParse::Partial(start, end) => (
            StatusCode::PARTIAL_CONTENT,
            start,
            end - start + 1,
            Some(end),
        ),
        RangeParse::Unsatisfiable => {
            return (
                StatusCode::RANGE_NOT_SATISFIABLE,
                [(header::CONTENT_RANGE, format!("bytes */{size}"))],
            )
                .into_response();
        }
    };
    if file.seek(SeekFrom::Start(base + start)).is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    let spare = (length > FIRST_BLOCK + STREAM_BLOCK).then(|| Arc::new(Mutex::new(Vec::new())));
    let stream = futures_util::stream::try_unfold(
        (file, length, guard),
        move |(mut file, remaining, guard)| {
            let first = remaining == length;
            let recycle = if first { None } else { spare.clone() };
            async move {
                if remaining == 0 {
                    return Ok::<_, std::io::Error>(None);
                }
                let limit = remaining.min(if first { FIRST_BLOCK } else { STREAM_BLOCK }) as usize;
                let (file, bytes) = tokio::task::spawn_blocking(move || {
                    let mut buffer = recycle
                        .as_ref()
                        .map(|slot| std::mem::take(&mut *slot.lock().unwrap()))
                        .filter(|bytes| bytes.len() >= limit)
                        .unwrap_or_else(|| vec![0; limit]);
                    let read = file.read(&mut buffer[..limit])?;
                    if read == 0 {
                        return Err(std::io::Error::new(
                            std::io::ErrorKind::UnexpectedEof,
                            "app file truncated",
                        ));
                    }
                    buffer.truncate(read);
                    let bytes = match recycle {
                        Some(spare) => Bytes::from_owner(FileBlock { bytes: buffer, spare }),
                        None => Bytes::from(buffer),
                    };
                    Ok((file, bytes))
                })
                .await??;
                let remaining = remaining - bytes.len() as u64;
                Ok(Some((bytes, (file, remaining, guard))))
            }
        },
    );
    let mut response = Body::from_stream(stream).into_response();
    *response.status_mut() = status;
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_LENGTH, length.into());
    headers.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-cache"),
    );
    if let Ok(value) = mime.parse() {
        headers.insert(header::CONTENT_TYPE, value);
    }
    if let Some(end) = end {
        headers.insert(
            header::CONTENT_RANGE,
            format!("bytes {start}-{end}/{size}").parse().unwrap(),
        );
    }
    response
}

#[cfg(test)]
#[path = "../../../../tests/plain-server/unit/http/file_response/stream.rs"]
mod tests;
