use super::{MAX_BODY, MAX_FIELDS, read_uleb128, write_uleb128};
use plain_libs::anyhow::{Result, ensure};

const METHODS: [&str; 7] = ["GET", "POST", "HEAD", "PUT", "PATCH", "DELETE", "OPTIONS"];
const MAX_HEADERS: usize = 64;

pub type Headers = Vec<(String, Vec<u8>)>;

#[derive(Debug, PartialEq, Eq)]
pub struct HttpRequest {
    pub method: String,
    pub target: String,
    pub headers: Headers,
    pub body: Vec<u8>,
}

impl HttpRequest {
    pub fn new(method: &str, target: impl Into<String>, body: Vec<u8>) -> Self {
        Self {
            method: method.into(),
            target: target.into(),
            headers: Vec::new(),
            body,
        }
    }

    pub fn header(mut self, name: &str, value: impl AsRef<[u8]>) -> Self {
        self.headers.push((name.into(), value.as_ref().into()));
        self
    }

    pub fn header_value(&self, name: &str) -> Option<&[u8]> {
        self.headers
            .iter()
            .find_map(|(key, value)| (key == name).then_some(value.as_slice()))
    }

    pub fn encode(&self) -> Result<Vec<u8>> {
        self.encode_with_body(&self.body)
    }

    pub fn encode_head(&self) -> Result<Vec<u8>> {
        self.encode_with_body(&[])
    }

    fn encode_with_body(&self, body: &[u8]) -> Result<Vec<u8>> {
        let method = METHODS
            .iter()
            .position(|&m| m == self.method)
            .ok_or_else(|| plain_libs::anyhow::anyhow!("Unsupported BLE HTTP method"))?;
        check_target(&self.target)?;
        let mut out = vec![method as u8];
        write_field(&mut out, self.target.as_bytes())?;
        finish(out, &self.headers, body)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self> {
        let (&method, bytes) = bytes
            .split_first()
            .ok_or_else(|| plain_libs::anyhow::anyhow!("Missing BLE HTTP method"))?;
        let method = *METHODS
            .get(method as usize)
            .ok_or_else(|| plain_libs::anyhow::anyhow!("Unsupported BLE HTTP method"))?;
        let mut reader = Reader(bytes);
        let target = std::str::from_utf8(reader.field()?)?;
        check_target(target)?;
        let headers = reader.headers()?;
        let body = body(bytes, reader.0)?.to_vec();
        Ok(Self {
            method: method.into(),
            target: target.into(),
            headers,
            body,
        })
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct HttpResponse<'a> {
    pub status: u16,
    pub headers: Headers,
    pub body: &'a [u8],
}

impl<'a> HttpResponse<'a> {
    pub fn encode(&self) -> Result<Vec<u8>> {
        ensure!((100..600).contains(&self.status), "Invalid BLE HTTP status");
        finish(self.status.to_le_bytes().to_vec(), &self.headers, self.body)
    }

    pub fn decode(bytes: &'a [u8]) -> Result<Self> {
        let mut reader = Reader(bytes);
        let status = u16::from_le_bytes(reader.take(2)?.try_into()?);
        ensure!((100..600).contains(&status), "Invalid BLE HTTP status");
        let headers = reader.headers()?;
        Ok(Self {
            status,
            headers,
            body: body(bytes, reader.0)?,
        })
    }
}

fn check_target(target: &str) -> Result<()> {
    ensure!(
        target.starts_with('/')
            && !target.starts_with("//")
            && target
                .bytes()
                .all(|byte| byte.is_ascii_graphic() && !matches!(byte, b'#' | b'\\')),
        "Invalid BLE HTTP request target"
    );
    Ok(())
}

fn check_header(name: &str, value: &[u8]) -> Result<()> {
    ensure!(
        !name.is_empty()
            && name.bytes().all(|b| b.is_ascii_lowercase()
                || b.is_ascii_digit()
                || b"!#$%&'*+-.^_`|~".contains(&b))
            && value
                .iter()
                .all(|b| *b == b'\t' || (*b >= b' ' && *b != 0x7f)),
        "Invalid BLE HTTP header"
    );
    Ok(())
}

fn write_field(out: &mut Vec<u8>, bytes: &[u8]) -> Result<()> {
    ensure!(bytes.len() <= MAX_FIELDS, "BLE HTTP field exceeds limit");
    write_uleb128(out, bytes.len() as u32);
    out.extend_from_slice(bytes);
    ensure!(out.len() <= MAX_FIELDS, "BLE HTTP headers exceed limit");
    Ok(())
}

fn finish(mut out: Vec<u8>, headers: &Headers, data: &[u8]) -> Result<Vec<u8>> {
    ensure!(
        headers.len() <= MAX_HEADERS && data.len() <= MAX_BODY,
        "BLE HTTP message exceeds limit"
    );
    write_uleb128(&mut out, headers.len() as u32);
    for (key, value) in headers {
        check_header(key, value)?;
        write_field(&mut out, key.as_bytes())?;
        write_field(&mut out, value)?;
    }
    ensure!(out.len() <= MAX_FIELDS, "BLE HTTP headers exceed limit");
    out.extend_from_slice(data);
    Ok(out)
}

fn body<'a>(message: &[u8], remaining: &'a [u8]) -> Result<&'a [u8]> {
    ensure!(
        message.len() - remaining.len() <= MAX_FIELDS && remaining.len() <= MAX_BODY,
        "BLE HTTP message exceeds limit"
    );
    Ok(remaining)
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        ensure!(
            n <= MAX_FIELDS && n <= self.0.len(),
            "Invalid BLE HTTP field length"
        );
        let (data, rest) = self.0.split_at(n);
        self.0 = rest;
        Ok(data)
    }

    fn length(&mut self) -> Result<usize> {
        let (n, width) = read_uleb128(self.0)?
            .ok_or_else(|| plain_libs::anyhow::anyhow!("Truncated BLE HTTP length"))?;
        self.take(width)?;
        Ok(n as usize)
    }

    fn field(&mut self) -> Result<&'a [u8]> {
        let n = self.length()?;
        self.take(n)
    }

    fn headers(&mut self) -> Result<Headers> {
        let count = self.length()?;
        ensure!(count <= MAX_HEADERS, "Too many BLE HTTP headers");
        let mut headers = Vec::with_capacity(count);
        for _ in 0..count {
            let key = std::str::from_utf8(self.field()?)?;
            let value = self.field()?;
            check_header(key, value)?;
            headers.push((key.into(), value.into()));
        }
        Ok(headers)
    }
}
