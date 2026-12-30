mod array;
mod array_ops;
mod cast;
mod conv;
mod einsum;
#[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
mod half_neon;
mod infer;
mod layer_norm;
mod logic;
mod math;
mod matmul;
mod model;
mod onnx;
mod ops;
mod plan;
mod reduce;
mod tensor;
mod window;

use super::Input;
use std::path::Path;

#[cfg(target_arch = "aarch64")]
fn standard_half_mode() -> bool {
    let fpcr: u64;
    // SAFETY: Reading the current thread's FP mode does not modify machine state.
    unsafe {
        std::arch::asm!("mrs {0}, fpcr", out(reg) fpcr, options(nomem, nostack, preserves_flags))
    };
    fpcr & ((0x1f << 22) | (1 << 19) | 3) == 0
}

pub(super) struct Session(model::Model);
impl Session {
    pub(super) fn new(path: &Path, inputs: &[Input<'_>], output: &str) -> Result<Self, String> {
        model::Model::open(path, inputs, output).map(Self)
    }
    pub(super) fn run(
        &mut self,
        inputs: &mut [Input<'_>],
        dimensions: usize,
    ) -> Result<Vec<f32>, String> {
        embedding(self.0.run(inputs)?, dimensions)
    }
    pub(super) fn run_images(
        &mut self,
        inputs: &mut [Input<'_>],
        dimensions: usize,
    ) -> Result<Vec<Vec<f32>>, String> {
        self.0
            .run_images(inputs)?
            .into_iter()
            .map(|output| embedding(output, dimensions))
            .collect()
    }
}

fn embedding(output: tensor::Tensor, dimensions: usize) -> Result<Vec<f32>, String> {
    let tensor::Tensor::F32(output) = output else {
        return Err("Invalid ONNX embedding output type/shape".into());
    };
    if output.shape() != [1, dimensions] {
        return Err("Invalid ONNX embedding output type/shape".into());
    }
    let mut values = output.into_vec();
    super::embedding::normalize(&mut values)?;
    Ok(values)
}

#[cfg(test)]
#[path = "../../../../tests/plain-libs/unit/ai_image_search/tract/embedding_output.rs"]
mod tests;
