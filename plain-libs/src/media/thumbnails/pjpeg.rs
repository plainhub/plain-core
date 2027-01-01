//! One-eighth JPEG decoding: skip progressive AC scans or consume sequential AC symbols without materializing their values.

mod ac;
mod color;
mod huffman;
use std::sync::Arc;
use ac::AcTable;
use huffman::Codebook;

use crate::jpeg::ycbcr_to_rgb;
use crate::media::thumbnails::scale::Bitmap;
use crate::anyhow::{Result, bail};

// A selected JPEG already spreads its work across the CPU. Let grid
// scans yield between rows without discarding partial coefficients.
// The preview takes the lock only after admission, and never on a DC decode.
pub(super) static PREVIEW: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn yield_to_preview() {
    drop(PREVIEW.lock().unwrap_or_else(|e| e.into_inner()));
}

/// Matches the engine-wide decompression-bomb guard.
const MAX_SOURCE_PIXELS: u64 = 300_000_000;

#[cfg(test)]
thread_local! {
    static DIRECT_444_BLOCKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static LAST_SKIP: std::cell::Cell<(usize, usize)> = const { std::cell::Cell::new((0, 0)) };
    static PIXELS_RECONSTRUCTED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub fn decode_dc_only(path: &std::path::Path) -> Result<Bitmap> {
    let data = std::fs::read(path)?;
    decode_dc_only_bytes(&data)
}

/// Decode a JPEG to its 1/8-scale RGB bitmap using only DC coefficient values.
pub fn decode_dc_only_bytes(data: &[u8]) -> Result<Bitmap> {
    Decoder::new(data)?.decode(false, None)
}

static DC: super::workers::Decodes<(bool, Arc<Vec<u8>>), Bitmap> = super::workers::Decodes::new();

pub(super) fn decode_dc(bytes: &mut Vec<u8>, prefix: bool) -> Option<Bitmap> {
    let data = Arc::new(std::mem::take(bytes));
    match DC.run((prefix, data.clone()), |(prefix, bytes)| {
        Decoder::new(bytes)?.decode(*prefix, None)
    }) {
        Ok(bitmap) => Some(Arc::unwrap_or_clone(bitmap)),
        Err(_) => {
            *bytes = Arc::unwrap_or_clone(data);
            None
        }
    }
}

// ---------------------------------------------------------------------------
// Marker parsing
// ---------------------------------------------------------------------------

#[derive(Clone, Default)]
struct ComponentSpec {
    id: u8,
    sx: u8,
    sy: u8,
    quant_id: u8,
}

#[derive(Clone)]
struct Frame {
    width: u32,
    height: u32,
    comps: Vec<ComponentSpec>,
    hmax: u8,
    vmax: u8,
}

impl Frame {
    fn block_dims(&self, c: usize) -> (usize, usize) {
        let comp = &self.comps[c];
        let bw = (u64::from(self.width) * u64::from(comp.sx)).div_ceil(u64::from(self.hmax) * 8)
            as usize;
        let bh = (u64::from(self.height) * u64::from(comp.sy)).div_ceil(u64::from(self.vmax) * 8)
            as usize;
        (bw.max(1), bh.max(1))
    }
}

/// A DC scan's decode context, captured at SOS time.
struct ScanCtx {
    /// Component indices participating, in scan order.
    comps: Vec<usize>,
    /// DC huffman table id per participating component (parallel to comps).
    tables: Vec<usize>,
    ac_tables: Vec<usize>,
    ah: u8,
    al: u8,
    interleaved: bool,
}

struct Decoder<'a> {
    sequential: bool,
    six_bit_color: bool,
    ac_tables: [Option<std::sync::Arc<AcTable>>; 4],
    data: &'a [u8],
    pos: usize,
    frame: Option<Frame>,
    coefs: Vec<Vec<i16>>,
    quant: [Vec<u16>; 4],
    dc_tables: [Option<HuffTable>; 4],
    restart_interval: usize,
    /// APP14 Adobe transform flag: 0 = RGB, 1/absent = YCbCr.
    rgb_transform: bool,
    #[cfg(test)]
    dc_bytes: usize,
    #[cfg(test)]
    skipped_bytes: usize,
}

impl<'a> Decoder<'a> {
    fn new(data: &'a [u8]) -> Result<Self> {
        if data.len() < 4 || data[0] != 0xFF || data[1] != 0xD8 {
            bail!("not a JPEG stream");
        }
        Ok(Decoder {
            sequential: false,
            six_bit_color: color::native_six_bit_color(),
            ac_tables: [None, None, None, None],
            data,
            pos: 2,
            frame: None,
            coefs: Vec::new(),
            quant: [Vec::new(), Vec::new(), Vec::new(), Vec::new()],
            dc_tables: [None, None, None, None],
            restart_interval: 0,
            rgb_transform: false,
            #[cfg(test)]
            dc_bytes: 0,
            #[cfg(test)]
            skipped_bytes: 0,
        })
    }

    fn decode(mut self, prefix_only: bool, crop: Option<(u32, u32)>) -> Result<Bitmap> {
        // DHT may precede SOF. Only sequential scans need the AC skip tables.
        let mut early_tables = Vec::new();
        let mut saw_dc_scan = false;
        let mut decoded_components = [false; 3];
        let mut color_declared = false;
        #[allow(clippy::while_let_loop)]
        loop {
            let Some((m, seg_start, seg_len)) = self.next_marker() else {
                break; // out of data: reconstruct from what we have
            };
            self.pos = seg_start + seg_len;
            match m {
                0xD9 => break, // EOI
                0xC0 | 0xC2 => {
                    if m == 0xC0 && prefix_only {
                        bail!("sequential scan requires the full file");
                    }
                    self.sequential = m == 0xC0;
                    self.parse_sof(seg_start, seg_len)?;
                    for (start, len) in early_tables.drain(..) {
                        self.parse_dht(start, len)?;
                    }
                }
                0xC4 if self.frame.is_none() => early_tables.push((seg_start, seg_len)),
                0xC4 => self.parse_dht(seg_start, seg_len)?,
                0xDB => self.parse_dqt(seg_start, seg_len)?,
                0xDD => {
                    let s = self.seg(seg_start, seg_len)?;
                    if s.len() < 2 {
                        bail!("short DRI");
                    }
                    self.restart_interval = usize::from(u16::from_be_bytes([s[0], s[1]]));
                }
                0xe0 if self.seg(seg_start, seg_len)?.starts_with(b"JFIF\0") => {
                    color_declared = true;
                }
                0xEE => {
                    // APP14 Adobe: transform flag at payload offset 11.
                    let s = self.seg(seg_start, seg_len)?;
                    if s.len() >= 12 && &s[..5] == b"Adobe" && s[11] <= 1 {
                        color_declared = true;
                        self.rgb_transform |= s[11] == 0;
                    }
                }
                0xDA => match self.parse_sos(seg_start, seg_len)? {
                    Some(ctx) => {
                        if prefix_only {
                            let frame = self.frame.as_ref().unwrap();
                            if ctx.ah != 0
                                || ctx.al != 0
                                || ctx.comps.len() != frame.comps.len()
                                || (frame.comps.len() == 3 && !color_declared)
                            {
                                bail!("incomplete DC or color information in the file header");
                            }
                            // Check the scan boundary before spending CPU on a partial prefix.
                            let start = self.pos;
                            self.skip_scan_payload();
                            if self.data.get(self.pos..self.pos + 2).is_none() {
                                bail!("DC scan extends beyond the file header");
                            }
                            self.pos = start;
                        }
                        if self.sequential {
                            for &component in &ctx.comps {
                                if decoded_components[component] {
                                    bail!("duplicate sequential component scan");
                                }
                                decoded_components[component] = true;
                            }
                        }
                        self.decode_dc_scan(&ctx)?;
                        saw_dc_scan = true;
                        if prefix_only {
                            break;
                        }
                    }
                    None if prefix_only => bail!("expected an initial complete DC scan"),
                    None => {
                        // AC scan: skip its entropy payload byte-wise.
                        #[allow(unused_variables)]
                        let before = self.pos;
                        self.skip_scan_payload();
                        #[cfg(test)]
                        {
                            self.skipped_bytes += self.pos - before;
                        }
                    }
                },
                0xC1 | 0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => {
                    bail!("unsupported JPEG frame marker 0x{m:02X}")
                }
                0xCC => bail!("arithmetic coding (DAC) not supported"),
                _ => {} // APPn/COM/DNL/standalone: skipped by length
            }
        }
        let frame = self
            .frame
            .clone()
            .ok_or_else(|| crate::anyhow::anyhow!("no JPEG frame found"))?;
        if !saw_dc_scan {
            bail!("no DC scan decoded");
        }
        if self.sequential && !decoded_components[..frame.comps.len()].iter().all(|v| *v) {
            bail!("missing sequential component scan");
        }
        let bitmap = self.reconstruct(&frame, crop)?;
        #[cfg(test)]
        {
            LAST_SKIP.set((self.dc_bytes, self.skipped_bytes));
        }
        Ok(bitmap)
    }

    fn seg(&self, start: usize, len: usize) -> Result<&'a [u8]> {
        self.data
            .get(start..start + len)
            .ok_or_else(|| crate::anyhow::anyhow!("segment exceeds buffer"))
    }

    /// Advance to the next marker. Returns `(marker, seg_start, seg_len)`
    /// where seg_start/seg_len cover the parameter bytes (after the 2-byte
    /// length for length-prefixed markers; 0 for standalone markers).
    fn next_marker(&mut self) -> Option<(u8, usize, usize)> {
        let d = self.data;
        let mut i = self.pos;
        while i + 1 < d.len() {
            if d[i] != 0xFF {
                i += 1;
                continue;
            }
            // Fill bytes: repeated 0xFF padding before the marker code.
            let mut j = i + 1;
            while j < d.len() && d[j] == 0xFF {
                j += 1;
            }
            let m = *d.get(j)?;
            i = j - 1;
            if m == 0x00 {
                i += 2; // stuffed byte inside entropy data
                continue;
            }
            if m == 0x01 || (0xD0..=0xD7).contains(&m) || m == 0xD8 {
                return Some((m, j + 1, 0)); // standalone
            }
            let len = usize::from(u16::from_be_bytes([*d.get(j + 1)?, *d.get(j + 2)?]));
            if len < 2 {
                return Some((m, j + 1, 0)); // malformed; treat as standalone
            }
            return Some((m, j + 3, len - 2));
        }
        None
    }

    fn parse_sof(&mut self, start: usize, len: usize) -> Result<()> {
        if self.frame.is_some() {
            bail!("multiple SOF frames");
        }
        let s = self.seg(start, len)?;
        if s.len() < 6 {
            bail!("short SOF2");
        }
        if s[0] != 8 {
            bail!("only 8-bit precision supported");
        }
        let height = u16::from_be_bytes([s[1], s[2]]);
        let width = u16::from_be_bytes([s[3], s[4]]);
        let ncomp = s[5];
        if width == 0 || height == 0 {
            bail!("DNL-height streams not supported");
        }
        if ncomp != 1 && ncomp != 3 {
            bail!("{ncomp}-component JPEG not supported (1 or 3 only)");
        }
        if s.len() < 6 + 3 * ncomp as usize {
            bail!("short SOF2 component list");
        }
        let mut comps = Vec::with_capacity(ncomp as usize);
        for c in 0..ncomp as usize {
            let b = &s[6 + c * 3..];
            let (sx, sy) = (b[1] >> 4, b[1] & 0x0F);
            if sx == 0 || sy == 0 || sx > 4 || sy > 4 {
                bail!("bad sampling factors {sx}x{sy}");
            }
            if b[2] >= 4 {
                bail!("invalid quantization table selector");
            }
            comps.push(ComponentSpec {
                id: b[0],
                sx,
                sy,
                quant_id: b[2],
            });
        }
        let hmax = comps.iter().map(|c| c.sx).max().unwrap();
        let vmax = comps.iter().map(|c| c.sy).max().unwrap();
        if u64::from(width) * u64::from(height) > MAX_SOURCE_PIXELS {
            bail!("source {width}x{height} exceeds pixel guard");
        }
        let frame = Frame {
            width: u32::from(width),
            height: u32::from(height),
            comps,
            hmax,
            vmax,
        };
        self.coefs = (0..frame.comps.len())
            .map(|c| {
                let (bw, bh) = frame.block_dims(c);
                vec![0i16; bw * bh]
            })
            .collect();
        self.frame = Some(frame);
        Ok(())
    }

    fn parse_dqt(&mut self, start: usize, len: usize) -> Result<()> {
        let s = self.seg(start, len)?;
        let mut i = 0;
        while i < s.len() {
            let (pq, tq) = (s[i] >> 4, s[i] & 0x0F);
            if pq != 0 {
                bail!("16-bit quantization tables not supported");
            }
            let Some(t) = s.get(i + 1..i + 65) else {
                bail!("short DQT");
            };
            *self
                .quant
                .get_mut(usize::from(tq))
                .ok_or_else(|| crate::anyhow::anyhow!("invalid quantization table id"))? =
                t.iter().map(|&v| u16::from(v)).collect();
            i += 65;
        }
        Ok(())
    }

    fn parse_dht(&mut self, start: usize, len: usize) -> Result<()> {
        let s = self.seg(start, len)?;
        let mut i = 0;
        while i < s.len() {
            let (class, id) = (s[i] >> 4, s[i] & 0x0F);
            let Some(hdr) = s.get(i + 1..i + 17) else {
                bail!("short DHT");
            };
            let counts: [u8; 16] = hdr.try_into().unwrap();
            let total: usize = counts.iter().map(|&c| c as usize).sum();
            if total == 0 || total > 256 || i + 17 + total > s.len() {
                bail!("bad DHT code count");
            }
            if class == 0 {
                // Only DC tables are needed; AC tables parse+skip.
                let vals = s[i + 17..i + 17 + total].to_vec();
                let table = HuffTable::build(&counts, &vals)?;
                *self
                    .dc_tables
                    .get_mut(usize::from(id))
                    .ok_or_else(|| crate::anyhow::anyhow!("invalid DC table id"))? = Some(table);
            }
            if class == 1 && self.sequential {
                let table = AcTable::shared(&counts, &s[i + 17..i + 17 + total])?;
                *self
                    .ac_tables
                    .get_mut(usize::from(id))
                    .ok_or_else(|| crate::anyhow::anyhow!("invalid AC table id"))? = Some(table);
            }
            i += 17 + total;
        }
        Ok(())
    }

    /// Parse an SOS header. Returns `Some(ctx)` for a DC scan (decode it),
    /// `None` for an AC scan (skip its payload). Positions `self.pos` at
    /// the first entropy byte.
    fn parse_sos(&mut self, start: usize, len: usize) -> Result<Option<ScanCtx>> {
        let Some(frame) = &self.frame else {
            bail!("SOS before JPEG frame");
        };
        let s = self.seg(start, len)?;
        if s.is_empty() {
            bail!("short SOS");
        }
        let ns = s[0] as usize;
        if ns == 0 || ns > frame.comps.len() || s.len() < 1 + ns * 2 + 3 {
            bail!("bad SOS component count");
        }
        let mut comps = Vec::with_capacity(ns);
        let mut tables = Vec::with_capacity(ns);
        let mut ac_tables = Vec::with_capacity(ns);
        for c in 0..ns {
            let cid = s[1 + c * 2];
            let idx = frame
                .comps
                .iter()
                .position(|fc| fc.id == cid)
                .ok_or_else(|| crate::anyhow::anyhow!("SOS references unknown component {cid}"))?;
            if comps.contains(&idx) {
                bail!("duplicate component in scan");
            }
            comps.push(idx);
            ac_tables.push(usize::from(s[2 + c * 2] & 15));
            tables.push(usize::from(s[2 + c * 2] >> 4)); // DC table selector
        }
        let tail = &s[1 + ns * 2..];
        let (ss, se, ah, al) = (tail[0], tail[1], tail[2] >> 4, tail[2] & 0x0F);
        if ss == 0 && (se == 0 || (self.sequential && se == 63 && ah == 0 && al == 0)) {
            if self.sequential
                && (se != 63
                    || ac_tables
                        .iter()
                        .any(|&id| id >= 4 || self.ac_tables[id].is_none()))
            {
                bail!("invalid sequential AC table");
            }
            if tables.iter().any(|&id| id >= self.dc_tables.len()) {
                bail!("invalid DC table selector");
            }
            if ah > 1 || al > 15 {
                bail!("bad DC scan Ah/Al {ah}/{al}");
            }
            Ok(Some(ScanCtx {
                comps,
                tables,
                ac_tables,
                ah,
                al,
                interleaved: ns > 1,
            }))
        } else if ss >= 1 {
            // The 1/8 output is independent of every AC coefficient.
            Ok(None)
        } else {
            bail!("invalid spectral band {ss}..{se}")
        }
    }

    /// Skip entropy bytes until the next marker that is not a stuffed byte
    /// or a restart marker.
    fn skip_scan_payload(&mut self) {
        let d = self.data;
        let mut i = self.pos;
        while i + 1 < d.len() {
            if let Some(word) = d.get(i..i + 8) {
                if !has_ff_byte(u64::from_ne_bytes(word.try_into().unwrap())) {
                    i += 8;
                    continue;
                }
            }
            if d[i] == 0xFF {
                let m = d[i + 1];
                if m != 0x00 && !(0xD0..=0xD7).contains(&m) {
                    break;
                }
                i += 2; // 0xFF00 stuffing or an in-scan restart marker
                continue;
            }
            i += 1;
        }
        self.pos = i.min(d.len().saturating_sub(1));
    }

    // -----------------------------------------------------------------------
    // DC scan decoding
    // -----------------------------------------------------------------------

    fn decode_dc_scan(&mut self, ctx: &ScanCtx) -> Result<()> {
        let frame = self
            .frame
            .as_ref()
            .ok_or_else(|| crate::anyhow::anyhow!("no frame"))?;
        let mut reader = Bits::new(self.data, self.pos);
        let dims: Vec<_> = (0..frame.comps.len())
            .map(|c| frame.block_dims(c))
            .collect();
        let mut pred = [0i32; 3];

        if !self.sequential
            && self.restart_interval == 0
            && ctx.ah == 0
            && ctx.comps == [0, 1, 2]
            && frame
                .comps
                .iter()
                .map(|c| (c.sx, c.sy))
                .eq([(2, 2), (1, 1), (1, 1)])
            && let [luma, cb, cr] = self.coefs.as_mut_slice()
        {
            let tables = &self.dc_tables;
            let table = |i: usize| {
                tables[ctx.tables[i]]
                    .as_ref()
                    .ok_or_else(|| crate::anyhow::anyhow!("missing DC huffman table"))
            };

            decode_420_initial(
                &mut reader,
                [table(0)?, table(1)?, table(2)?],
                ctx.al,
                dims[0].0,
                luma,
                cb,
                cr,
            )?;
        } else if self.sequential
            && ctx.interleaved
            && ctx.comps == [0, 1, 2]
            && (self.restart_interval == 0 || self.restart_interval == dims[1].0)
            && matches!((frame.hmax, frame.vmax), (1, 1) | (2, 2))
            && frame.comps.iter().map(|c| (c.sx, c.sy))
                .eq([(frame.hmax, frame.vmax), (1, 1), (1, 1)])
            && let [y, cb, cr] = self.coefs.as_mut_slice()
        {
            let tables = |i: usize| -> Result<_> {
                let dc = self.dc_tables[ctx.tables[i]]
                    .as_ref()
                    .ok_or_else(|| crate::anyhow::anyhow!("missing DC huffman table"))?;
                let ac = self.ac_tables[ctx.ac_tables[i]].as_deref().unwrap();
                Ok((dc, ac))
            };
            let channels = [tables(0)?, tables(1)?, tables(2)?];
            #[cfg(test)]
            if frame.hmax == 1 {
                DIRECT_444_BLOCKS.set(y.len());
            }
            // Both layouts have one Cb and Cr sample per MCU. Resolve tables
            // once per scan and handle row-aligned restarts once per MCU row.
            let width = dims[1].0;
            let stride = dims[0].0;
            for (row, ((y, cb), cr)) in y.chunks_mut(stride * usize::from(frame.vmax))
                .zip(cb.chunks_mut(width))
                .zip(cr.chunks_mut(width))
                .enumerate()
            {
                yield_to_preview();
                if row != 0 && self.restart_interval != 0 {
                    reader.align_to_byte();
                    if !reader.consume_restart() {
                        bail!("missing DC restart marker");
                    }
                    pred.fill(0);
                }
                let mut sample = |i: usize| -> Result<i16> {
                    let (dc, ac) = channels[i];
                    pred[i] += dc.difference(&mut reader)?;
                    ac.skip(&mut reader)?;
                    Ok(pred[i].clamp(-32768, 32767) as i16)
                };
                if frame.hmax == 1 {
                    for ((y, cb), cr) in y.iter_mut().zip(cb).zip(cr) {
                        *y = sample(0)?;
                        *cb = sample(1)?;
                        *cr = sample(2)?;
                    }
                } else {
                    let (top, bottom) = y.split_at_mut(stride);
                    for (x, (cb, cr)) in cb.iter_mut().zip(cr).enumerate() {
                        // Padded blocks still consume bits and update the DC predictor.
                        let upper = [sample(0)?, sample(0)?];
                        let lower = [sample(0)?, sample(0)?];
                        let start = 2 * x;
                        let count = (stride - start).min(2);
                        top[start..start + count].copy_from_slice(&upper[..count]);
                        if !bottom.is_empty() {
                            bottom[start..start + count].copy_from_slice(&lower[..count]);
                        }
                        *cb = sample(1)?;
                        *cr = sample(2)?;
                    }
                }
            }
        } else if ctx.interleaved {
            let mcus_x = (u64::from(frame.width).div_ceil(u64::from(frame.hmax) * 8)) as usize;
            let mcus_y = (u64::from(frame.height).div_ceil(u64::from(frame.vmax) * 8)) as usize;
            for my in 0..mcus_y {
                if self.sequential {
                    yield_to_preview();
                }
                for mx in 0..mcus_x {
                    let mcu = my * mcus_x + mx;
                    if self.restart_interval > 0
                        && mcu > 0
                        && mcu.is_multiple_of(self.restart_interval)
                    {
                        reader.align_to_byte();
                        if !reader.consume_restart() {
                            bail!("missing DC restart marker");
                        }
                        pred.iter_mut().for_each(|p| *p = 0);
                    }
                    for (si, &c) in ctx.comps.iter().enumerate() {
                        let comp = &frame.comps[c];
                        let (bw, bh) = dims[c];
                        for by in 0..comp.sy as usize {
                            for bx in 0..comp.sx as usize {
                                let (gx, gy) =
                                    (mx * comp.sx as usize + bx, my * comp.sy as usize + by);
                                let v = read_dc_block(
                                    &mut reader,
                                    &self.dc_tables[ctx.tables[si]],
                                    ctx,
                                    &mut pred[c],
                                )?;
                                if self.sequential {
                                    self.ac_tables[ctx.ac_tables[si]]
                                        .as_ref()
                                        .unwrap()
                                        .skip(&mut reader)?;
                                }
                                if gx >= bw || gy >= bh {
                                    continue;
                                }
                                let idx = gy * bw + gx;
                                if ctx.ah > 0 {
                                    self.coefs[c][idx] |= v;
                                } else {
                                    self.coefs[c][idx] = v;
                                }
                            }
                        }
                    }
                }
            }
        } else {
            for (si, &c) in ctx.comps.iter().enumerate() {
                let (bw, bh) = frame.block_dims(c);
                let n = bw * bh;
                for i in 0..n {
                    if self.sequential && i.is_multiple_of(512) {
                        yield_to_preview();
                    }
                    if self.restart_interval > 0 && i > 0 && i.is_multiple_of(self.restart_interval)
                    {
                        reader.align_to_byte();
                        if !reader.consume_restart() {
                            bail!("missing DC restart marker");
                        }
                        pred[c] = 0;
                    }
                    let v = read_dc_block(
                        &mut reader,
                        &self.dc_tables[ctx.tables[si]],
                        ctx,
                        &mut pred[c],
                    )?;
                    if self.sequential {
                        self.ac_tables[ctx.ac_tables[si]]
                            .as_ref()
                            .unwrap()
                            .skip(&mut reader)?;
                    }
                    if ctx.ah > 0 {
                        self.coefs[c][i] |= v;
                    } else {
                        self.coefs[c][i] = v;
                    }
                }
            }
        }
        let end = reader.pos_after();
        #[cfg(test)]
        {
            self.dc_bytes += end.saturating_sub(self.pos);
        }
        self.pos = end;
        Ok(())
    }

    // -----------------------------------------------------------------------
    // Reconstruction: DC grids -> samples -> upsample -> color -> Bitmap
    // -----------------------------------------------------------------------

    fn reconstruct(&self, frame: &Frame, crop: Option<(u32, u32)>) -> Result<Bitmap> {
        let n = frame.comps.len();
        let mut planes: Vec<Vec<u8>> = Vec::with_capacity(n);
        let mut dims: Vec<(usize, usize)> = Vec::with_capacity(n);
        for (c, comp) in frame.comps.iter().enumerate() {
            let (bw, bh) = frame.block_dims(c);
            let q = &self.quant[comp.quant_id as usize];
            if q.is_empty() {
                bail!("missing quantization table");
            }
            // (dc * q + 1024) / 8, clamped — jpeg-decoder's 1x1 IDCT.
            let plane: Vec<u8> = self.coefs[c]
                .iter()
                .map(|&dc| (i32::from(dc) * i32::from(q[0]) + 1024) / 8)
                .map(|v| v.clamp(0, 255) as u8)
                .collect();
            debug_assert_eq!(plane.len(), bw * bh);
            planes.push(plane);
            dims.push((bw, bh));
        }

        let (ow, oh) = dims[0];
        let (w, h) = super::scale::crop_size(ow as u32, oh as u32, crop);
        let (w, h) = (w as usize, h as usize);
        let left = (ow - w) / 2;
        let rounded_columns = if self.six_bit_color {
            (ow / 8).saturating_sub(1) * 8
        } else {
            0
        };
        let top = (oh - h) / 2;
        let mut out = vec![0u8; w * h * 3];
        let mut yrow = vec![0u8; ow];
        let mut cbrow = vec![0u8; ow];
        let mut crrow = vec![0u8; ow];

        for (y, row) in (top..top + h).zip(out.chunks_exact_mut(w * 3)) {
            #[cfg(test)]
            PIXELS_RECONSTRUCTED.set(PIXELS_RECONSTRUCTED.get() + row.len() / 3);
            upsample_row(
                &planes[0],
                dims[0].0,
                dims[0].1,
                y,
                &frame.comps[0],
                frame,
                &mut yrow,
            );

            if n == 3 {
                upsample_row(
                    &planes[1],
                    dims[1].0,
                    dims[1].1,
                    y,
                    &frame.comps[1],
                    frame,
                    &mut cbrow,
                );
                upsample_row(
                    &planes[2],
                    dims[2].0,
                    dims[2].1,
                    y,
                    &frame.comps[2],
                    frame,
                    &mut crrow,
                );
                let samples = yrow[left..left + w]
                    .iter()
                    .zip(&cbrow[left..left + w])
                    .zip(&crrow[left..left + w]);
                for (column, (((&y, &cb), &cr), pixel)) in
                    samples.zip(row.as_chunks_mut::<3>().0).enumerate()
                {
                    *pixel = if self.rgb_transform {
                        [y, cb, cr]
                    } else if left + column < rounded_columns {
                        color::ycbcr_to_rgb_six_bit(y, cb, cr)
                    } else {
                        let (r, g, b) = ycbcr_to_rgb(y, cb, cr);
                        [r, g, b]
                    };
                }
            } else {
                for (&y, pixel) in yrow[left..left + w].iter().zip(row.as_chunks_mut::<3>().0) {
                    *pixel = [y; 3];
                }
            }
        }
        Ok(Bitmap::new_rgb(out, w as u32, h as u32))
    }
}

fn decode_420_initial(
    bits: &mut Bits,
    tables: [&HuffTable; 3],
    shift: u8,
    stride: usize,
    luma: &mut [i16],
    cb: &mut [i16],
    cr: &mut [i16],
) -> Result<()> {
    let mut predictors = [0i32; 3];
    let mut chroma = cb.iter_mut().zip(cr);
    for band in luma.chunks_mut(2 * stride) {
        let (top, bottom) = band.split_at_mut(stride);
        for x in (0..stride).step_by(2) {
            let [y0, y1, y2, y3, blue_delta, red_delta] = bits.differences_420(tables)?;
            let mut sample = |channel: usize, difference: i32| {
                predictors[channel] += difference;
                (predictors[channel] << shift).clamp(-32768, 32767) as i16
            };
            let upper = [sample(0, y0), sample(0, y1)];
            let lower = [sample(0, y2), sample(0, y3)];
            top[x] = upper[0];
            if x + 1 < stride {
                top[x + 1] = upper[1];
            }
            if !bottom.is_empty() {
                bottom[x] = lower[0];
                if x + 1 < stride {
                    bottom[x + 1] = lower[1];
                }
            }
            let (blue, red) = chroma.next().unwrap();
            *blue = sample(1, blue_delta);
            *red = sample(2, red_delta);
        }
    }
    Ok(())
}

/// Decode one DC block value: huffman category + diff (first pass) or one
/// correction bit (refinement pass). Returns the coefficient value to store.
#[inline(always)]
fn read_dc_block(
    reader: &mut Bits,
    table: &Option<HuffTable>,
    ctx: &ScanCtx,
    pred: &mut i32,
) -> Result<i16> {
    if ctx.ah == 0 {
        let table = table
            .as_ref()
            .ok_or_else(|| crate::anyhow::anyhow!("missing DC huffman table"))?;
        let diff = table.difference(reader)?;
        *pred += diff;
        let v = *pred << ctx.al;
        Ok(v.clamp(-32768, 32767) as i16)
    } else {
        // DC refinement: one raw correction bit per block.
        let bit = reader
            .receive(1)
            .ok_or_else(|| crate::anyhow::anyhow!("truncated DC refinement scan"))?
            as i16;
        Ok(bit << ctx.al)
    }
}

/// Produce one upsampled output row for a component, mirroring
/// jpeg-decoder's upsample_row math (copy at 1x, fir at 2x, nearest else).
fn upsample_row(
    plane: &[u8],
    bw: usize,
    bh: usize,
    y: usize,
    comp: &ComponentSpec,
    frame: &Frame,
    out: &mut [u8],
) {
    let ow = out.len();
    let hf = usize::from(frame.hmax / comp.sx.max(1));
    let vf = usize::from(frame.vmax / comp.sy.max(1));
    match (hf, vf) {
        (1, 1) => {
            let src = &plane[y.min(bh - 1) * bw..];
            let n = ow.min(bw);
            out[..n].copy_from_slice(&src[..n]);
        }
        (1, 2) => {
            let center = (y / 2).min(bh - 1);
            let neighbor = if y % 2 == 0 {
                center.saturating_sub(1)
            } else {
                (center + 1).min(bh - 1)
            };
            let center_row = &plane[center * bw..center * bw + ow];
            let neighbor_row = &plane[neighbor * bw..neighbor * bw + ow];
            for ((value, &center), &neighbor) in out.iter_mut().zip(center_row).zip(neighbor_row) {
                *value = ((u16::from(center) * 3 + u16::from(neighbor) + 2) / 4) as u8;
            }
        }
        (2, 1) => h2v1_row(plane, bw, bh, y, out),
        (2, 2) => h2v2_row(plane, bw, bh, y, out),
        _ => {
            // Generic (e.g. 4:1:1): nearest.
            let sy = (y * bh / ow.max(1)).min(bh - 1);
            let src = &plane[sy * bw..(sy + 1) * bw];
            for (x, o) in out.iter_mut().enumerate() {
                *o = src[(x * bw / ow.max(1)).min(bw - 1)];
            }
        }
    }
    // The fir kernels fill exactly 2*bw columns; the luma grid can be wider
    // (ceil rounding). Replicate the last sample into any tail columns.
    if ow > 2 * bw {
        let last = out[2 * bw - 1];
        for o in out.iter_mut().skip(2 * bw) {
            *o = last;
        }
    }
}

/// jpeg-decoder `UpsamplerH2V1`: 3/4 center + 1/4 neighbor.
fn h2v1_row(plane: &[u8], bw: usize, bh: usize, y: usize, out: &mut [u8]) {
    let inp = &plane[y.min(bh - 1) * bw..];
    let ow = out.len();
    if bw == 1 {
        out.fill(inp[0]);
        return;
    }
    let w = ow.min(bw * 2);
    out[0] = inp[0];
    if w > 1 {
        out[1] = ((3 * u32::from(inp[0]) + u32::from(inp[1]) + 2) >> 2) as u8;
    }
    for i in 1..bw - 1 {
        let s = 3 * u32::from(inp[i]) + 2;
        if i * 2 < w {
            out[i * 2] = ((s + u32::from(inp[i - 1])) >> 2) as u8;
        }
        if i * 2 + 1 < w {
            out[i * 2 + 1] = ((s + u32::from(inp[i + 1])) >> 2) as u8;
        }
    }
    if (bw - 1) * 2 < w {
        out[(bw - 1) * 2] = ((3 * u32::from(inp[bw - 1]) + u32::from(inp[bw - 2]) + 2) >> 2) as u8;
    }
    if (bw - 1) * 2 + 1 < w {
        out[(bw - 1) * 2 + 1] = inp[bw - 1];
    }
}

/// jpeg-decoder `UpsamplerH2V2`: even output rows blend the row above, odd
/// rows the row below, combined with a horizontal fir.
fn h2v2_row(plane: &[u8], bw: usize, bh: usize, y: usize, out: &mut [u8]) {
    let ow = out.len();
    let near = (y / 2).min(bh - 1);
    let far = if y.is_multiple_of(2) {
        near.saturating_sub(1)
    } else {
        (near + 1).min(bh - 1)
    };
    let rn = &plane[near * bw..];
    let rf = &plane[far * bw..];
    if bw == 1 {
        let v = ((3 * u32::from(rn[0]) + u32::from(rf[0]) + 2) >> 2) as u8;
        out.fill(v);
        return;
    }
    let w = ow.min(bw * 2);
    let mut t1 = 3 * u32::from(rn[0]) + u32::from(rf[0]);
    out[0] = ((t1 + 2) >> 2) as u8;
    for i in 1..bw {
        let t0 = t1;
        t1 = 3 * u32::from(rn[i]) + u32::from(rf[i]);
        if i * 2 - 1 < w {
            out[i * 2 - 1] = ((3 * t0 + t1 + 8) >> 4) as u8;
        }
        if i * 2 < w {
            out[i * 2] = ((3 * t1 + t0 + 8) >> 4) as u8;
        }
    }
    if bw * 2 - 1 < w {
        out[bw * 2 - 1] = ((t1 + 2) >> 2) as u8;
    }
}

// ---------------------------------------------------------------------------
// Huffman + bit reader
// ---------------------------------------------------------------------------

fn has_ff_byte(word: u64) -> bool {
    (!word).wrapping_sub(0x0101_0101_0101_0101) & word & 0x8080_8080_8080_8080 != 0
}

const PREFIX_BITS: usize = 10;

#[derive(Clone, Copy)]
struct Prefix {
    bits: u8,
    suffix_mask: u16,
    difference: i16,
}

impl Prefix {
    // An unresolved code makes the entire speculative group exceed its 64-bit window.
    const LONG: Self = Self {
        bits: 65,
        suffix_mask: 0,
        difference: 0,
    };

    fn difference(self, rotated: u64) -> i32 {
        i32::from(self.difference) + i32::from(rotated as u16 & self.suffix_mask)
    }
}

struct HuffTable {
    fast: [Prefix; 1 << PREFIX_BITS],
    codes: Codebook,
}

impl HuffTable {
    fn build(counts: &[u8; 16], values: &[u8]) -> Result<Self> {
        let codes = Codebook::new(counts, values)?;
        let mut fast = [Prefix::LONG; 1 << PREFIX_BITS];
        for (code, len, category) in codes.entries() {
            let len = usize::from(len);
            if len > PREFIX_BITS {
                continue;
            }
            let category = usize::from(category);
            let start = usize::from(code) << (PREFIX_BITS - len);
            let span = 1usize << (PREFIX_BITS - len);
            for (suffix, entry) in fast[start..start + span].iter_mut().enumerate() {
                if category == 0 {
                    *entry = Prefix {
                        bits: len as u8,
                        suffix_mask: 0,
                        difference: 0,
                    };
                } else if len < PREFIX_BITS && category <= 15 {
                    let known = category.min(PREFIX_BITS - len);
                    let missing = category - known;
                    let magnitude = (suffix >> (PREFIX_BITS - len - known)) << missing;
                    *entry = Prefix {
                        bits: (len + category) as u8,
                        suffix_mask: (1 << missing) - 1,
                        difference: extend(magnitude as i32, category as u32) as i16,
                    };
                }
            }
        }
        Ok(Self { fast, codes })
    }

    #[inline(always)]
    fn difference(&self, bits: &mut Bits) -> Result<i32> {
        let prefix = self.fast[bits.peek_prefix()];
        if prefix.bits != Prefix::LONG.bits {
            while bits.cnt < i32::from(prefix.bits) {
                bits.refill()
                    .ok_or_else(|| crate::anyhow::anyhow!("truncated DC difference"))?;
            }
            let value = prefix.difference(bits.cur.rotate_left(u32::from(prefix.bits)));
            bits.consume(u32::from(prefix.bits));
            return Ok(value);
        }
        let category = self.codes.symbol(bits)?;
        if category == 0 {
            return Ok(0);
        }
        let magnitude = bits
            .receive(u32::from(category))
            .ok_or_else(|| crate::anyhow::anyhow!("truncated DC diff"))?;
        Ok(extend(magnitude as i32, u32::from(category)))
    }
}

/// JPEG entropy bit reader with 0xFF00 unstuffing and marker detection.
struct Bits<'a> {
    data: &'a [u8],
    pos: usize,
    /// Bits left-aligned at the top of `cur`.
    cur: u64,
    cnt: i32,
}

impl<'a> Bits<'a> {
    fn new(data: &'a [u8], pos: usize) -> Self {
        Bits {
            data,
            pos,
            cur: 0,
            cnt: 0,
        }
    }

    fn differences_420(&mut self, tables: [&HuffTable; 3]) -> Result<[i32; 6]> {
        if let Some(values) = self.try_420_window(tables) {
            return Ok(values);
        }
        let [y, cb, cr] = tables;
        Ok([
            y.difference(self)?,
            y.difference(self)?,
            y.difference(self)?,
            y.difference(self)?,
            cb.difference(self)?,
            cr.difference(self)?,
        ])
    }

    fn try_420_window(&mut self, [y, cb, cr]: [&HuffTable; 3]) -> Option<[i32; 6]> {
        let bytes = self.data.get(self.pos..self.pos + 8)?;
        let word = u64::from_be_bytes(bytes.try_into().unwrap());
        if has_ff_byte(word) {
            return None;
        }
        let mut window = self.cur | (word >> self.cnt);
        let mut used = 0;
        let mut read = |table: &HuffTable| {
            let prefix = table.fast[(window >> (64 - PREFIX_BITS)) as usize];
            used += i32::from(prefix.bits);
            window = window.rotate_left(u32::from(prefix.bits));
            prefix.difference(window)
        };
        let values = [read(y), read(y), read(y), read(y), read(cb), read(cr)];
        if used > 64 {
            return None;
        }
        if used <= self.cnt {
            self.consume(used as u32);
        } else {
            let bytes_used = (used - self.cnt + 7) / 8;
            self.pos += bytes_used as usize;
            self.cnt += 8 * bytes_used - used;
            // The final byte may extend past the speculative window.
            self.cur = (u64::from(self.data[self.pos - 1]) << 56) << (8 - self.cnt);
        }
        Some(values)
    }

    fn fetch_byte(&mut self) -> Option<u8> {
        let &b = self.data.get(self.pos)?;
        if b == 0xFF {
            match self.data.get(self.pos + 1) {
                Some(&0x00) => {
                    self.pos += 2;
                    Some(0xFF)
                }
                _ => None, // marker: stop without consuming
            }
        } else {
            self.pos += 1;
            Some(b)
        }
    }

    fn bit(&mut self) -> Option<u32> {
        if self.cnt == 0 {
            self.cur = u64::from(self.fetch_byte()?) << 56;
            self.cnt = 8;
        }
        let b = (self.cur >> 63) as u32;
        self.cur <<= 1;
        self.cnt -= 1;
        Some(b)
    }

    fn receive(&mut self, n: u32) -> Option<u32> {
        if n == 0 {
            return Some(0);
        }
        if n > 16 {
            return None;
        }
        while self.cnt < n as i32 {
            self.refill()?;
        }
        let value = (self.cur >> (64 - n)) as u32;
        self.consume(n);
        Some(value)
    }

    fn consume(&mut self, n: u32) {
        self.cur <<= n;
        self.cnt -= n as i32;
    }

    fn refill(&mut self) -> Option<()> {
        if self.cnt <= 16 && let Some(bytes) = self.data.get(self.pos..self.pos + 8) {
            let word = u64::from_be_bytes(bytes.try_into().unwrap());
            if !has_ff_byte(word) {
                self.cur |= (word >> 16) << (16 - self.cnt);
                self.cnt += 48;
                self.pos += 6;
                return Some(());
            }
        }
        if let Some(bytes) = self.data.get(self.pos..self.pos + 4) {
            let word = u32::from_be_bytes(bytes.try_into().unwrap());
            let inverted = !word;
            if inverted.wrapping_sub(0x0101_0101) & word & 0x8080_8080 == 0 {
                self.cur |= u64::from(word) << (32 - self.cnt);
                self.cnt += 32;
                self.pos += 4;
                return Some(());
            }
        }
        self.cur |= u64::from(self.fetch_byte()?) << (56 - self.cnt);
        self.cnt += 8;
        Some(())
    }

    fn peek_prefix(&mut self) -> usize {
        while self.cnt < PREFIX_BITS as i32 {
            if self.refill().is_none() {
                let padding = (1 << (PREFIX_BITS as i32 - self.cnt)) - 1;
                return (self.cur >> (64 - PREFIX_BITS)) as usize | padding;
            }
        }
        (self.cur >> (64 - PREFIX_BITS)) as usize
    }

    /// Discard bits to the byte boundary and rewind whole unconsumed bytes
    /// (used at restart markers).
    fn align_to_byte(&mut self) {
        self.pos = self.pos_after();
        self.cur = 0;
        self.cnt = 0;
    }

    /// After the reader stopped at a marker at a restart boundary: consume
    /// the RSTn marker and resume. Returns false when none follows.
    fn consume_restart(&mut self) -> bool {
        if self.data.get(self.pos) != Some(&0xFF) {
            return false;
        }
        let m = self.data.get(self.pos + 1).copied().unwrap_or(0);
        if (0xD0..=0xD7).contains(&m) {
            self.pos += 2;
            self.cur = 0;
            self.cnt = 0;
            true
        } else {
            false
        }
    }

    /// Stream position after the last consumed bit (whole unconsumed bytes
    /// held in `cur` are rewound).
    fn pos_after(&self) -> usize {
        let mut pos = self.pos;
        for _ in 0..self.cnt / 8 {
            pos -= 1;
            if self.data[pos] == 0 && pos > 0 && self.data[pos - 1] == 0xff {
                pos -= 1;
            }
        }
        pos
    }
}

/// JPEG `Extend`: map an n-bit magnitude to its signed value.
fn extend(v: i32, n: u32) -> i32 {
    if v < (1 << (n - 1)) {
        v - (1 << n) + 1
    } else {
        v
    }
}

#[cfg(test)]
#[path = "../../../../tests/plain-libs/unit/media/thumbnails/pjpeg.rs"]
mod tests;
