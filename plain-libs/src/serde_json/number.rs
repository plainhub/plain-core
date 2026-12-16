use crate::forward_deserialize;
use crate::serde_json::de::ParserNumber;
use crate::serde_json::error::Error;
use core::fmt::{self, Debug, Display};
use core::hash::{Hash, Hasher};
use serde::de::{self, Unexpected, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Number {
    n: N,
}
#[derive(Copy, Clone)]
enum N {
    PosInt(u64),
    NegInt(i64),
    Float(f64),
}
impl PartialEq for N {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (N::PosInt(a), N::PosInt(b)) => a == b,
            (N::NegInt(a), N::NegInt(b)) => a == b,
            (N::Float(a), N::Float(b)) => a == b,
            _ => false,
        }
    }
}
impl Eq for N {}
impl Hash for N {
    fn hash<H: Hasher>(&self, h: &mut H) {
        match *self {
            N::PosInt(i) => i.hash(h),
            N::NegInt(i) => i.hash(h),
            N::Float(f) => {
                if f == 0.0f64 {
                    0.0f64.to_bits().hash(h);
                } else {
                    f.to_bits().hash(h);
                }
            }
        }
    }
}
impl Number {
    pub fn is_i64(&self) -> bool {
        self.as_i64().is_some()
    }
    pub fn is_u64(&self) -> bool {
        matches!(self.n, N::PosInt(_))
    }
    pub fn is_f64(&self) -> bool {
        matches!(self.n, N::Float(_))
    }
    pub fn as_i64(&self) -> Option<i64> {
        match self.n {
            N::PosInt(n) => i64::try_from(n).ok(),
            N::NegInt(n) => Some(n),
            N::Float(_) => None,
        }
    }
    pub fn as_u64(&self) -> Option<u64> {
        match self.n {
            N::PosInt(n) => Some(n),
            N::NegInt(_) | N::Float(_) => None,
        }
    }
    pub fn as_f64(&self) -> Option<f64> {
        match self.n {
            N::PosInt(n) => Some(n as f64),
            N::NegInt(n) => Some(n as f64),
            N::Float(n) => Some(n),
        }
    }
    pub fn from_f64(f: f64) -> Option<Number> {
        if f.is_finite() {
            let n = N::Float(f);
            Some(Number { n })
        } else {
            None
        }
    }
    pub fn as_i128(&self) -> Option<i128> {
        match self.n {
            N::PosInt(n) => Some(n as i128),
            N::NegInt(n) => Some(n as i128),
            N::Float(_) => None,
        }
    }
    pub fn as_u128(&self) -> Option<u128> {
        match self.n {
            N::PosInt(n) => Some(n as u128),
            N::NegInt(_) | N::Float(_) => None,
        }
    }
    pub fn from_i128(i: i128) -> Option<Number> {
        u64::try_from(i)
            .ok()
            .map(Self::from)
            .or_else(|| i64::try_from(i).ok().map(Self::from))
    }
    pub fn from_u128(i: u128) -> Option<Number> {
        u64::try_from(i).ok().map(Self::from)
    }
    pub(crate) fn as_f32(&self) -> Option<f32> {
        match self.n {
            N::PosInt(n) => Some(n as f32),
            N::NegInt(n) => Some(n as f32),
            N::Float(n) => Some(n as f32),
        }
    }
    pub(crate) fn from_f32(f: f32) -> Option<Number> {
        if f.is_finite() {
            let n = N::Float(f as f64);
            Some(Number { n })
        } else {
            None
        }
    }
}
impl Display for Number {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        match self.n {
            N::PosInt(u) => formatter.write_str(crate::itoa::Buffer::new().format(u)),
            N::NegInt(i) => formatter.write_str(crate::itoa::Buffer::new().format(i)),
            N::Float(f) => formatter.write_str(crate::zmij::Buffer::new().format_finite(f)),
        }
    }
}
impl Debug for Number {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        write!(formatter, "Number({})", self)
    }
}
impl Serialize for Number {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match self.n {
            N::PosInt(u) => serializer.serialize_u64(u),
            N::NegInt(i) => serializer.serialize_i64(i),
            N::Float(f) => serializer.serialize_f64(f),
        }
    }
}
impl<'de> Deserialize<'de> for Number {
    #[inline]
    fn deserialize<D>(deserializer: D) -> Result<Number, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct NumberVisitor;
        impl<'de> Visitor<'de> for NumberVisitor {
            type Value = Number;
            fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
                formatter.write_str("a JSON number")
            }
            fn visit_i64<E>(self, value: i64) -> Result<Number, E> {
                Ok(value.into())
            }
            fn visit_i128<E>(self, value: i128) -> Result<Number, E>
            where
                E: de::Error,
            {
                Number::from_i128(value)
                    .ok_or_else(|| de::Error::custom("JSON number out of range"))
            }
            fn visit_u64<E>(self, value: u64) -> Result<Number, E> {
                Ok(value.into())
            }
            fn visit_u128<E>(self, value: u128) -> Result<Number, E>
            where
                E: de::Error,
            {
                Number::from_u128(value)
                    .ok_or_else(|| de::Error::custom("JSON number out of range"))
            }
            fn visit_f64<E>(self, value: f64) -> Result<Number, E>
            where
                E: de::Error,
            {
                Number::from_f64(value).ok_or_else(|| de::Error::custom("not a JSON number"))
            }
        }
        deserializer.deserialize_any(NumberVisitor)
    }
}
macro_rules! deserialize_number {
    ($ty:ty) => {
        impl<'de> Deserializer<'de> for $ty {
            type Error = Error;
            fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
                match self.n {
                    N::PosInt(n) => visitor.visit_u64(n),
                    N::NegInt(n) => visitor.visit_i64(n),
                    N::Float(n) => visitor.visit_f64(n),
                }
            }
            forward_deserialize!(all);
        }
    };
}
deserialize_number!(Number);
deserialize_number!(&Number);
impl From<ParserNumber> for Number {
    fn from(value: ParserNumber) -> Self {
        let n = match value {
            ParserNumber::F64(f) => N::Float(f),
            ParserNumber::U64(u) => N::PosInt(u),
            ParserNumber::I64(i) => N::NegInt(i),
        };
        Number { n }
    }
}
macro_rules! number_from_integer {
    ($($ty:ty),+) => {$(
        impl From<$ty> for Number {
            fn from(value: $ty) -> Self {
                let n = match u64::try_from(value) {
                    Ok(n) => N::PosInt(n),
                    Err(_) => N::NegInt(value as i64),
                };
                Number { n }
            }
        }
    )+};
}
number_from_integer!(u8, u16, u32, u64, usize, i8, i16, i32, i64, isize);
impl Number {
    #[cold]
    pub(crate) fn unexpected(&self) -> Unexpected {
        match self.n {
            N::PosInt(u) => Unexpected::Unsigned(u),
            N::NegInt(i) => Unexpected::Signed(i),
            N::Float(f) => Unexpected::Float(f),
        }
    }
}
