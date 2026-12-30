use super::tensor::checked_volume;
use smallvec::SmallVec;
use std::{borrow::Cow, sync::Arc};

type Dims = SmallVec<[usize; 4]>;

#[derive(Clone, Debug)]
pub(super) struct Array<T> {
    data: Arc<Vec<T>>,
    shape: Dims,
    strides: Dims,
    len: usize,
}

fn strides(shape: &[usize]) -> Dims {
    let mut step = 1;
    let mut strides = Dims::from_slice(shape);
    for n in strides.iter_mut().rev() {
        let width = *n;
        *n = step;
        step *= width;
    }
    strides
}

pub(super) fn array<T>(shape: &[usize], data: Vec<T>) -> Result<Array<T>, String> {
    if checked_volume(shape) != Some(data.len()) {
        return Err("ONNX tensor data does not match shape".into());
    }
    Ok(Array::dense(shape, data))
}

impl<T> Array<T> {
    fn dense(shape: &[usize], data: Vec<T>) -> Self {
        Self {
            len: data.len(),
            data: Arc::new(data),
            shape: Dims::from_slice(shape),
            strides: strides(shape),
        }
    }

    pub fn shape(&self) -> &[usize] {
        &self.shape
    }
    pub fn len(&self) -> usize {
        self.len
    }
    pub fn ndim(&self) -> usize {
        self.shape.len()
    }

    pub fn as_slice(&self) -> Option<&[T]> {
        let mut step = 1;
        for (&width, &stride) in self.shape.iter().zip(&self.strides).rev() {
            if width > 1 && stride != step {
                return None;
            }
            step *= width;
        }
        Some(&self.data[..self.len])
    }

    fn offset(&self, mut flat: usize) -> usize {
        #[cfg(test)]
        tests::OFFSETS.set(tests::OFFSETS.get() + 1);
        let mut offset = 0;
        for (&width, &stride) in self.shape.iter().zip(&self.strides).rev() {
            offset += flat % width * stride;
            flat /= width;
            if flat == 0 {
                break;
            }
        }
        offset
    }

    pub fn iter(&self) -> impl ExactSizeIterator<Item = &T> {
        let dense = self.as_slice().is_some();
        (0..self.len).map(move |i| &self.data[if dense { i } else { self.offset(i) }])
    }

    pub fn at(&self, indices: &[usize]) -> &T {
        &self.data[indices
            .iter()
            .zip(&self.strides)
            .map(|(i, s)| i * s)
            .sum::<usize>()]
    }

    fn row(&self, start: usize) -> &[T] {
        let stride = *self.strides.last().unwrap();
        let width = *self.shape.last().unwrap();
        let offset = self.offset(start);
        &self.data[offset..=offset + (width - 1) * stride]
    }

    pub fn mapv<U>(&self, mut f: impl FnMut(T) -> U) -> Array<U>
    where
        T: Copy,
    {
        let data = match self.as_slice() {
            Some(v) => v.iter().copied().map(f).collect(),
            None => self.iter().map(|x| f(*x)).collect(),
        };
        Array::dense(&self.shape, data)
    }

    pub fn zip<U, V>(
        &self,
        other: &Array<U>,
        mut f: impl FnMut(&T, &U) -> V,
    ) -> Result<Array<V>, String> {
        let mut data = Vec::new();
        data.try_reserve_exact(self.len)
            .map_err(|e| e.to_string())?;
        if let (Some(a), Some(b)) = (self.as_slice(), other.as_slice()) {
            data.extend(a.iter().zip(b).map(|(x, y)| f(x, y)));
        } else if self.len != 0 {
            let width = *self.shape.last().unwrap();
            let left_stride = *self.strides.last().unwrap();
            let right_stride = *other.strides.last().unwrap();
            for start in (0..self.len).step_by(width) {
                let a = self.row(start);
                let b = other.row(start);
                match (left_stride, right_stride) {
                    (1, 1) => data.extend(a.iter().zip(b).map(|(x, y)| f(x, y))),
                    (0, 1) => data.extend(b.iter().map(|y| f(&a[0], y))),
                    (1, 0) => data.extend(a.iter().map(|x| f(x, &b[0]))),
                    _ => data
                        .extend((0..width).map(|i| f(&a[i * left_stride], &b[i * right_stride]))),
                }
            }
        }
        Ok(Array::dense(&self.shape, data))
    }
}

impl Array<u16> {
    pub fn to_f32(&self) -> Array<f32> {
        self.mapv(crate::binary16::to_f32)
    }
}

impl Array<f32> {
    pub fn to_f16(&self) -> Array<u16> {
        self.mapv(crate::binary16::from_f32)
    }
}

impl<T: Clone> Array<T> {
    pub fn contiguous(&self) -> Cow<'_, [T]> {
        if let Some(data) = self.as_slice() {
            return Cow::Borrowed(data);
        }
        let mut result = Vec::with_capacity(self.len);
        if self.strides.last() == Some(&1) && self.len != 0 {
            for start in (0..self.len).step_by(*self.shape.last().unwrap()) {
                result.extend_from_slice(self.row(start));
            }
        } else {
            result.extend(self.iter().cloned());
        }
        Cow::Owned(result)
    }

    pub fn into_vec(self) -> Vec<T> {
        if self.as_slice().is_none() {
            return self.contiguous().into_owned();
        }
        let mut data = Arc::unwrap_or_clone(self.data);
        data.truncate(self.len);
        data
    }

    pub fn reshape(&self, shape: &[usize]) -> Result<Self, String> {
        if checked_volume(shape) != Some(self.len) {
            return Err("Invalid ONNX reshape".into());
        }
        let data = if self.as_slice().is_some() {
            self.data.clone()
        } else {
            Arc::new(self.contiguous().into_owned())
        };
        Ok(Self {
            data,
            shape: Dims::from_slice(shape),
            strides: strides(shape),
            len: self.len,
        })
    }

    pub fn permute(&self, axes: &[usize]) -> Self {
        Self {
            data: self.data.clone(),
            shape: axes.iter().map(|&i| self.shape[i]).collect(),
            strides: axes.iter().map(|&i| self.strides[i]).collect(),
            len: self.len,
        }
    }

    pub fn broadcast(&self, shape: &[usize]) -> Result<Self, String> {
        let len = checked_volume(shape).ok_or("Broadcast shape overflow")?;
        let mut strides = Dims::from_elem(0, shape.len());
        for ((&n, &stride), dest) in self
            .shape
            .iter()
            .zip(&self.strides)
            .rev()
            .zip(strides.iter_mut().rev())
        {
            if n != 1 {
                *dest = stride;
            }
        }
        Ok(Self {
            data: self.data.clone(),
            shape: Dims::from_slice(shape),
            strides,
            len,
        })
    }

    pub fn select(&self, at: usize, indices: &[usize], shape: &[usize]) -> Result<Self, String> {
        let count = checked_volume(shape).ok_or("Gather shape overflow")?;
        if let [0, step, ..] = indices
            && *step != 0
            && shape.len() == self.ndim()
            && indices.iter().enumerate().all(|(i, &v)| i * step == v)
        {
            let mut view = self.clone();
            view.shape[at] = indices.len();
            view.strides[at] *= step;
            view.len = count;
            return Ok(view);
        }
        let mut data = Vec::new();
        data.try_reserve_exact(count).map_err(|e| e.to_string())?;
        if count != 0 {
            let inner = self.shape[at + 1..].iter().product::<usize>();
            let src = self.contiguous();
            for block in src.chunks_exact(inner * self.shape[at]) {
                for &i in indices {
                    data.extend_from_slice(&block[i * inner..(i + 1) * inner]);
                }
            }
        }
        Ok(Self::dense(shape, data))
    }

    pub fn lanes_mut(&mut self, axis: usize, mut op: impl FnMut(&mut [T])) {
        if self.len == 0 {
            return;
        }
        let width = self.shape[axis];
        let stride = self.shape[axis + 1..].iter().product::<usize>();
        if self.as_slice().is_none() {
            *self = Self::dense(&self.shape, self.contiguous().into_owned());
        }
        let data = &mut Arc::make_mut(&mut self.data)[..self.len];
        if stride == 1 {
            data.chunks_exact_mut(width).for_each(op);
        } else {
            let mut lane = Vec::with_capacity(width);
            for block in data.chunks_exact_mut(width * stride) {
                for i in 0..stride {
                    lane.clear();
                    lane.extend(block[i..].iter().step_by(stride).cloned());
                    op(&mut lane);
                    for (dst, v) in block[i..].iter_mut().step_by(stride).zip(lane.drain(..)) {
                        *dst = v;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
impl<T: PartialEq> PartialEq for Array<T> {
    fn eq(&self, other: &Self) -> bool {
        self.shape == other.shape && self.iter().eq(other.iter())
    }
}

#[cfg(test)]
#[path = "../../../../tests/plain-libs/unit/ai_image_search/tract/array.rs"]
mod tests;
