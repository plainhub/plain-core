use super::super::{array_ops, tensor::Tensor};
use super::*;

#[test]
fn views_share_storage_until_an_out_of_order_reshape_or_write() {
    let base = array(&[2, 3], (0..6).collect()).unwrap();
    let reshaped = base.reshape(&[3, 2]).unwrap();
    let transposed = base.permute(&[1, 0]);
    let expanded = transposed.broadcast(&[2, 3, 2]).unwrap();
    for view in [&reshaped, &transposed, &expanded] {
        assert!(Arc::ptr_eq(&base.data, &view.data));
    }
    assert_eq!(expanded.strides.as_slice(), [0, 1, 3]);
    assert_eq!(
        expanded.reshape(&[12]).unwrap().into_vec(),
        [0, 3, 1, 4, 2, 5, 0, 3, 1, 4, 2, 5]
    );
    let mut copy = base.clone();
    copy.lanes_mut(0, |lane| lane.reverse());
    assert_eq!(copy.into_vec(), [3, 4, 5, 0, 1, 2]);
    assert_eq!(base.into_vec(), [0, 1, 2, 3, 4, 5]);
}

#[test]
fn slice_gather_tile_and_concat_follow_logical_order() {
    let source = Tensor::I32(array(&[2, 4], (0..8).collect()).unwrap());
    let sliced = array_ops::slice(&source, &[0], &[4], Some(&[1]), Some(&[2])).unwrap();
    let rev = array_ops::slice(&sliced, &[-1], &[i64::MIN], Some(&[0]), Some(&[-1])).unwrap();
    let joined = array_ops::concat(&[&sliced, &rev], 1).unwrap();
    let indices = Tensor::I64(array(&[2], vec![-1, 0]).unwrap());
    let selected = array_ops::gather(&joined, &indices, 1).unwrap();
    let repeats = Tensor::I64(array(&[2], vec![1, 2]).unwrap());
    let Tensor::I32(result) = array_ops::tile(&selected, &repeats).unwrap() else {
        panic!()
    };
    assert_eq!(result.shape(), [2, 4]);
    assert_eq!(result.into_vec(), [6, 0, 6, 0, 2, 4, 2, 4]);
    assert!(array_ops::slice(&source, &[0], &[1], None, Some(&[0])).is_err());
    assert!(array_ops::concat(&[&source, &rev], 0).is_err());
    let invalid = Tensor::I32(array(&[], vec![4]).unwrap());
    assert!(array_ops::gather(&source, &invalid, 1).is_err());
}

#[test]
fn shape_validation_distinguishes_empty_scalar_and_overflow() {
    assert!(array::<u8>(&[], vec![]).is_err());
    assert!(array(&[2, 3], vec![0; 5]).is_err());
    assert!(array::<u8>(&[usize::MAX, 2, 0], vec![]).is_err());
    let empty = array::<u8>(&[2, 0, 3], vec![]).unwrap();
    assert_eq!(empty.reshape(&[0]).unwrap().iter().count(), 0);
    assert!(empty.reshape(&[]).is_err());
    let scalar = array(&[], vec![7]).unwrap();
    assert_eq!(scalar.broadcast(&[2, 3]).unwrap().into_vec(), [7; 6]);
}

#[test]
fn dense_conversions_preserve_half_bits_and_rounding_boundaries() {
    use crate::binary16::{from_f64, to_f32};
    let mut bits: Vec<_> = (0..=u16::MAX).collect();
    bits.extend([1, 0x8000, 0x7c01]);
    let values = array(&[bits.len()], bits.clone())
        .unwrap()
        .to_f32()
        .into_vec();
    for (&v, &x) in values.iter().zip(&bits) {
        assert_eq!(v.to_bits(), to_f32(x).to_bits());
    }
    let mut inputs = values;
    for x in 0..0x7bff {
        let tie = (to_f32(x) + to_f32(x + 1)) * 0.5;
        for v in [tie.next_down(), tie, tie.next_up()] {
            inputs.extend([v, -v]);
        }
    }
    inputs.extend([65519., 65520., -65520., f32::from_bits(0x7f800001)]);
    let result = array(&[inputs.len()], inputs.clone())
        .unwrap()
        .to_f16()
        .into_vec();
    assert_eq!(result.len(), inputs.len());
    for (&v, &x) in result.iter().zip(&inputs) {
        assert_eq!(v, from_f64(f64::from(x)), "{x:?}");
    }
}

#[test]
fn zip_repeats_both_broadcast_rows_and_accepts_empty_tensors() {
    let scalar = array(&[], vec![7]).unwrap();
    for shape in [&[][..], &[2, 0], &[3, 13]] {
        let a = scalar.broadcast(shape).unwrap();
        let sum = a.zip(&a, |x, y| x + y).unwrap();
        assert_eq!(sum.shape(), shape);
        assert_eq!(sum.into_vec(), vec![14; shape.iter().product()]);
    }
}

thread_local! {
    pub(super) static OFFSETS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[test]
fn zip_resolves_strided_inputs_once_per_row() {
    let a = array(&[5, 3], (0..15).collect()).unwrap().permute(&[1, 0]);
    let b = array(&[3, 1], vec![10, 20, 30])
        .unwrap()
        .broadcast(&[3, 5])
        .unwrap();
    for (left, right) in [(&a, &b), (&b, &a), (&a, &a)] {
        OFFSETS.set(0);
        let result = left.zip(right, |x, y| x - y).unwrap();
        assert_eq!(OFFSETS.get(), 2 * 3);
        let expected: Vec<_> = left.iter().zip(right.iter()).map(|(x, y)| x - y).collect();
        assert_eq!(result.into_vec(), expected);
    }
}
