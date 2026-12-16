// Adapted from h264r-common 0.2.0 for fixed High Profile I/P output (see SOURCE.json).
use super::super::avc::{
    bits::BitWriter,
    error::{Error, Result},
    nal::{NalHeader, NalUnit, NalUnitType},
};
use super::EncoderConfig;

pub(super) const FRAME_BITS: u8 = 4;
pub(super) const POC_BITS: u8 = 6;
const PROFILE: u8 = 100;

pub(super) fn config_record(config: &EncoderConfig) -> Result<Vec<u8>> {
    let mut out = vec![1, PROFILE, 0, config.level_idc(), 0xff, 0xe1];
    for (kind, field, rbsp) in [
        (NalUnitType::Sps, "sps_length", sequence(config)),
        (NalUnitType::Pps, "pps_length", picture()),
    ] {
        if kind == NalUnitType::Pps {
            out.push(1);
        }
        let bytes = NalUnit {
            header: NalHeader {
                nal_ref_idc: 3,
                nal_unit_type: kind,
            },
            rbsp,
        }
        .to_raw_bytes();
        let len = u16::try_from(bytes.len()).map_err(|_| Error::InvalidValue {
            field,
            value: bytes.len() as i64,
            reason: "exceeds u16::MAX",
        })?;
        out.extend_from_slice(&len.to_be_bytes());
        out.extend_from_slice(&bytes);
    }
    out.extend_from_slice(&[0xfd, 0xf8, 0xf8, 0]);
    Ok(out)
}

fn sequence(config: &EncoderConfig) -> Vec<u8> {
    let mut w = BitWriter::with_capacity(64);
    w.write_bits(PROFILE.into(), 8);
    w.write_bits(0, 8);
    w.write_bits(config.level_idc().into(), 8);
    w.write_ue(0);
    w.write_ue(1); // 8-bit 4:2:0
    w.write_ue(0);
    w.write_ue(0);
    w.write_bit(false);
    w.write_bit(false);
    w.write_ue((FRAME_BITS - 4).into());
    w.write_ue(0); // pic_order_cnt_type
    w.write_ue((POC_BITS - 4).into());
    w.write_ue(2); // max_num_ref_frames
    w.write_bit(false);
    let cols = config.width.div_ceil(16);
    let rows = config.height.div_ceil(16);
    w.write_ue(cols - 1);
    w.write_ue(rows - 1);
    w.write_bit(true);
    w.write_bit(true);
    let right = (cols * 16 - config.width) / 2;
    let bottom = (rows * 16 - config.height) / 2;
    let cropped = right != 0 || bottom != 0;
    w.write_bit(cropped);
    if cropped {
        w.write_ue(0);
        w.write_ue(right);
        w.write_ue(0);
        w.write_ue(bottom);
    }
    w.write_bit(true); // VUI with square pixels and limited-range BT.709
    w.write_bit(true);
    w.write_bits(1, 8);
    w.write_bit(false);
    w.write_bit(true);
    w.write_bits(5, 3);
    w.write_bit(false);
    w.write_bit(true);
    w.write_bits(1, 8);
    w.write_bits(1, 8);
    w.write_bits(1, 8);
    w.write_bit(true); // left chroma location
    w.write_ue(0);
    w.write_ue(0);
    w.write_bit(true);
    w.write_bits(config.fps_den, 32);
    w.write_bits(config.fps_num.saturating_mul(2), 32);
    w.write_bit(false);
    w.write_bit(false);
    w.write_bit(false);
    w.write_bit(false);
    w.write_bit(true); // bitstream restrictions
    w.write_bit(true);
    w.write_ue(0);
    w.write_ue(0);
    w.write_ue(11);
    w.write_ue(11);
    w.write_ue(0);
    w.write_ue(2);
    w.write_rbsp_trailing_bits();
    w.into_bytes()
}

fn picture() -> Vec<u8> {
    let mut w = BitWriter::with_capacity(4);
    w.write_ue(0);
    w.write_ue(0);
    w.write_bit(true); // CABAC
    w.write_bit(false);
    w.write_ue(0);
    w.write_ue(0);
    w.write_ue(0);
    w.write_bit(false);
    w.write_bits(0, 2);
    w.write_se(0);
    w.write_se(0);
    w.write_se(0);
    w.write_bit(true); // deblocking control
    w.write_bit(false);
    w.write_bit(false);
    w.write_bit(true); // 8x8 transform
    w.write_bit(false);
    w.write_se(0);
    w.write_rbsp_trailing_bits();
    w.into_bytes()
}
