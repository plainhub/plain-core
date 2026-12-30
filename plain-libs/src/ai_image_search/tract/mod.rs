mod array;
mod array_ops;
mod cast;
mod conv;
mod einsum;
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

fn run_chunks<T: Send>(
    mut chunks: impl ExactSizeIterator<Item = T>,
    run: impl Fn(T) -> Result<(), String> + Sync,
) -> Result<(), String> {
    let Some(first) = chunks.next() else {
        return Ok(());
    };
    if chunks.len() == 0 {
        return run(first);
    }
    std::thread::scope(|scope| {
        let run = &run;
        let mut handles = Vec::with_capacity(chunks.len());
        for chunk in chunks {
            handles.push(
                std::thread::Builder::new()
                    .spawn_scoped(scope, move || run(chunk))
                    .map_err(|e| e.to_string())?,
            );
        }
        run(first)?;
        for handle in handles {
            handle
                .join()
                .map_err(|_| "Image inference worker panicked")??;
        }
        Ok(())
    })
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
