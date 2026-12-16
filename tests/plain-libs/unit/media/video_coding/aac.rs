use super::*;

fn decode(data: &[u8], wide: bool) -> Vec<f64> {
    let mut pos = 0;
    let mut read = |n: usize| {
        let mut x = 0usize;
        for _ in 0..n {
            x = x * 2 + ((data[pos / 8] >> (7 - pos % 8)) & 1) as usize;
            pos += 1;
        }
        x
    };
    assert_eq!(read(7), 0);
    let gain = read(8) as f64;
    assert_eq!(read(4), 0);
    let bands = read(6);
    assert_eq!(bands, if wide { 43 } else { 40 });
    assert_eq!(read(1), 0);
    assert_eq!(read(4), 11);
    assert_eq!(read(5), 31);
    assert_eq!(read(5) + 31, bands);
    assert_eq!(read(bands + 3), 0);
    let mut c = vec![];
    while c.len() < 1024 {
        let mut bits = 0;
        let mut len = 0;
        let value = loop {
            len += 1;
            bits = bits * 2 + read(1) as u16;
            if let Some(k) = HCOD11.iter().position(|v| *v == (len, bits)) {
                break k;
            }
            assert!(len < 13);
        };
        let mut q = [value / 17, value % 17];
        let neg = q.map(|v| v != 0 && read(1) != 0);
        for i in 0..2 {
            if q[i] == 16 {
                let mut n = 4;
                while read(1) != 0 {
                    n += 1;
                }
                q[i] = (1 << n) + read(n);
            }
            assert!(q[i] <= 8191);
            c.push(
                (if neg[i] { -1. } else { 1. })
                    * (q[i] as f64).powf(4. / 3.)
                    * 2f64.powf((gain - 100.) / 4.),
            );
        }
    }
    assert_eq!(read(3), 7);
    assert_eq!(pos.div_ceil(8), data.len());
    (0..2048)
        .map(|i| {
            let angle = PI * (i as f64 + 512.5) / 1024.;
            c.iter()
                .enumerate()
                .map(|(k, v)| v * (angle * (k as f64 + 0.5)).cos())
                .sum::<f64>()
                / 512.
                * (PI * (i as f64 + 0.5) / 2048.).sin()
        })
        .collect()
}
#[test]
fn mono_aac_round_trip_recovers_signal_after_encoder_delay() {
    for wide in [false, true] {
        let mut e = Aac::new(wide);
        let x: [i16; 1024] = std::array::from_fn(|j| (12000.0 * (j as f64 * 0.2345).sin()) as i16);
        let a = decode(&e.encode(&x), wide);
        let b = decode(&e.encode(&[0; 1024]), wide);
        let mse = x
            .iter()
            .enumerate()
            .map(|(i, &v)| (v as f64 - a[1024 + i] - b[i]).powi(2))
            .sum::<f64>()
            / 1024.;

        assert!(mse.sqrt() < 300.);
    }
}
