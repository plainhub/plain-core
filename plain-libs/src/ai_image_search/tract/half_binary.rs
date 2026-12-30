use super::super::tensor::Array;
use super::Binary;
use crate::binary16::{from_f32, to_f32};

pub(super) fn eval(op: Binary, a: Array<u16>, b: Array<u16>) -> Result<Array<u16>, String> {
    #[cfg(target_arch = "aarch64")]
    if let Some(result) = neon::eval(op, &a, &b) {
        return result;
    }
    Ok(portable(op, a, b))
}

fn portable(op: Binary, a: Array<u16>, b: Array<u16>) -> Array<u16> {
    a.zip(&b, |&a, &b| from_f32(op.float(to_f32(a), to_f32(b))))
}

#[cfg(target_arch = "aarch64")]
mod neon {
    use super::*;

    use std::arch::aarch64::{
        uint16x8_t, vandq_u16, vdupq_n_u16, vld1q_u16, vmaxvq_u16, vst1q_u16,
    };

    pub(super) fn eval(
        op: Binary,
        a: &Array<u16>,
        b: &Array<u16>,
    ) -> Option<Result<Array<u16>, String>> {
        let last = a.ndim().checked_sub(1)?;
        let width = a.shape()[last];
        let supported = |stride| stride == 0 || stride == 1;
        if width < 8
            || a.len() == 0
            || !supported(a.strides()[last])
            || !supported(b.strides()[last])
            || !matches!(op, Binary::Add | Binary::Sub | Binary::Mul)
            || !std::arch::is_aarch64_feature_detected!("fp16")
        {
            return None;
        }
        let fpcr: u64;
        // SAFETY: Reading the current thread's FP mode does not modify machine state.
        unsafe {
            std::arch::asm!("mrs {0}, fpcr", out(reg) fpcr, options(nomem, nostack, preserves_flags))
        };
        if fpcr & ((0x1f << 22) | (1 << 19) | 3) != 0 {
            return None;
        }
        let mut data = Vec::new();
        if let Err(error) = data.try_reserve_exact(a.len()) {
            return Some(Err(error.to_string()));
        }
        data.resize(a.len(), 0);
        // SAFETY: FP16 and the compatible FP mode were checked above.
        unsafe {
            match op {
                Binary::Add => run::<0>(a, b, &mut data, last),
                Binary::Sub => run::<1>(a, b, &mut data, last),
                Binary::Mul => run::<2>(a, b, &mut data, last),
                _ => unreachable!(),
            }
        }
        Some(super::super::super::tensor::array(a.shape(), data))
    }

    #[target_feature(enable = "fp16")]
    fn run<const OP: u8>(a: &Array<u16>, b: &Array<u16>, output: &mut [u16], axis: usize) {
        let mask = vdupq_n_u16(0x7c00);
        let width = a.shape()[axis];
        for (idx, out) in output.chunks_exact_mut(width).enumerate() {
            let (a, b) = (a.row(idx * width), b.row(idx * width));
            let scalar = |i: usize| {
                let x = to_f32(a[if a.len() == 1 { 0 } else { i }]);
                let y = to_f32(b[if b.len() == 1 { 0 } else { i }]);
                from_f32(match OP {
                    0 => x + y,
                    1 => x - y,
                    _ => x * y,
                })
            };
            let mut blocks = out.chunks_exact_mut(8);
            for (block, out) in blocks.by_ref().enumerate() {
                let offset = block * 8;
                let (x, y) = (load(a, offset), load(b, offset));
                if vmaxvq_u16(vandq_u16(x, mask)) == 0x7c00
                    || vmaxvq_u16(vandq_u16(y, mask)) == 0x7c00
                {
                    for (i, value) in out.iter_mut().enumerate() {
                        *value = scalar(offset + i);
                    }
                    continue;
                }
                let result: uint16x8_t;
                macro_rules! arithmetic {
                    ($instruction:literal) => {
                        std::arch::asm!(
                            "fcvtl v2.4s, {x:v}.4h",
                            "fcvtl2 v3.4s, {x:v}.8h",
                            "fcvtl v4.4s, {y:v}.4h",
                            "fcvtl2 v5.4s, {y:v}.8h",
                            concat!($instruction, " v2.4s, v2.4s, v4.4s"),
                            concat!($instruction, " v3.4s, v3.4s, v5.4s"),
                            "fcvtn {result:v}.4h, v2.4s",
                            "fcvtn2 {result:v}.8h, v3.4s",
                            x = in(vreg) x, y = in(vreg) y, result = lateout(vreg) result,
                            out("v2") _, out("v3") _, out("v4") _, out("v5") _,
                            options(nomem, nostack, preserves_flags)
                        )
                    };
                }
                // SAFETY: The vectors have all eight lanes, and the destination block has room for all eight.
                unsafe {
                    match OP {
                        0 => arithmetic!("fadd"),
                        1 => arithmetic!("fsub"),
                        _ => arithmetic!("fmul"),
                    }
                    vst1q_u16(out.as_mut_ptr(), result);
                }
            }
            let offset = width / 8 * 8;
            for (i, value) in blocks.into_remainder().iter_mut().enumerate() {
                *value = scalar(offset + i);
            }
        }
    }

    #[target_feature(enable = "neon")]
    fn load(lane: &[u16], offset: usize) -> uint16x8_t {
        if lane.len() == 1 {
            vdupq_n_u16(lane[0])
        } else {
            let block = lane[offset..].first_chunk::<8>().unwrap();
            unsafe { vld1q_u16(block.as_ptr()) }
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/plain-libs/unit/ai_image_search/tract/half_binary.rs"]
mod tests;
