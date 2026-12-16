// Adapted from oxideav-mpeg4video 0.1.12 for decoding (see SOURCE.json).
use crate::media::video_coding::mpeg4::bitreader::{BitReader, BitReaderError};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]

pub enum DcComponent {
    Luminance,
    Chrominance,
}
impl DcComponent {
    pub fn from_block_index(i: usize) -> Self {
        if i < 4 {
            DcComponent::Luminance
        } else {
            DcComponent::Chrominance
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]

pub struct IntraDcDifferential {
    pub size: u8,
    pub differential: i32,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum TextureParseError {
    Truncated,
    InvalidDcSize { window: u16 },
    MarkerBitMissing,
    InvalidTcoef { window: u16 },
    EscapeMarkerBitMissing,
    ReservedEscapeLevel,
    RvlcEscapeDelimiterMissing { window: u8 },
    RvlcEscapeOpenerMissing { window: u8 },
}
impl core::fmt::Display for TextureParseError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            TextureParseError::Truncated => write!(f, "intra DC field truncated"),
            TextureParseError::InvalidDcSize { window } => {
                write!(
                    f,
                    "invalid dct_dc_size prefix (next-13-bits = 0b{window:013b})"
                )
            }
            TextureParseError::MarkerBitMissing => {
                write!(f, "dct_dc marker_bit was 0 (expected 1)")
            }
            TextureParseError::InvalidTcoef { window } => {
                write!(f, "invalid Tcoef prefix (next-13-bits = 0b{window:013b})")
            }
            TextureParseError::EscapeMarkerBitMissing => {
                write!(f, "Type-3 escape marker_bit was 0 (expected 1)")
            }
            TextureParseError::ReservedEscapeLevel => {
                write!(f, "Type-3 escape LEVEL was a reserved value (0 or -2048)")
            }
            TextureParseError::RvlcEscapeDelimiterMissing { window } => {
                write!(
                    f,
                    "Type-5 escape closing delimiter was 0b{window:04b} (expected 0b0000)"
                )
            }
            TextureParseError::RvlcEscapeOpenerMissing { window } => {
                write!(
                    f,
                    "backward Type-5 escape opener was 0b{window:05b} (expected 0b10000)"
                )
            }
        }
    }
}
impl std::error::Error for TextureParseError {}
impl From<BitReaderError> for TextureParseError {
    fn from(_: BitReaderError) -> Self {
        TextureParseError::Truncated
    }
}
const DC_SIZE_LUMINANCE: &[(u16, u8, u8)] = &[
    (0b011, 3, 0),
    (0b11, 2, 1),
    (0b10, 2, 2),
    (0b010, 3, 3),
    (0b001, 3, 4),
    (0b0001, 4, 5),
    (0b00001, 5, 6),
    (0b000001, 6, 7),
    (0b0000001, 7, 8),
    (0b00000001, 8, 9),
    (0b000000001, 9, 10),
    (0b0000000001, 10, 11),
    (0b00000000001, 11, 12),
];
const DC_SIZE_CHROMINANCE: &[(u16, u8, u8)] = &[
    (0b11, 2, 0),
    (0b10, 2, 1),
    (0b01, 2, 2),
    (0b001, 3, 3),
    (0b0001, 4, 4),
    (0b00001, 5, 5),
    (0b000001, 6, 6),
    (0b0000001, 7, 7),
    (0b00000001, 8, 8),
    (0b000000001, 9, 9),
    (0b0000000001, 10, 10),
    (0b00000000001, 11, 11),
    (0b000000000001, 12, 12),
];
fn match_dc_size(table: &[(u16, u8, u8)], window: u16, window_len: u8) -> Option<(u8, u8)> {
    for &(code, len, size) in table {
        if len <= window_len {
            let shift = window_len - len;
            if (window >> shift) == code {
                return Some((len, size));
            }
        }
    }
    None
}
fn decode_differential(size: u8, additional: u32) -> i32 {
    if size == 0 {
        return 0;
    }
    let half_range: i64 = 1i64 << (size - 1);
    let additional = additional as i64;
    let value = if additional >= half_range {
        additional
    } else {
        (additional + 1) - (2 * half_range)
    };
    value as i32
}

pub fn decode_intra_dc(
    br: &mut BitReader<'_>,
    component: DcComponent,
) -> Result<IntraDcDifferential, TextureParseError> {
    let table = match component {
        DcComponent::Luminance => DC_SIZE_LUMINANCE,
        DcComponent::Chrominance => DC_SIZE_CHROMINANCE,
    };
    let avail = br.remaining_bits().min(13) as u8;
    if avail == 0 {
        return Err(TextureParseError::Truncated);
    }
    let window = br.next_bits(avail as usize)? as u16;
    let (code_len, size) =
        match_dc_size(table, window, avail).ok_or(TextureParseError::InvalidDcSize { window })?;
    br.skip_bits(code_len as usize)?;
    let differential = if size == 0 {
        0
    } else {
        let additional = br.read_bits(size as usize)?;
        let value = decode_differential(size, additional);
        if size > 8 && !br.read_bool()? {
            return Err(TextureParseError::MarkerBitMissing);
        }
        value
    };
    Ok(IntraDcDifferential { size, differential })
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]

pub enum TcoefTable {
    Intra,
    Inter,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]

pub struct AcEvent {
    pub last: bool,
    pub run: u32,
    pub level: i32,
}
const TCOEF_ESCAPE_CODE: u32 = 0b000_0011;
const TCOEF_ESCAPE_LEN: u8 = 7;
include!("tcoef_tables.rs");
include!("rvlc_tables.rs");
const RVLC_ESCAPE_OPEN: u32 = 0b00001;
const RVLC_ESCAPE_OPEN_LEN: u8 = 5;
fn lmax_intra(last: bool, run: u32) -> Option<i32> {
    match (last, run) {
        (false, 0) => Some(27),
        (false, 1) => Some(10),
        (false, 2) => Some(5),
        (false, 3) => Some(4),
        (false, 4..=7) => Some(3),
        (false, 8..=9) => Some(2),
        (false, 10..=14) => Some(1),
        (true, 0) => Some(8),
        (true, 1) => Some(3),
        (true, 2..=6) => Some(2),
        (true, 7..=20) => Some(1),
        _ => None,
    }
}
fn lmax_inter(last: bool, run: u32) -> Option<i32> {
    match (last, run) {
        (false, 0) => Some(12),
        (false, 1) => Some(6),
        (false, 2) => Some(4),
        (false, 3..=6) => Some(3),
        (false, 7..=10) => Some(2),
        (false, 11..=26) => Some(1),
        (true, 0) => Some(3),
        (true, 1) => Some(2),
        (true, 2..=40) => Some(1),
        _ => None,
    }
}
fn rmax_intra(last: bool, level: i32) -> Option<u32> {
    match (last, level) {
        (false, 1) => Some(14),
        (false, 2) => Some(9),
        (false, 3) => Some(7),
        (false, 4) => Some(3),
        (false, 5) => Some(2),
        (false, 6..=10) => Some(1),
        (false, 11..=27) => Some(0),
        (true, 1) => Some(20),
        (true, 2) => Some(6),
        (true, 3) => Some(1),
        (true, 4..=8) => Some(0),
        _ => None,
    }
}
fn rmax_inter(last: bool, level: i32) -> Option<u32> {
    match (last, level) {
        (false, 1) => Some(26),
        (false, 2) => Some(10),
        (false, 3) => Some(6),
        (false, 4) => Some(2),
        (false, 5..=6) => Some(1),
        (false, 7..=12) => Some(0),
        (true, 1) => Some(40),
        (true, 2) => Some(1),
        (true, 3) => Some(0),
        _ => None,
    }
}
const TCOEF_LUT_BITS: u8 = 12;
fn tcoef_lut(kind: TcoefTable) -> &'static [u32; 1 << TCOEF_LUT_BITS] {
    use std::sync::OnceLock;
    static INTRA: OnceLock<Box<[u32; 1 << TCOEF_LUT_BITS]>> = OnceLock::new();
    static INTER: OnceLock<Box<[u32; 1 << TCOEF_LUT_BITS]>> = OnceLock::new();
    let (cell, table) = match kind {
        TcoefTable::Intra => (&INTRA, TCOEF_INTRA),
        TcoefTable::Inter => (&INTER, TCOEF_INTER),
    };
    cell.get_or_init(|| {
        let mut lut = Box::new([0u32; 1 << TCOEF_LUT_BITS]);
        for &(code, len, last, run, level) in table {
            debug_assert!((1..=TCOEF_LUT_BITS).contains(&len));
            let free = TCOEF_LUT_BITS - len;
            let packed = u32::from(len)
                | u32::from(last) << 4
                | u32::from(run) << 5
                | u32::from(level) << 11;
            let first = (code << free) as usize;
            for slot in &mut lut[first..first + (1usize << free)] {
                *slot = packed;
            }
        }
        lut
    })
}
#[inline]
fn match_tcoef_lut(kind: TcoefTable, window: u32, window_len: u8) -> Option<(u8, bool, u32, i32)> {
    let index = if window_len >= TCOEF_LUT_BITS {
        window >> (window_len - TCOEF_LUT_BITS)
    } else {
        window << (TCOEF_LUT_BITS - window_len)
    };
    let packed = tcoef_lut(kind)[index as usize];
    let len = (packed & 15) as u8;
    if packed == 0 || len > window_len {
        return None;
    }
    Some((
        len,
        (packed >> 4) & 1 != 0,
        (packed >> 5) & 63,
        (packed >> 11) as i32,
    ))
}
fn decode_tcoef_vlc(
    br: &mut BitReader<'_>,
    table: TcoefTable,
) -> Result<(bool, u32, i32), TextureParseError> {
    let avail = br.remaining_bits().min(13) as u8;
    if avail == 0 {
        return Err(TextureParseError::Truncated);
    }
    let window = br.next_bits(avail as usize)?;
    let (code_len, last, run, level) =
        match_tcoef_lut(table, window, avail).ok_or(TextureParseError::InvalidTcoef {
            window: window as u16,
        })?;
    br.skip_bits(code_len as usize)?;
    let sign_negative = br.read_bool()?;
    let signed = if sign_negative { -level } else { level };
    Ok((last, run, signed))
}

pub fn decode_ac_event(
    br: &mut BitReader<'_>,
    table_kind: TcoefTable,
) -> Result<AcEvent, TextureParseError> {
    let avail = br.remaining_bits().min(TCOEF_ESCAPE_LEN as usize) as u8;
    if avail == 0 {
        return Err(TextureParseError::Truncated);
    }
    let is_escape =
        avail == TCOEF_ESCAPE_LEN && br.next_bits(TCOEF_ESCAPE_LEN as usize)? == TCOEF_ESCAPE_CODE;
    if !is_escape {
        let (last, run, level) = decode_tcoef_vlc(br, table_kind)?;
        return Ok(AcEvent { last, run, level });
    }
    br.skip_bits(TCOEF_ESCAPE_LEN as usize)?;
    if !br.read_bool()? {
        let (last, run, level) = decode_tcoef_vlc(br, table_kind)?;
        let lmax = match table_kind {
            TcoefTable::Intra => lmax_intra(last, run),
            TcoefTable::Inter => lmax_inter(last, run),
        }
        .ok_or(TextureParseError::InvalidTcoef { window: 0 })?;
        let abs = level.abs() + lmax;
        let restored = if level < 0 { -abs } else { abs };
        return Ok(AcEvent {
            last,
            run,
            level: restored,
        });
    }
    if !br.read_bool()? {
        let (last, run, level) = decode_tcoef_vlc(br, table_kind)?;
        let rmax = match table_kind {
            TcoefTable::Intra => rmax_intra(last, level.abs()),
            TcoefTable::Inter => rmax_inter(last, level.abs()),
        }
        .ok_or(TextureParseError::InvalidTcoef { window: 0 })?;
        return Ok(AcEvent {
            last,
            run: run + rmax + 1,
            level,
        });
    }
    let last = br.read_bool()?;
    let run = br.read_bits(6)?;
    if !br.read_bool()? {
        return Err(TextureParseError::EscapeMarkerBitMissing);
    }
    let raw_level = br.read_bits(12)?;
    if !br.read_bool()? {
        return Err(TextureParseError::EscapeMarkerBitMissing);
    }
    let level = if raw_level >= 0x800 {
        raw_level as i32 - 0x1000
    } else {
        raw_level as i32
    };
    if level == 0 || level == -2048 {
        return Err(TextureParseError::ReservedEscapeLevel);
    }
    Ok(AcEvent { last, run, level })
}

pub fn decode_ac_events(
    br: &mut BitReader<'_>,
    table_kind: TcoefTable,
) -> Result<Vec<AcEvent>, TextureParseError> {
    let mut events = Vec::new();
    loop {
        let ev = decode_ac_event(br, table_kind)?;
        let last = ev.last;
        events.push(ev);
        if last {
            return Ok(events);
        }
    }
}

pub fn decode_ac_event_short_video_header(
    br: &mut BitReader<'_>,
    table_kind: TcoefTable,
) -> Result<AcEvent, TextureParseError> {
    let avail = br.remaining_bits().min(TCOEF_ESCAPE_LEN as usize) as u8;
    if avail == 0 {
        return Err(TextureParseError::Truncated);
    }
    let is_escape =
        avail == TCOEF_ESCAPE_LEN && br.next_bits(TCOEF_ESCAPE_LEN as usize)? == TCOEF_ESCAPE_CODE;
    if !is_escape {
        let (last, run, level) = decode_tcoef_vlc(br, table_kind)?;
        return Ok(AcEvent { last, run, level });
    }
    br.skip_bits(TCOEF_ESCAPE_LEN as usize)?;
    let last = br.read_bool()?;
    let run = br.read_bits(6)?;
    let raw_level = br.read_bits(8)?;
    let level = if raw_level >= 0x80 {
        raw_level as i32 - 0x100
    } else {
        raw_level as i32
    };
    if level == 0 || level == -128 {
        return Err(TextureParseError::ReservedEscapeLevel);
    }
    Ok(AcEvent { last, run, level })
}

pub fn decode_ac_events_short_video_header(
    br: &mut BitReader<'_>,
    table_kind: TcoefTable,
) -> Result<Vec<AcEvent>, TextureParseError> {
    let mut events = Vec::new();
    loop {
        let ev = decode_ac_event_short_video_header(br, table_kind)?;
        let last = ev.last;
        events.push(ev);
        if last {
            return Ok(events);
        }
    }
}
fn match_rvlc_tcoef(
    window: u32,
    window_len: u8,
    table_kind: TcoefTable,
) -> Option<(u8, bool, u32, i32)> {
    for &(code, len, i_last, i_run, i_level, n_last, n_run, n_level) in RVLC_TCOEF {
        if len <= window_len {
            let shift = window_len - len;
            if (window >> shift) == code {
                let (last, run, level) = match table_kind {
                    TcoefTable::Intra => (i_last, i_run, i_level),
                    TcoefTable::Inter => (n_last, n_run, n_level),
                };
                return Some((len, last != 0, run as u32, level as i32));
            }
        }
    }
    None
}

pub fn decode_ac_event_rvlc(
    br: &mut BitReader<'_>,
    table_kind: TcoefTable,
) -> Result<AcEvent, TextureParseError> {
    let peek = br.remaining_bits().min(RVLC_ESCAPE_OPEN_LEN as usize) as u8;
    if peek == 0 {
        return Err(TextureParseError::Truncated);
    }
    let is_escape = peek == RVLC_ESCAPE_OPEN_LEN
        && br.next_bits(RVLC_ESCAPE_OPEN_LEN as usize)? == RVLC_ESCAPE_OPEN;
    if !is_escape {
        let avail = br.remaining_bits().min(16) as u8;
        if avail == 0 {
            return Err(TextureParseError::Truncated);
        }
        let window = br.next_bits(avail as usize)?;
        let (code_len, last, run, level) =
            match_rvlc_tcoef(window, avail, table_kind).ok_or(TextureParseError::InvalidTcoef {
                window: window as u16,
            })?;
        br.skip_bits(code_len as usize)?;
        let sign_negative = br.read_bool()?;
        let signed = if sign_negative { -level } else { level };
        return Ok(AcEvent {
            last,
            run,
            level: signed,
        });
    }
    br.skip_bits(RVLC_ESCAPE_OPEN_LEN as usize)?;
    let last = br.read_bool()?;
    let run = br.read_bits(6)?;
    if !br.read_bool()? {
        return Err(TextureParseError::EscapeMarkerBitMissing);
    }
    let magnitude = br.read_bits(11)?;
    if !br.read_bool()? {
        return Err(TextureParseError::EscapeMarkerBitMissing);
    }
    let delimiter = br.read_bits(4)?;
    if delimiter != 0 {
        return Err(TextureParseError::RvlcEscapeDelimiterMissing {
            window: delimiter as u8,
        });
    }
    let sign_negative = br.read_bool()?;
    if magnitude == 0 {
        return Err(TextureParseError::ReservedEscapeLevel);
    }
    let level = if sign_negative {
        -(magnitude as i32)
    } else {
        magnitude as i32
    };
    Ok(AcEvent { last, run, level })
}

pub fn decode_ac_events_rvlc(
    br: &mut BitReader<'_>,
    table_kind: TcoefTable,
) -> Result<Vec<AcEvent>, TextureParseError> {
    let mut events = Vec::new();
    loop {
        let ev = decode_ac_event_rvlc(br, table_kind)?;
        let last = ev.last;
        events.push(ev);
        if last {
            return Ok(events);
        }
    }
}
fn reverse_bits(code: u32, len: u8) -> u32 {
    let mut out = 0u32;
    for i in 0..len {
        out |= ((code >> i) & 1) << (len - 1 - i);
    }
    out
}
fn match_rvlc_tcoef_reverse(
    window: u32,
    window_len: u8,
    table_kind: TcoefTable,
) -> Option<(u8, bool, u32, i32)> {
    for &(code, len, i_last, i_run, i_level, n_last, n_run, n_level) in RVLC_TCOEF {
        if len <= window_len {
            let shift = window_len - len;
            if (window >> shift) == reverse_bits(code, len) {
                let (last, run, level) = match table_kind {
                    TcoefTable::Intra => (i_last, i_run, i_level),
                    TcoefTable::Inter => (n_last, n_run, n_level),
                };
                return Some((len, last != 0, run as u32, level as i32));
            }
        }
    }
    None
}

pub fn decode_ac_event_rvlc_reverse(
    br: &mut crate::media::video_coding::mpeg4::bitreader::BackwardBitReader<'_>,
    table_kind: TcoefTable,
) -> Result<AcEvent, TextureParseError> {
    let sign_negative = br.read_bit_reverse()? == 1;
    let mut delim = 0u8;
    let mut delim_bits = [0u8; 4];
    let mut have = 0usize;
    for slot in delim_bits.iter_mut() {
        match br.read_bit_reverse() {
            Ok(b) => {
                *slot = b;
                delim = (delim << 1) | b;
                have += 1;
            }
            Err(_) => break,
        }
    }
    if have == 4 && delim == 0 {
        if br.read_bit_reverse()? != 1 {
            return Err(TextureParseError::EscapeMarkerBitMissing);
        }
        let magnitude = br.read_bits_value(11)?;
        if br.read_bit_reverse()? != 1 {
            return Err(TextureParseError::EscapeMarkerBitMissing);
        }
        let run = br.read_bits_value(6)?;
        let last = br.read_bit_reverse()? == 1;
        let opener = [
            br.read_bit_reverse()?,
            br.read_bit_reverse()?,
            br.read_bit_reverse()?,
            br.read_bit_reverse()?,
            br.read_bit_reverse()?,
        ];
        if opener != [1, 0, 0, 0, 0] {
            return Err(TextureParseError::RvlcEscapeOpenerMissing {
                window: ((opener[0] << 4)
                    | (opener[1] << 3)
                    | (opener[2] << 2)
                    | (opener[3] << 1)
                    | opener[4]),
            });
        }
        if magnitude == 0 {
            return Err(TextureParseError::ReservedEscapeLevel);
        }
        let level = if sign_negative {
            -(magnitude as i32)
        } else {
            magnitude as i32
        };
        return Ok(AcEvent { last, run, level });
    }
    let mut window: u32 = 0;
    for &b in delim_bits.iter().take(have) {
        window = (window << 1) | u32::from(b);
    }
    let mut window_len = have as u8;
    loop {
        if let Some((_, last, run, level)) =
            match_rvlc_tcoef_reverse(window, window_len, table_kind)
        {
            let signed = if sign_negative { -level } else { level };
            return Ok(AcEvent {
                last,
                run,
                level: signed,
            });
        }
        if window_len >= 15 {
            return Err(TextureParseError::InvalidTcoef {
                window: window as u16,
            });
        }
        let bit = br.read_bit_reverse()?;
        window = (window << 1) | u32::from(bit);
        window_len += 1;
    }
}
