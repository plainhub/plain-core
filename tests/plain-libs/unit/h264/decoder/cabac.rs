use super::*;

#[test]
fn decision_boundaries_match_bitwise_renormalization() {
    let mut ctx = [0; 512];
    for range in 256..=510 {
        for state in 0..128u8 {
            let index = usize::from(state >> 1);
            let lps = u32::from(RANGE_LPS[index][(range >> 6) as usize & 3]);
            let mps = range - lps;
            let boundary = u64::from(mps) << OFF;
            for (low, rare) in [(boundary - 1, false), (boundary, true)] {
                let mut engine = Engine {
                    range,
                    low,
                    cnt: 24,
                    byte_pos: 0,
                };
                ctx[105] = state;
                let bin = engine.decode_decision(&[], &mut ctx, 105);
                let mut expected = if rare { lps } else { mps };
                let mut offset = if rare { low - boundary } else { low };
                let mut bits = 24;
                while expected < 256 {
                    expected *= 2;
                    offset *= 2;
                    bits -= 1;
                }
                assert_eq!(
                    (engine.range, engine.low, engine.cnt),
                    (expected, offset, bits)
                );
                assert_eq!(bin, u32::from(state & 1) ^ u32::from(rare));
                assert_eq!(ctx[105] >> 1, STATE_TRANS[index][usize::from(!rare)]);
                assert_eq!(ctx[105] & 1, (state & 1) ^ u8::from(rare && index == 0));
            }
        }
    }
}

#[test]
fn decision_table_contains_the_lps_shift() {
    for (index, row) in RANGE_LPS.iter().enumerate() {
        for (column, &range) in row.iter().enumerate() {
            for mps in 0..=1 {
                let entry = FUSED[column * 256 + index * 2 + mps];
                assert_eq!(entry >> 24, range.leading_zeros() + 1);
            }
        }
    }
}
