use crate::ai_image_search::tract::{
    math::softmax,
    matmul::Projection,
    tensor::{Tensor, array},
};

thread_local! {
    pub(super) static BLOCKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[test]
fn projection_packs_eight_half_weights_per_conversion() {
    let weights = array(&[257, 16], vec![0x3c00; 257 * 16]).unwrap();
    BLOCKS.set(0);
    Projection::new(&weights).unwrap();
    assert_eq!(BLOCKS.get(), 257 * 2);
}

#[test]
fn softmax_converts_dense_rows_in_blocks_and_preserves_the_tail() {
    let input = Tensor::F16(array(&[3, 9], vec![0x3c00; 27]).unwrap());
    BLOCKS.set(0);
    let Tensor::F16(output) = softmax(&input, 1, false).unwrap() else {
        panic!()
    };
    assert_eq!(
        output.as_slice().unwrap(),
        &[crate::binary16::from_f32(1.0 / 9.0); 27]
    );
    assert_eq!(BLOCKS.get(), 2 * (27 / 8));
}
