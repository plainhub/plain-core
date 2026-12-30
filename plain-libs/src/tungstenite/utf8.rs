#[derive(Debug, Copy, Clone)]
pub(crate) struct Incomplete {
    buffer: [u8; 4],
    pub(crate) buffer_len: u8,
}

impl Incomplete {
    #[inline]
    pub(crate) fn new(bytes: &[u8]) -> Self {
        let mut buffer = [0; 4];
        buffer[..bytes.len()].copy_from_slice(bytes);
        Self {
            buffer,
            buffer_len: bytes.len() as u8,
        }
    }

    #[inline]
    pub(crate) fn complete(&mut self, input: &mut &[u8]) -> Option<Result<&str, &[u8]>> {
        let width = self.buffer[0].leading_ones() as usize;
        let start = self.buffer_len as usize;
        let copied = input.len().min(width - start);
        let end = start + copied;
        self.buffer[start..end].copy_from_slice(&input[..copied]);
        *input = &input[copied..];
        let bytes = &self.buffer[..end];
        match std::str::from_utf8(bytes) {
            Ok(text) => Some(Ok(text)),
            Err(error) => match error.error_len() {
                Some(n) => Some(Err(&bytes[..n])),
                None => {
                    self.buffer_len = end as u8;
                    None
                }
            },
        }
    }
}
