use crate::tokenizer::pre_tokenizers::byte_level::encode_bytes;
use crate::tokenizer::tokenizer::{NormalizedString, Normalizer, Result};

impl_serde_type! {
    #[derive(Clone, Debug)]
    pub struct ByteLevel;
}

impl Default for ByteLevel {
    fn default() -> Self {
        Self::new()
    }
}

impl ByteLevel {
    pub fn new() -> Self {
        Self {}
    }
}

impl Normalizer for ByteLevel {
    fn normalize(&self, normalized: &mut NormalizedString) -> Result<()> {
        if !normalized.is_empty() {
            return encode_bytes(normalized);
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "../../../../tests/plain-libs/unit/tokenizer/normalizers/byte_level/tests.rs"]
mod tests;
