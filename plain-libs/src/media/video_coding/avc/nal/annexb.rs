// Adapted from h264r-common 0.2.0 for in-process video conversion (see SOURCE.json).
use crate::media::video_coding::avc::error::{Error, Result};
pub fn write_length_prefixed<S: AsRef<[u8]>>(nals: &[S], length_size: u8) -> Result<Vec<u8>> {
    if !(1..=4).contains(&length_size) {
        return Err(Error::InvalidValue {
            field: "length_size",
            value: i64::from(length_size),
            reason: "must be in 1..=4",
        });
    }
    let ls = usize::from(length_size);
    let max_len: usize = if length_size == 4 {
        u32::MAX as usize
    } else {
        (1usize << (ls * 8)) - 1
    };
    let total: usize = nals.iter().map(|n| ls + n.as_ref().len()).sum();
    let mut out = Vec::with_capacity(total);
    for nal in nals {
        let bytes = nal.as_ref();
        if bytes.len() > max_len {
            return Err(Error::InvalidValue {
                field: "nal_length",
                value: bytes.len() as i64,
                reason: "exceeds length_size capacity",
            });
        }
        let len_u32 = bytes.len() as u32;
        let be = len_u32.to_be_bytes();
        out.extend_from_slice(&be[4 - ls..]);
        out.extend_from_slice(bytes);
    }
    Ok(out)
}
