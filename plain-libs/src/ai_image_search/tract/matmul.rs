use super::{
    math::multi_broadcast,
    tensor::{Array, Tensor, array, checked_volume},
};
use crate::binary16::{from_f32, to_f32};

use std::sync::Arc;

#[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
mod neon;
#[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
use neon::projection_tile;
#[cfg(not(all(target_arch = "aarch64", target_feature = "neon")))]
use tile as projection_tile;

// Keep 256-term partial sums to preserve embedding bits.
const DEPTH: usize = 256;

fn pack<T: Copy, U: Copy>(b: &[U], n: usize, dst: &mut [[T; 8]], convert: impl Fn(U) -> T) {
    let depth = b.len() / n;
    for (j, block) in (0..n).step_by(8).zip(dst.chunks_exact_mut(depth)) {
        for (y, d) in b.chunks_exact(n).zip(block) {
            if let Some(row) = y[j..].first_chunk::<8>() {
                *d = row.map(&convert);
            } else {
                for (out, &v) in d.iter_mut().zip(&y[j..]) {
                    *out = convert(v);
                }
            }
        }
    }
}

// Reuse the widened constant weights in the same order the kernel reads them.
pub(super) struct Projection {
    k: usize,
    n: usize,
    blocks: Vec<[f32; 8]>,
}

impl Projection {
    pub(super) fn new(b: &Array<u16>) -> Result<Arc<Self>, String> {
        #[cfg(test)]
        RHS_CONVERSIONS.set(RHS_CONVERSIONS.get() + 1);
        let (k, n) = (b.shape()[0], b.shape()[1]);
        let mut blocks = Vec::new();
        let count = k
            .checked_mul(n.div_ceil(8))
            .ok_or("MatMul shape overflow")?;
        blocks.try_reserve_exact(count).map_err(|e| e.to_string())?;
        blocks.resize(count, [0.; 8]);
        let src = b.contiguous();
        for p in (0..k).step_by(DEPTH) {
            let end = (p + DEPTH).min(k);
            pack(
                &src[p * n..end * n],
                n,
                &mut blocks[p * n.div_ceil(8)..end * n.div_ceil(8)],
                to_f32,
            );
        }
        Ok(Arc::new(Self { k, n, blocks }))
    }

    pub(super) fn apply(&self, a: &Array<u16>) -> Result<Tensor, String> {
        #[cfg(test)]
        HALF_PRODUCTS.set(HALF_PRODUCTS.get() + 1);
        let (k, n) = (self.k, self.n);
        let mut shape = a.shape().to_vec();
        let last = shape
            .last_mut()
            .ok_or("MatMul requires inputs of rank one or higher")?;
        if *last != k {
            return Err(format!(
                "Inconsistent MatMul {:?} x {:?}",
                a.shape(),
                [k, n]
            ));
        }
        *last = n;
        let m = a.len() / k;
        let count = checked_volume(&shape).ok_or("MatMul shape overflow")?;
        let mut output = Vec::new();
        output.try_reserve_exact(count).map_err(|e| e.to_string())?;
        output.resize(count, 0.);
        let a = widen(a);
        let mut left = vec![[0.; 8]; k.min(DEPTH)];
        for (i, right) in self.blocks.chunks(DEPTH * n.div_ceil(8)).enumerate() {
            panel(
                &a,
                right,
                &mut output,
                [m, k, n],
                1.,
                false,
                i * DEPTH,
                &mut left,
                projection_tile,
            );
        }
        Ok(Tensor::F16(array(&shape, narrow(&output))?))
    }
}

fn widen(a: &Array<u16>) -> Vec<f32> {
    #[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
    if let Some(src) = a.as_slice()
        && super::standard_half_mode()
    {
        return neon::convert(src, neon::widen, to_f32);
    }
    a.mapv(to_f32).into_vec()
}

fn narrow(src: &[f32]) -> Vec<u16> {
    #[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
    if super::standard_half_mode() {
        return neon::convert(src, neon::narrow, from_f32);
    }
    src.iter().copied().map(from_f32).collect()
}

pub(super) fn multiply<T: num_traits::Num + Copy + num_traits::MulAdd<Output = T>>(
    a: &[T],
    b: &[T],
    c: &mut [T],
    [m, k, n]: [usize; 3],
    alpha: T,
    ta: bool,
    tb: bool,
) {
    if k == 0 {
        return;
    }
    let mut left = vec![[T::zero(); 8]; DEPTH.min(k)];
    let mut right = vec![[T::zero(); 8]; DEPTH.min(k) * n.div_ceil(8)];
    for p in (0..k).step_by(DEPTH) {
        let q = (p + DEPTH).min(k);
        let depth = q - p;
        if tb {
            for (j, block) in (0..n).step_by(8).zip(right.chunks_exact_mut(depth)) {
                for (row, d) in (p..q).zip(block) {
                    for (l, v) in d.iter_mut().take(n - j).enumerate() {
                        *v = b[(j + l) * k + row];
                    }
                }
            }
        } else {
            pack(&b[p * n..q * n], n, &mut right, |v| v);
        }
        panel(a, &right, c, [m, k, n], alpha, ta, p, &mut left, tile);
    }
}

fn panel<T: num_traits::Num + Copy>(
    a: &[T],
    right: &[[T; 8]],
    c: &mut [T],
    [m, k, n]: [usize; 3],
    alpha: T,
    ta: bool,
    p: usize,
    left: &mut [[T; 8]],
    kernel: impl Fn(&[[T; 8]], &[[T; 8]]) -> [[T; 8]; 8],
) {
    let q = (p + DEPTH).min(k);
    let depth = q - p;
    for i in (0..m).step_by(8) {
        let h = 8.min(m - i);
        for (r, d) in (p..q).zip(left.iter_mut()) {
            for (l, w) in d.iter_mut().take(h).enumerate() {
                *w = if ta {
                    a[r * m + i + l]
                } else {
                    a[(i + l) * k + r]
                };
            }
        }
        for (j, block) in (0..n).step_by(8).zip(right.chunks_exact(depth)) {
            let width = 8.min(n - j);
            let tile = kernel(left, block);
            for l in 0..h {
                let start = (i + l) * n + j;
                let dst = &mut c[start..start + width];
                for (d, &v) in dst.iter_mut().zip(&tile[l]) {
                    *d = *d + alpha * v;
                }
            }
        }
    }
}

fn tile<T: num_traits::Num + Copy + num_traits::MulAdd<Output = T>>(
    left: &[[T; 8]],
    block: &[[T; 8]],
) -> [[T; 8]; 8] {
    let mut tile = [[T::zero(); 8]; 8];
    for (x, &col) in left.iter().zip(block) {
        for (row, &v) in tile.iter_mut().zip(x) {
            for (w, s) in row.iter_mut().zip(col) {
                *w = if cfg!(any(target_arch = "aarch64", target_feature = "fma")) {
                    v.mul_add(s, *w)
                } else {
                    v * s + *w
                };
            }
        }
    }
    tile
}

fn batch_index(mut index: usize, shape: &[usize], batch: &[usize]) -> usize {
    let mut offset = 0;
    let mut stride = 1;
    for (&size, &width) in shape.iter().rev().zip(batch.iter().rev()) {
        if size != 1 {
            offset += index % width * stride;
        }
        index /= width;
        stride *= size;
    }
    offset
}

fn product<T: num_traits::Num + Copy + num_traits::MulAdd<Output = T>>(
    a: &Array<T>,
    b: &Array<T>,
    a_trans: bool,
    b_trans: bool,
    alpha: T,
) -> Result<Array<T>, String> {
    let dims = |shape: &[usize], swap: bool| match shape {
        [.., x, y] => Ok(if swap { (*y, *x) } else { (*x, *y) }),
        [k] => Ok((1, *k)),
        _ => Err("MatMul requires inputs of rank one or higher"),
    };
    let (m, k) = dims(a.shape(), a_trans)?;
    let (n, inner) = dims(b.shape(), !b_trans)?;
    if k != inner {
        return Err(format!(
            "Inconsistent MatMul {:?} x {:?}",
            a.shape(),
            b.shape()
        ));
    }
    let ash = &a.shape()[..a.ndim().saturating_sub(2)];
    let bsh = &b.shape()[..b.ndim().saturating_sub(2)];
    let batch = multi_broadcast(&[ash, bsh])?;
    let mut shape = batch.clone();
    if a.ndim() > 1 {
        shape.push(m);
    }
    if b.ndim() > 1 {
        shape.push(n);
    }
    let count = checked_volume(&shape).ok_or("MatMul shape overflow")?;
    let mut data = Vec::new();
    data.try_reserve_exact(count).map_err(|e| e.to_string())?;
    data.resize(count, T::zero());
    if count != 0 {
        let a = a.contiguous();
        let b = b.contiguous();
        for (idx, c) in data.chunks_exact_mut(m * n).enumerate() {
            let i = batch_index(idx, ash, &batch) * m * k;
            let j = batch_index(idx, bsh, &batch) * k * n;
            multiply(&a[i..], &b[j..], c, [m, k, n], alpha, a_trans, b_trans);
        }
    }
    array(&shape, data)
}

#[cfg(test)]
pub(super) use tests::{HALF_PRODUCTS, RHS_CONVERSIONS};

fn widen_rhs(rhs: &Array<u16>) -> Array<f32> {
    #[cfg(test)]
    RHS_CONVERSIONS.set(RHS_CONVERSIONS.get() + 1);
    rhs.mapv(to_f32)
}

fn half_product(
    a: &Array<u16>,
    b: &Array<f32>,
    a_trans: bool,
    b_trans: bool,
    alpha: f32,
) -> Result<Tensor, String> {
    #[cfg(test)]
    HALF_PRODUCTS.set(HALF_PRODUCTS.get() + 1);
    Ok(Tensor::F16(
        product(&a.mapv(to_f32), b, a_trans, b_trans, alpha)?.mapv(from_f32),
    ))
}

pub(super) fn matmul(
    a: &Tensor,
    b: &Tensor,
    a_trans: bool,
    b_trans: bool,
    alpha: f32,
) -> Result<Tensor, String> {
    Ok(match (a, b) {
        (Tensor::F16(a), Tensor::F16(b)) => {
            half_product(a, &widen_rhs(b), a_trans, b_trans, alpha)?
        }
        (Tensor::F32(a), Tensor::F32(b)) => Tensor::F32(product(a, b, a_trans, b_trans, alpha)?),
        (Tensor::F64(a), Tensor::F64(b)) => {
            Tensor::F64(product(a, b, a_trans, b_trans, f64::from(alpha))?)
        }
        (Tensor::I32(a), Tensor::I32(b)) => {
            Tensor::I32(product(a, b, a_trans, b_trans, alpha as i32)?)
        }
        (Tensor::I64(a), Tensor::I64(b)) => {
            Tensor::I64(product(a, b, a_trans, b_trans, alpha as i64)?)
        }
        (Tensor::U32(a), Tensor::U32(b)) => {
            Tensor::U32(product(a, b, a_trans, b_trans, alpha as u32)?)
        }
        (Tensor::U64(a), Tensor::U64(b)) => {
            Tensor::U64(product(a, b, a_trans, b_trans, alpha as u64)?)
        }
        _ => return Err("Incompatible MatMul types".into()),
    })
}

#[cfg(test)]
#[path = "../../../../tests/plain-libs/unit/ai_image_search/tract/matmul.rs"]
mod tests;
