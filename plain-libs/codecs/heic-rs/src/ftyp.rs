use crate::boxes::BoxIter;
use crate::error::{Error, Result};

pub fn is_heif_brand(code: &[u8]) -> bool {
    #[cfg(test)]
    tests::BRANDS.set(tests::BRANDS.get() + 1);
    matches!(
        code,
        b"heic" | b"heix" | b"heim" | b"heis" | b"hevc" | b"mif1" | b"msf1" | b"avif" | b"avis"
    )
}

pub(crate) fn validate(data: &[u8]) -> Result<()> {
    let ftyp = BoxIter::new(data).require(b"ftyp", "ftyp")?;
    let mut r = ftyp.reader();
    let major = r.fourcc("ftyp major brand")?;
    r.u32("ftyp minor version")?;
    if is_heif_brand(&major) || r.rest().chunks_exact(4).any(is_heif_brand) {
        return Ok(());
    }
    Err(Error::Unsupported(
        "the file's brand is not a HEIF brand this crate recognises",
    ))
}

#[cfg(test)]
#[path = "../tests/unit/src/ftyp.rs"]
mod tests;
