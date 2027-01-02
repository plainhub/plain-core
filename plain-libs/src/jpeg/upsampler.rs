use crate::jpeg::error::{Error, Result, UnsupportedFeature};
use crate::jpeg::parser::Component;
use std::boxed::Box;
use std::vec;
use std::vec::Vec;
pub struct Upsampler {
    components: Vec<UpsamplerComponent>,
    line_buffer_size: usize,
}
struct UpsamplerComponent {
    upsampler: Box<dyn Upsample + Sync>,
    width: usize,
    height: usize,
    row_stride: usize,
}
impl Upsampler {
    pub fn new(
        components: &[Component],
        output_width: u16,
        output_height: u16,
    ) -> Result<Upsampler> {
        let h_max = components
            .iter()
            .map(|c| c.horizontal_sampling_factor)
            .max()
            .unwrap();
        let v_max = components
            .iter()
            .map(|c| c.vertical_sampling_factor)
            .max()
            .unwrap();
        let mut upsampler_components = Vec::with_capacity(components.len());
        for component in components {
            let upsampler = choose_upsampler(
                (
                    component.horizontal_sampling_factor,
                    component.vertical_sampling_factor,
                ),
                (h_max, v_max),
                output_width,
                output_height,
            )?;
            upsampler_components.push(UpsamplerComponent {
                upsampler,
                width: component.size.width as usize,
                height: component.size.height as usize,
                row_stride: component.block_size.width as usize * component.dct_scale,
            });
        }
        let buffer_size =
            components.iter().map(|c| c.size.width).max().unwrap() as usize * h_max as usize;
        Ok(Upsampler {
            components: upsampler_components,
            line_buffer_size: buffer_size,
        })
    }
    pub fn upsample_and_interleave(
        &self,
        component_data: &[Vec<u8>],
        output_width: usize,
        image: &mut [u8],
        color_convert: fn(&[Vec<u8>], &mut [u8]),
    ) {
        let component_count = component_data.len();
        debug_assert_eq!(component_count, self.components.len());
        let line_size = output_width * component_count;
        let lines = image.len() / line_size;
        let parts = (image.len() / component_count / (256 * 1024))
            .clamp(1, crate::image_resize::threading::batch_parts());
        let rows = lines.div_ceil(parts);
        crate::image_resize::threading::for_each_part(
            image.chunks_mut(rows * line_size).enumerate(),
            |(part, band)| {
                #[cfg(test)]
                tests::ROW_BUFFER_SETS.set(tests::ROW_BUFFER_SETS.get() + 1);
                self.rows(
                    component_data,
                    output_width,
                    part * rows,
                    band,
                    color_convert,
                );
            },
        );
    }

    pub(super) fn rows(
        &self,
        component_data: &[Vec<u8>],
        output_width: usize,
        first: usize,
        band: &mut [u8],
        color_convert: fn(&[Vec<u8>], &mut [u8]),
    ) {
        let component_count = component_data.len();
        let line_size = output_width * component_count;
        let mut line_buffers = vec![vec![0u8; self.line_buffer_size]; component_count];
        for (row, output) in band.chunks_mut(line_size).enumerate() {
            for (i, component) in self.components.iter().enumerate() {
                component.upsampler.upsample_row(
                    &component_data[i],
                    component.width,
                    component.height,
                    component.row_stride,
                    first + row,
                    output_width,
                    &mut line_buffers[i],
                );
            }
            color_convert(&line_buffers, output);
        }
    }
}
struct UpsamplerH1V1;
struct UpsamplerH2V1;
struct UpsamplerH1V2;
struct UpsamplerH2V2;
struct UpsamplerGeneric {
    horizontal_scaling_factor: u8,
    vertical_scaling_factor: u8,
}
fn choose_upsampler(
    sampling_factors: (u8, u8),
    max_sampling_factors: (u8, u8),
    output_width: u16,
    output_height: u16,
) -> Result<Box<dyn Upsample + Sync>> {
    let h1 = sampling_factors.0 == max_sampling_factors.0 || output_width == 1;
    let v1 = sampling_factors.1 == max_sampling_factors.1 || output_height == 1;
    let h2 = sampling_factors.0 * 2 == max_sampling_factors.0;
    let v2 = sampling_factors.1 * 2 == max_sampling_factors.1;
    if h1 && v1 {
        Ok(Box::new(UpsamplerH1V1))
    } else if h2 && v1 {
        Ok(Box::new(UpsamplerH2V1))
    } else if h1 && v2 {
        Ok(Box::new(UpsamplerH1V2))
    } else if h2 && v2 {
        Ok(Box::new(UpsamplerH2V2))
    } else if max_sampling_factors.0 % sampling_factors.0 != 0
        || max_sampling_factors.1 % sampling_factors.1 != 0
    {
        Err(Error::Unsupported(
            UnsupportedFeature::NonIntegerSubsamplingRatio,
        ))
    } else {
        Ok(Box::new(UpsamplerGeneric {
            horizontal_scaling_factor: max_sampling_factors.0 / sampling_factors.0,
            vertical_scaling_factor: max_sampling_factors.1 / sampling_factors.1,
        }))
    }
}
trait Upsample {
    fn upsample_row(
        &self,
        input: &[u8],
        input_width: usize,
        input_height: usize,
        row_stride: usize,
        row: usize,
        output_width: usize,
        output: &mut [u8],
    );
}
impl Upsample for UpsamplerH1V1 {
    fn upsample_row(
        &self,
        input: &[u8],
        _input_width: usize,
        _input_height: usize,
        row_stride: usize,
        row: usize,
        output_width: usize,
        output: &mut [u8],
    ) {
        let input = &input[row * row_stride..];
        output[..output_width].copy_from_slice(&input[..output_width]);
    }
}
impl Upsample for UpsamplerH2V1 {
    fn upsample_row(
        &self,
        input: &[u8],
        input_width: usize,
        _input_height: usize,
        row_stride: usize,
        row: usize,
        _output_width: usize,
        output: &mut [u8],
    ) {
        let input = &input[row * row_stride..];
        if input_width == 1 {
            output[0] = input[0];
            output[1] = input[0];
            return;
        }
        output[0] = input[0];
        output[1] = ((input[0] as u32 * 3 + input[1] as u32 + 2) >> 2) as u8;
        for i in 1..input_width - 1 {
            let sample = 3 * input[i] as u32 + 2;
            output[i * 2] = ((sample + input[i - 1] as u32) >> 2) as u8;
            output[i * 2 + 1] = ((sample + input[i + 1] as u32) >> 2) as u8;
        }
        output[(input_width - 1) * 2] =
            ((input[input_width - 1] as u32 * 3 + input[input_width - 2] as u32 + 2) >> 2) as u8;
        output[(input_width - 1) * 2 + 1] = input[input_width - 1];
    }
}
impl Upsample for UpsamplerH1V2 {
    fn upsample_row(
        &self,
        input: &[u8],
        _input_width: usize,
        input_height: usize,
        row_stride: usize,
        row: usize,
        output_width: usize,
        output: &mut [u8],
    ) {
        let row_near = row as f32 / 2.0;
        let row_far = (row_near + row_near.fract() * 3.0 - 0.25).min((input_height - 1) as f32);
        let input_near = &input[row_near as usize * row_stride..];
        let input_far = &input[row_far as usize * row_stride..];
        let output = &mut output[..output_width];
        let input_near = &input_near[..output_width];
        let input_far = &input_far[..output_width];
        for i in 0..output_width {
            output[i] = ((3 * input_near[i] as u32 + input_far[i] as u32 + 2) >> 2) as u8;
        }
    }
}
// Interpolate eight adjacent chroma pairs. Keep the full vertical sum
// through the horizontal pass so the rounding step is identical.
#[cfg(target_arch = "x86_64")]
fn interpolate_pairs(near: &[u8], far: &[u8], dst: &mut [u8]) -> usize {
    use std::arch::x86_64::*;
    let groups = dst.len() / 16;
    assert!(near.len() > groups * 8 && far.len() > groups * 8);
    // SAFETY: SSE2 is guaranteed on x86-64. The final 8-byte input load
    // ends at index groups * 8. Each output chunk holds exactly 16 bytes.
    unsafe {
        let weighted = |a, b| _mm_add_epi16(_mm_add_epi16(a, b), _mm_slli_epi16::<1>(a));
        let vertical = |i| {
            let load = |row: &[u8]| {
                _mm_unpacklo_epi8(
                    _mm_loadl_epi64(row.as_ptr().add(i).cast()),
                    _mm_setzero_si128(),
                )
            };
            weighted(load(near), load(far))
        };
        let average = |a, b| _mm_srli_epi16::<4>(_mm_add_epi16(weighted(a, b), _mm_set1_epi16(8)));
        for (i, out) in dst.chunks_exact_mut(16).enumerate() {
            let a = vertical(i * 8);
            let b = vertical(i * 8 + 1);
            let pairs = _mm_packus_epi16(average(a, b), average(b, a));
            let interleaved = _mm_unpacklo_epi8(pairs, _mm_srli_si128::<8>(pairs));
            _mm_storeu_si128(out.as_mut_ptr().cast(), interleaved);
        }
    }
    groups * 8
}

impl Upsample for UpsamplerH2V2 {
    fn upsample_row(
        &self,
        input: &[u8],
        input_width: usize,
        input_height: usize,
        row_stride: usize,
        row: usize,
        _output_width: usize,
        output: &mut [u8],
    ) {
        let row_near = row as f32 / 2.0;
        let row_far = (row_near + row_near.fract() * 3.0 - 0.25).min((input_height - 1) as f32);
        let input_near = &input[row_near as usize * row_stride..];
        let input_far = &input[row_far as usize * row_stride..];
        if input_width == 1 {
            let value = ((3 * input_near[0] as u32 + input_far[0] as u32 + 2) >> 2) as u8;
            output[0] = value;
            output[1] = value;
            return;
        }
        // Each output pair depends only on the two adjacent input columns.
        // Keep all sums in u16 (16 * 255 + 8 fits) and remove the dependency
        // between iterations so the compiler can vectorize the row.
        let near = &input_near[..input_width];
        let far = &input_far[..input_width];
        let vertical = |i: usize| 3 * u16::from(near[i]) + u16::from(far[i]);
        let last = input_width * 2 - 1;
        output[0] = ((vertical(0) + 2) >> 2) as u8;
        output[last] = ((vertical(input_width - 1) + 2) >> 2) as u8;
        #[cfg(target_arch = "x86_64")]
        let start = interpolate_pairs(near, far, &mut output[1..last]);
        #[cfg(not(target_arch = "x86_64"))]
        let start = 0;
        for (i, pair) in output[1..last]
            .as_chunks_mut::<2>()
            .0
            .iter_mut()
            .enumerate()
            .skip(start)
        {
            let left = vertical(i);
            let right = vertical(i + 1);
            pair[0] = ((3 * left + right + 8) >> 4) as u8;
            pair[1] = ((3 * right + left + 8) >> 4) as u8;
        }
    }
}
impl Upsample for UpsamplerGeneric {
    fn upsample_row(
        &self,
        input: &[u8],
        input_width: usize,
        _input_height: usize,
        row_stride: usize,
        row: usize,
        _output_width: usize,
        output: &mut [u8],
    ) {
        let mut index = 0;
        let start = (row / self.vertical_scaling_factor as usize) * row_stride;
        let input = &input[start..(start + input_width)];
        for val in input {
            for _ in 0..self.horizontal_scaling_factor {
                output[index] = *val;
                index += 1;
            }
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/plain-libs/unit/jpeg/upsampler.rs"]
mod tests;
