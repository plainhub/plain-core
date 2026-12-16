// Adapted from oxideav-mpeg4video 0.1.12 for decoding (see SOURCE.json).
use crate::media::video_coding::mpeg4::bitreader::{BackwardBitReader, BitReader};
use crate::media::video_coding::mpeg4::rvlc_arbitration::{RvlcArbitration, RvlcArbitrationInput};
use crate::media::video_coding::mpeg4::texture::{
    AcEvent, TcoefTable, TextureParseError, decode_ac_event_rvlc, decode_ac_event_rvlc_reverse,
};
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MbBlockLayout {
    pub blocks: Vec<TcoefTable>,
}
impl MbBlockLayout {
    pub fn empty() -> Self {
        Self { blocks: Vec::new() }
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveredMb {
    pub blocks: Vec<Vec<AcEvent>>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RvlcRecovery {
    Clean {
        mbs: Vec<RecoveredMb>,
    },
    Recovered {
        arbitration: RvlcArbitration,
        forward: Vec<RecoveredMb>,
        backward: Vec<RecoveredMb>,
    },
}
impl RvlcRecovery {
    pub fn stitch(
        &self,
        total_mbs: usize,
        mut is_intra: impl FnMut(usize) -> bool,
    ) -> Vec<Option<RecoveredMb>> {
        match self {
            RvlcRecovery::Clean { mbs } => mbs.iter().cloned().map(Some).collect(),
            RvlcRecovery::Recovered {
                arbitration,
                forward,
                backward,
            } => {
                let keep_front = arbitration.keep_front.min(total_mbs);
                let keep_back = arbitration.keep_back.min(total_mbs);
                let back_start = total_mbs.saturating_sub(keep_back).max(keep_front);
                let mut out: Vec<Option<RecoveredMb>> = Vec::with_capacity(total_mbs);
                for i in 0..total_mbs {
                    if is_intra(i) {
                        out.push(None);
                        continue;
                    }
                    if i < keep_front {
                        out.push(forward.get(i).cloned());
                    } else if i >= back_start {
                        let off = total_mbs.saturating_sub(backward.len());
                        out.push(backward.get(i.saturating_sub(off)).cloned());
                    } else {
                        out.push(None);
                    }
                }
                out
            }
        }
    }
}
fn forward_block(
    br: &mut BitReader<'_>,
    table: TcoefTable,
) -> Result<Vec<AcEvent>, TextureParseError> {
    let mut events = Vec::new();
    loop {
        let ev = decode_ac_event_rvlc(br, table)?;
        let last = ev.last;
        events.push(ev);
        let coeff_count: u64 = events.iter().map(|e| u64::from(e.run) + 1).sum();
        if coeff_count > 64 {
            return Err(TextureParseError::InvalidTcoef { window: 0 });
        }
        if last {
            return Ok(events);
        }
    }
}
fn backward_event(
    br: &mut BackwardBitReader<'_>,
    table: TcoefTable,
) -> Result<AcEvent, TextureParseError> {
    decode_ac_event_rvlc_reverse(br, table)
}
pub fn recover_video_packet_dct(
    data: &[u8],
    start_bit: usize,
    end_bit: usize,
    layouts: &[MbBlockLayout],
) -> Result<RvlcRecovery, TextureParseError> {
    let total_mbs = layouts.len();
    let mut fwd = BitReader::new(data);
    fwd.skip_bits(start_bit)
        .map_err(|_| TextureParseError::Truncated)?;
    let mut forward_mbs: Vec<RecoveredMb> = Vec::new();
    let mut forward_mb_bits: Vec<i64> = Vec::new();
    let mut forward_error = false;
    for layout in layouts.iter() {
        if fwd.bit_position() > end_bit {
            forward_error = true;
            break;
        }
        let mut blocks: Vec<Vec<AcEvent>> = Vec::with_capacity(layout.blocks.len());
        let mut mb_ok = true;
        for &table in &layout.blocks {
            match forward_block(&mut fwd, table) {
                Ok(ev) => blocks.push(ev),
                Err(_) => {
                    mb_ok = false;
                    break;
                }
            }
        }
        if !mb_ok || fwd.bit_position() > end_bit {
            forward_error = true;
            break;
        }
        forward_mbs.push(RecoveredMb { blocks });
        forward_mb_bits.push((fwd.bit_position() - start_bit) as i64);
    }
    let l1 = forward_mb_bits.last().copied().unwrap_or(0);
    let n1 = forward_mbs.len();
    if !forward_error && n1 == total_mbs {
        return Ok(RvlcRecovery::Clean { mbs: forward_mbs });
    }
    let mut back = BackwardBitReader::new(data, start_bit, end_bit);
    let mut backward_mbs_rev: Vec<RecoveredMb> = Vec::new();
    let mut backward_mb_bits_rev: Vec<i64> = Vec::new();
    let mut backward_error: Option<TextureParseError> = None;
    'mbs: for layout in layouts.iter().rev() {
        let mut mb_blocks_rev: Vec<Vec<AcEvent>> = Vec::with_capacity(layout.blocks.len());
        for _ in 0..layout.blocks.len() {
            let mut run_rev: Vec<AcEvent> = Vec::new();
            match backward_event(&mut back, layout_block_table(layout, &mb_blocks_rev)) {
                Ok(ev) if !ev.last => {
                    backward_error = Some(TextureParseError::Truncated);
                    break 'mbs;
                }
                Ok(ev) => run_rev.push(ev),
                Err(e) => {
                    backward_error = Some(e);
                    break 'mbs;
                }
            }
            loop {
                if back.remaining_bits() == 0 {
                    break;
                }
                let mut probe = back_clone(&back);
                match backward_event(&mut probe, layout_block_table(layout, &mb_blocks_rev)) {
                    Ok(ev) if !ev.last => {
                        let consumed =
                            backward_event(&mut back, layout_block_table(layout, &mb_blocks_rev))
                                .expect("re-decode of peeked event must succeed");
                        run_rev.push(consumed);
                    }
                    _ => break, // LAST or error → end of this block.
                }
            }
            run_rev.reverse();
            mb_blocks_rev.push(run_rev);
        }
        mb_blocks_rev.reverse();
        backward_mbs_rev.push(RecoveredMb {
            blocks: mb_blocks_rev,
        });
        backward_mb_bits_rev.push((end_bit - back.bit_position()) as i64);
    }
    if backward_mbs_rev.is_empty() {
        if let Some(e) = backward_error {
            return Err(e);
        }
        return Err(TextureParseError::Truncated);
    }
    let l2 = backward_mb_bits_rev.last().copied().unwrap_or(0);
    let n2 = backward_mbs_rev.len();
    let mut backward_mbs = backward_mbs_rev;
    backward_mbs.reverse();
    let l = (end_bit - start_bit) as i64;
    let input = RvlcArbitrationInput {
        total_mbs,
        total_bits: l,
        forward_bits: l1,
        backward_bits: l2,
        forward_complete_mbs: n1.min(total_mbs.saturating_sub(1)),
        backward_complete_mbs: n2.min(total_mbs.saturating_sub(1)),
        forward_mb_bits,
        backward_mb_bits: backward_mb_bits_rev,
    };
    let arbitration = RvlcArbitration::select(&input);
    Ok(RvlcRecovery::Recovered {
        arbitration,
        forward: forward_mbs,
        backward: backward_mbs,
    })
}

pub fn recovered_inter_macroblock(
    rec: &RecoveredMb,
    coded: [bool; 6],
    ctx: crate::media::video_coding::mpeg4::block::MacroblockTextureContext,
    quant_matrix: &[[u8; 8]; 8],
) -> Option<crate::media::video_coding::mpeg4::block::InterMacroblock> {
    use crate::media::video_coding::mpeg4::block::{
        InterMacroblock, block_component, inter_block_from_events,
    };
    if rec.blocks.len() != coded.iter().filter(|&&c| c).count() {
        return None;
    }
    let mut blocks: [[[i32; 8]; 8]; 6] = [[[0i32; 8]; 8]; 6];
    let mut next_run = 0usize;
    for (i, block) in blocks.iter_mut().enumerate() {
        if !coded[i] {
            continue; // uncoded → all-zero residual block
        }
        let events = &rec.blocks[next_run];
        next_run += 1;
        *block = inter_block_from_events(events, ctx, quant_matrix, block_component(i)).ok()?;
    }
    let mut luma = [[0i32; 16]; 16];
    const LUMA_OFFSETS: [(usize, usize); 4] = [(0, 0), (0, 8), (8, 0), (8, 8)];
    for (b, &(row_off, col_off)) in LUMA_OFFSETS.iter().enumerate() {
        for y in 0..8 {
            for x in 0..8 {
                luma[row_off + y][col_off + x] = blocks[b][y][x];
            }
        }
    }
    Some(InterMacroblock {
        luma,
        cb: blocks[4],
        cr: blocks[5],
    })
}

pub fn texture_region_end(data: &[u8], from_bit: usize, marker_zeros: usize) -> usize {
    let bit_at = |pos: usize| -> u8 { (data[pos / 8] >> (7 - (pos % 8))) & 1 };
    let total_bits = data.len() * 8;
    let mut marker_bit = total_bits;
    let first_byte = from_bit.div_ceil(8);
    'bytes: for byte in first_byte..data.len() {
        let start = byte * 8;
        if start + marker_zeros + 1 > total_bits {
            break;
        }
        for k in 0..marker_zeros {
            if bit_at(start + k) != 0 {
                continue 'bytes;
            }
        }
        if bit_at(start + marker_zeros) == 1 {
            marker_bit = start;
            break;
        }
    }
    let mut end = marker_bit;
    while end > from_bit && bit_at(end - 1) == 1 {
        end -= 1;
    }
    if end > from_bit && bit_at(end - 1) == 0 {
        end -= 1;
    }
    end
}
fn layout_block_table(layout: &MbBlockLayout, already: &[Vec<AcEvent>]) -> TcoefTable {
    let n = layout.blocks.len();
    let idx = n.saturating_sub(1 + already.len());
    layout.blocks.get(idx).copied().unwrap_or(TcoefTable::Inter)
}
fn back_clone<'a>(br: &BackwardBitReader<'a>) -> BackwardBitReader<'a> {
    br.clone()
}
