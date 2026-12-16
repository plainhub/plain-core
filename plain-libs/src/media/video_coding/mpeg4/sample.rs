// Adapted from oxideav-mpeg4video 0.1.12 for decoding (see SOURCE.json).
mod sealed {
    pub trait Sealed {}
    impl Sealed for u8 {}
    impl Sealed for u16 {}
}
pub trait Sample:
    Copy + Default + Eq + Ord + core::fmt::Debug + Send + Sync + sealed::Sealed + 'static
{
    const ZERO: Self;
    fn working(self) -> i32;
    fn narrow(value: i32) -> Self;
    fn average2(a: Self, b: Self, rc: u32) -> Self;
    fn average4(a: Self, b: Self, c: Self, d: Self, rc: u32) -> Self;

    fn pick<'a>(narrow: Option<&'a [u8]>, wide: Option<&'a [u16]>) -> Option<&'a [Self]>;
}
impl Sample for u8 {
    const ZERO: Self = 0;
    #[inline]
    fn pick<'a>(narrow: Option<&'a [u8]>, _wide: Option<&'a [u16]>) -> Option<&'a [u8]> {
        narrow
    }

    #[inline]
    fn working(self) -> i32 {
        i32::from(self)
    }

    #[inline]
    fn narrow(value: i32) -> Self {
        value as u8
    }

    #[inline]
    fn average2(a: Self, b: Self, rc: u32) -> Self {
        ((u16::from(a) + u16::from(b) + 1 - rc as u16) >> 1) as u8
    }

    #[inline]
    fn average4(a: Self, b: Self, c: Self, d: Self, rc: u32) -> Self {
        ((u16::from(a) + u16::from(b) + u16::from(c) + u16::from(d) + 2 - rc as u16) >> 2) as u8
    }
}
impl Sample for u16 {
    const ZERO: Self = 0;
    #[inline]
    fn pick<'a>(_narrow: Option<&'a [u8]>, wide: Option<&'a [u16]>) -> Option<&'a [u16]> {
        wide
    }

    #[inline]
    fn working(self) -> i32 {
        i32::from(self)
    }

    #[inline]
    fn narrow(value: i32) -> Self {
        value as u16
    }

    #[inline]
    fn average2(a: Self, b: Self, rc: u32) -> Self {
        ((u32::from(a) + u32::from(b) + 1 - rc) >> 1) as u16
    }

    #[inline]
    fn average4(a: Self, b: Self, c: Self, d: Self, rc: u32) -> Self {
        ((u32::from(a) + u32::from(b) + u32::from(c) + u32::from(d) + 2 - rc) >> 2) as u16
    }
}
