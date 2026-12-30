use crate::ai_image_search::models::package::read_varint;
use bytes::Bytes;

pub(super) struct Input<'a> {
    source: &'a Bytes,
    rest: &'a [u8],
    depth: u8,
}

pub(super) trait Message: Default {
    fn merge(&mut self, input: &mut Input<'_>) -> Result<(), String>;
}

pub(super) fn decode<T: Message>(source: &Bytes) -> Result<T, String> {
    let mut value = T::default();
    value.merge(&mut Input {
        source,
        rest: source,
        depth: 0,
    })?;
    Ok(value)
}

impl<'a> Input<'a> {
    #[inline(always)]
    fn varint(&mut self) -> Result<u64, String> {
        if let Some(&n) = self.rest.first() {
            if n < 128 {
                self.rest = &self.rest[1..];
                return Ok(n as u64);
            }
        }
        read_varint(
            || {
                self.rest
                    .split_off_first()
                    .copied()
                    .ok_or_else(|| "invalid varint".into())
            },
            "invalid varint",
        )
    }

    #[inline]
    pub(super) fn key(&mut self) -> Result<Option<(u32, u8)>, String> {
        if self.rest.is_empty() {
            return Ok(None);
        }
        let key = self.varint()?;
        let key = u32::try_from(key).map_err(|_| format!("invalid key value: {key}"))?;
        let wire = (key & 7) as u8;
        if wire > 5 {
            return Err(format!("invalid wire type value: {wire}"));
        }
        if key < 8 {
            return Err("invalid tag value: 0".into());
        }
        Ok(Some((key >> 3, wire)))
    }

    #[inline]
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        self.rest
            .split_off(..n)
            .ok_or_else(|| "buffer underflow".into())
    }

    #[inline]
    fn bytes(&mut self, wire: u8) -> Result<&'a [u8], String> {
        expect(wire, 2)?;
        let n = usize::try_from(self.varint()?).map_err(|_| "buffer underflow")?;
        self.take(n)
    }

    #[inline]
    fn string(&mut self, wire: u8) -> Result<String, String> {
        std::str::from_utf8(self.bytes(wire)?)
            .map(str::to_owned)
            .map_err(|_| "invalid string value: data is not UTF-8 encoded".into())
    }

    #[inline]
    fn message(&mut self, wire: u8, value: &mut impl Message) -> Result<(), String> {
        let rest = self.bytes(wire)?;
        value.merge(&mut Input {
            source: self.source,
            rest,
            depth: descend(self.depth)?,
        })
    }

    pub(super) fn skip(&mut self, tag: u32, wire: u8) -> Result<(), String> {
        let depth = descend(self.depth)?;
        match wire {
            0 => {
                self.varint()?;
            }
            1 => {
                self.take(8)?;
            }
            2 => {
                self.bytes(wire)?;
            }
            3 => {
                let mut group = Input {
                    source: self.source,
                    rest: self.rest,
                    depth,
                };
                loop {
                    let (inner, kind) = group.key()?.ok_or("invalid varint")?;
                    if kind == 4 {
                        if inner != tag {
                            return Err("unexpected end group tag".into());
                        }
                        self.rest = group.rest;
                        break;
                    }
                    group.skip(inner, kind)?;
                }
            }
            5 => {
                self.take(4)?;
            }
            _ => return Err("unexpected end group tag".into()),
        }
        Ok(())
    }
}

#[inline]
fn descend(depth: u8) -> Result<u8, String> {
    if depth == 100 {
        return Err("recursion limit reached".into());
    }
    Ok(depth + 1)
}

#[inline]
fn expect(wire: u8, expected: u8) -> Result<(), String> {
    const NAMES: [&str; 6] = [
        "Varint",
        "SixtyFourBit",
        "LengthDelimited",
        "StartGroup",
        "EndGroup",
        "ThirtyTwoBit",
    ];
    if wire != expected {
        return Err(format!(
            "invalid wire type: {} (expected {})",
            NAMES[wire as usize], NAMES[expected as usize]
        ));
    }
    Ok(())
}

pub(super) trait Field {
    fn read(&mut self, input: &mut Input<'_>, wire: u8) -> Result<(), String>;
}

impl<T: Message> Field for Option<T> {
    #[inline]
    fn read(&mut self, input: &mut Input<'_>, wire: u8) -> Result<(), String> {
        input.message(wire, self.get_or_insert_default())
    }
}

impl<T: Message> Field for Vec<T> {
    #[inline]
    fn read(&mut self, input: &mut Input<'_>, wire: u8) -> Result<(), String> {
        input.message(wire, self.push_mut(T::default()))
    }
}

impl Field for Bytes {
    #[inline]
    fn read(&mut self, input: &mut Input<'_>, wire: u8) -> Result<(), String> {
        *self = input.source.slice_ref(input.bytes(wire)?);
        Ok(())
    }
}

impl Field for Vec<u8> {
    #[inline]
    fn read(&mut self, input: &mut Input<'_>, wire: u8) -> Result<(), String> {
        *self = input.bytes(wire)?.to_vec();
        Ok(())
    }
}

impl Field for Vec<Vec<u8>> {
    #[inline]
    fn read(&mut self, input: &mut Input<'_>, wire: u8) -> Result<(), String> {
        self.push(input.bytes(wire)?.to_vec());
        Ok(())
    }
}

impl Field for String {
    #[inline]
    fn read(&mut self, input: &mut Input<'_>, wire: u8) -> Result<(), String> {
        *self = input.string(wire)?;
        Ok(())
    }
}

impl Field for Option<String> {
    #[inline]
    fn read(&mut self, input: &mut Input<'_>, wire: u8) -> Result<(), String> {
        *self = Some(input.string(wire)?);
        Ok(())
    }
}

impl Field for Vec<String> {
    #[inline]
    fn read(&mut self, input: &mut Input<'_>, wire: u8) -> Result<(), String> {
        self.push(input.string(wire)?);
        Ok(())
    }
}

impl Field for Option<i64> {
    #[inline]
    fn read(&mut self, input: &mut Input<'_>, wire: u8) -> Result<(), String> {
        self.get_or_insert_default().read(input, wire)
    }
}

impl Field for f32 {
    #[inline]
    fn read(&mut self, input: &mut Input<'_>, wire: u8) -> Result<(), String> {
        expect(wire, 5)?;
        *self = f32::from_le_bytes(input.take(4)?.try_into().unwrap());
        Ok(())
    }
}

macro_rules! integer {
    ($ty:ty) => {
        impl Field for $ty {
            #[inline]
            fn read(&mut self, input: &mut Input<'_>, wire: u8) -> Result<(), String> {
                expect(wire, 0)?;
                *self = input.varint()? as Self;
                Ok(())
            }
        }
        impl Field for Vec<$ty> {
            #[inline]
            fn read(&mut self, input: &mut Input<'_>, wire: u8) -> Result<(), String> {
                if wire == 2 {
                    let mut packed = Input {
                        rest: input.bytes(wire)?,
                        ..*input
                    };
                    while !packed.rest.is_empty() {
                        self.push(packed.varint()? as $ty);
                    }
                } else {
                    expect(wire, 0)?;
                    self.push(input.varint()? as $ty);
                }
                Ok(())
            }
        }
    };
}
integer!(i32);
integer!(i64);
integer!(u64);

macro_rules! floats {
    ($ty:ty, $wire:literal) => {
        impl Field for Vec<$ty> {
            #[inline]
            fn read(&mut self, input: &mut Input<'_>, wire: u8) -> Result<(), String> {
                const SIZE: usize = size_of::<$ty>();
                if wire == 2 {
                    let (values, tail) = input.bytes(wire)?.as_chunks::<SIZE>();
                    if !tail.is_empty() {
                        return Err("buffer underflow".into());
                    }
                    self.extend(values.iter().copied().map(<$ty>::from_le_bytes));
                } else {
                    expect(wire, $wire)?;
                    self.push(<$ty>::from_le_bytes(input.take(SIZE)?.try_into().unwrap()));
                }
                Ok(())
            }
        }
    };
}
floats!(f32, 5);
floats!(f64, 1);
