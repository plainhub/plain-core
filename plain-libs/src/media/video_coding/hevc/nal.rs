// Adapted from rust_h265 0.4.1 for in-process video conversion (see SOURCE.json).
use std::borrow::Cow;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NalUnitType {
    TrailN,
    TrailR,
    TsaN,
    TsaR,
    StsaN,
    StsaR,
    RadlN,
    RadlR,
    RaslN,
    RaslR,
    BlaWLp,
    BlaWRadl,
    BlaNLp,
    IdrWRadl,
    IdrNLp,
    Cra,
    Vps,
    Sps,
    Pps,
    Aud,
    Eos,
    Eob,
    Fd,
    PrefixSei,
    SuffixSei,
    Other(u8),
}
impl NalUnitType {
    pub fn is_vcl(self) -> bool {
        match self {
            NalUnitType::TrailN
            | NalUnitType::TrailR
            | NalUnitType::TsaN
            | NalUnitType::TsaR
            | NalUnitType::StsaN
            | NalUnitType::StsaR
            | NalUnitType::RadlN
            | NalUnitType::RadlR
            | NalUnitType::RaslN
            | NalUnitType::RaslR
            | NalUnitType::BlaWLp
            | NalUnitType::BlaWRadl
            | NalUnitType::BlaNLp
            | NalUnitType::IdrWRadl
            | NalUnitType::IdrNLp
            | NalUnitType::Cra => true,
            NalUnitType::Other(_) => false,
            _ => false,
        }
    }
    pub fn is_idr(self) -> bool {
        matches!(self, NalUnitType::IdrWRadl | NalUnitType::IdrNLp)
    }
    pub fn is_cra(self) -> bool {
        matches!(self, NalUnitType::Cra)
    }
    pub fn is_irap(self) -> bool {
        matches!(
            self,
            NalUnitType::BlaWLp
                | NalUnitType::BlaWRadl
                | NalUnitType::BlaNLp
                | NalUnitType::IdrWRadl
                | NalUnitType::IdrNLp
                | NalUnitType::Cra
        )
    }
}
impl From<u8> for NalUnitType {
    fn from(val: u8) -> Self {
        match val {
            0 => NalUnitType::TrailN,
            1 => NalUnitType::TrailR,
            2 => NalUnitType::TsaN,
            3 => NalUnitType::TsaR,
            4 => NalUnitType::StsaN,
            5 => NalUnitType::StsaR,
            6 => NalUnitType::RadlN,
            7 => NalUnitType::RadlR,
            8 => NalUnitType::RaslN,
            9 => NalUnitType::RaslR,
            16 => NalUnitType::BlaWLp,
            17 => NalUnitType::BlaWRadl,
            18 => NalUnitType::BlaNLp,
            19 => NalUnitType::IdrWRadl,
            20 => NalUnitType::IdrNLp,
            21 => NalUnitType::Cra,
            32 => NalUnitType::Vps,
            33 => NalUnitType::Sps,
            34 => NalUnitType::Pps,
            35 => NalUnitType::Aud,
            36 => NalUnitType::Eos,
            37 => NalUnitType::Eob,
            38 => NalUnitType::Fd,
            39 => NalUnitType::PrefixSei,
            40 => NalUnitType::SuffixSei,
            v => NalUnitType::Other(v),
        }
    }
}
#[derive(Debug)]
pub struct NalUnit<'a> {
    pub nal_unit_type: NalUnitType,
    pub nuh_layer_id: u8,
    pub temporal_id: u8,
    pub rbsp: Cow<'a, [u8]>,
    pub epb_positions: Vec<u32>,
}
fn remove_emulation_prevention(data: &[u8]) -> (Cow<'_, [u8]>, Vec<u32>) {
    let has_epb = data.windows(3).any(|w| w[0] == 0 && w[1] == 0 && w[2] == 3);
    if !has_epb {
        return (Cow::Borrowed(data), Vec::new());
    }
    let mut rbsp = Vec::with_capacity(data.len());
    let mut epb_positions = Vec::new();
    let mut i = 0;
    while i < data.len() {
        if i + 2 < data.len() && data[i] == 0 && data[i + 1] == 0 && data[i + 2] == 3 {
            rbsp.push(0);
            rbsp.push(0);
            epb_positions.push((i + 2) as u32);
            i += 3; // skip the 0x03 byte
        } else {
            rbsp.push(data[i]);
            i += 1;
        }
    }
    (Cow::Owned(rbsp), epb_positions)
}
pub fn parse_nal(nal_data: &[u8]) -> Option<NalUnit<'_>> {
    if nal_data.len() < 2 {
        return None;
    }
    let b0 = nal_data[0];
    let b1 = nal_data[1];
    if b0 & 0x80 != 0 {
        return None; // forbidden_zero_bit set
    }
    let nal_unit_type = NalUnitType::from((b0 >> 1) & 0x3F);
    let nuh_layer_id = ((b0 & 0x01) << 5) | (b1 >> 3);
    let temporal_id_plus1 = b1 & 0x07;
    if temporal_id_plus1 == 0 {
        return None;
    }
    let temporal_id = temporal_id_plus1 - 1;
    let (rbsp, epb_positions) = remove_emulation_prevention(&nal_data[2..]);
    Some(NalUnit {
        nal_unit_type,
        nuh_layer_id,
        temporal_id,
        rbsp,
        epb_positions,
    })
}
