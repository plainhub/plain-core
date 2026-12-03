const STRIDE: usize = 16;

#[inline(always)]
pub(crate) fn ascii_to_ascii(src: &[u8], dst: &mut [u8]) -> Option<(u8, usize)> {
    let len = src.len().min(dst.len());
    let (input, tail) = src[..len].as_chunks::<STRIDE>();
    let (output, rest) = dst[..len].as_chunks_mut::<STRIDE>();
    for (index, (from, to)) in input.iter().zip(output).enumerate() {
        if !from.is_ascii() {
            for (i, (&byte, slot)) in from.iter().zip(to).enumerate() {
                if !byte.is_ascii() {
                    return Some((byte, index * STRIDE + i));
                }
                *slot = byte;
            }
        } else {
            *to = *from;
        }
    }
    for (i, (&byte, slot)) in tail.iter().zip(rest).enumerate() {
        if !byte.is_ascii() {
            return Some((byte, input.len() * STRIDE + i));
        }
        *slot = byte;
    }
    None
}

#[inline(always)]
pub(crate) fn validate_ascii(bytes: &[u8]) -> Option<(u8, usize)> {
    let (strides, tail) = bytes.as_chunks::<STRIDE>();
    for (index, stride) in strides.iter().enumerate() {
        if !stride.is_ascii() {
            let offset = stride.iter().position(|b| !b.is_ascii()).unwrap();
            return Some((stride[offset], index * STRIDE + offset));
        }
    }
    tail.iter()
        .position(|byte| !byte.is_ascii())
        .map(|i| (tail[i], strides.len() * STRIDE + i))
}

#[inline(always)]
pub(crate) fn ascii_valid_up_to(bytes: &[u8]) -> usize {
    validate_ascii(bytes).map_or(bytes.len(), |(_, pos)| pos)
}
