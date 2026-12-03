//! Item properties: parsing them, and gathering the ones that belong to a
//! given item into one struct.

pub mod colr;
pub mod hvcc;
pub mod simple;

use alloc::vec::Vec;

use crate::error::Result;
use crate::meta::iprp::Properties;
use hvcc::HevcConfig;
use simple::{AuxC, Clap, Ispe, Mirror, Rotation};

/// Every property this crate understands, for one item.
///
/// Absent properties are `None` rather than being filled in with a guess; the
/// decision about what an absent `colr` means is taken later, once, and
/// documented there.
#[derive(Debug, Clone, Default)]
pub struct ItemProps<'a> {
    pub av1c: Option<&'a [u8]>,
    /// The HEVC configuration record, present on coded picture items.
    pub hvcc: Option<HevcConfig<'a>>,
    /// The coded size.
    pub ispe: Option<Ispe>,
    /// The coded colour description from a `colr` box of type `nclx`.
    pub nclx: Option<colr::Nclx>,
    /// The transformative properties, in the order `ipma` associated them.
    ///
    /// ISO/IEC 23008-12 says a reader applies these in association order, so
    /// the order is data and is preserved here rather than being normalised
    /// into three independent fields.
    pub transforms: Vec<Transform>,
    /// Auxiliary type, on auxiliary items.
    pub auxc: Option<AuxC<'a>>,
}

/// One transformative property, carrying its parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transform {
    /// Crop to a clean aperture.
    Crop(Clap),
    /// Rotate counter-clockwise.
    Rotate(Rotation),
    /// Mirror.
    Mirror(Mirror),
}

/// Collect every property associated with `item`.
///
/// Properties this crate does not model are skipped here; the caller can ask
/// [`Properties::unknown_essential`] whether any of them were marked essential.
pub fn gather<'a>(props: &Properties<'a>, item: u32) -> Result<ItemProps<'a>> {
    let mut out = ItemProps::default();
    for a in props.associations(item) {
        let Some(b) = props.resolve(*a) else { continue };
        match &b.boxtype {
            b"av1C" => {
                if b.payload.len() < 4 || b.payload[0] != 0x81 {
                    return Err(crate::error::Error::Malformed("Invalid av1C record"));
                }
                out.av1c = Some(b.payload);
            }
            b"hvcC" => out.hvcc = Some(hvcc::parse(b)?),
            b"ispe" => out.ispe = Some(simple::parse_ispe(b)?),
            b"pixi" => simple::validate_pixi(b)?,
            b"colr" => {
                if let Some(nclx) = colr::parse(b)? {
                    out.nclx = Some(nclx);
                }
            }
            b"irot" => out
                .transforms
                .push(Transform::Rotate(simple::parse_irot(b)?)),
            b"imir" => out
                .transforms
                .push(Transform::Mirror(simple::parse_imir(b)?)),
            b"clap" => out.transforms.push(Transform::Crop(simple::parse_clap(b)?)),
            b"auxC" => out.auxc = Some(simple::parse_auxc(b)?),
            b"pasp" => simple::validate_pasp(b)?,
            _ => {}
        }
    }
    Ok(out)
}

#[cfg(test)]
#[path = "../../tests/unit/src/props/mod.rs"]
pub(crate) mod tests;
