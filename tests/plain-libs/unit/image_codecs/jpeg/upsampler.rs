use super::*;

#[test]
fn selected_chroma_paths_match_scalar_rows_including_vector_tails() {
    let options = DecoderOptions::default();
    let samplers: [(UpSampler, UpSampler, usize); 3] = [
        (
            choose_horizontal_samp_function(&options),
            scalar::upsample_horizontal,
            2,
        ),
        (
            choose_v_samp_function(&options),
            scalar::upsample_vertical,
            2,
        ),
        (choose_hv_samp_function(&options), scalar::upsample_hv, 4),
    ];
    for width in [16, 24, 32, 40, 64, 72] {
        let row = |shift| {
            (0..width)
                .map(|i| ((i * 31 + shift) % 256) as i16)
                .collect::<Vec<_>>()
        };
        let (input, near, far) = (row(0), row(59), row(111));
        for (selected, reference, scale) in samplers {
            let run = |f: UpSampler| {
                let mut out = vec![-1; width * scale];
                f(&input, &near, &far, &mut vec![0; width * 2], &mut out);
                out
            };
            assert_eq!(
                run(selected),
                run(reference),
                "width {width}, scale {scale}"
            );
        }
    }
}
