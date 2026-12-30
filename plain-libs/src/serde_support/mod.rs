// Adapted from serde_core/src/macros.rs. Only the method groups used by our deserializers are retained.
#[doc(hidden)]
#[macro_export]
macro_rules! forward_deserialize {
    (@methods $($method:ident $(($($arg:ty),+))?),+) => {$(
        #[inline]
        fn $method<V: ::serde::de::Visitor<'de>>(
            self, $($(_: $arg,)*)? visitor: V,
        ) -> ::core::result::Result<V::Value, Self::Error> {
            self.deserialize_any(visitor)
        }
    )+};
    (all) => { $crate::forward_deserialize!(bool numbers int128 text bytes option newtype unit containers enum ignored_any); };
    (@numbers) => {
        $crate::forward_deserialize!(@methods deserialize_i8, deserialize_i16, deserialize_i32,
            deserialize_i64, deserialize_u8, deserialize_u16, deserialize_u32, deserialize_u64,
            deserialize_f32, deserialize_f64);
    };
    (@int128) => { $crate::forward_deserialize!(@methods deserialize_i128, deserialize_u128); };
    (@text) => { $crate::forward_deserialize!(@methods deserialize_str, deserialize_string, deserialize_identifier); };
    (@bytes) => { $crate::forward_deserialize!(@methods deserialize_bytes, deserialize_byte_buf); };
    (@containers) => { $crate::forward_deserialize!(@methods deserialize_seq, deserialize_map); };
    (@option) => { $crate::forward_deserialize!(@methods deserialize_option); };
    (@newtype) => { $crate::forward_deserialize!(@methods deserialize_newtype_struct(&'static str)); };
    (@enum) => { $crate::forward_deserialize!(@methods deserialize_enum(&'static str, &'static [&'static str])); };
    (@bool) => { $crate::forward_deserialize!(@methods deserialize_bool); };
    (@unit) => { $crate::forward_deserialize!(@methods deserialize_unit); };
    (@ignored_any) => { $crate::forward_deserialize!(@methods deserialize_ignored_any); };
    ($($group:ident)+) => {
        $crate::forward_deserialize!(@methods deserialize_char, deserialize_unit_struct(&'static str),
            deserialize_tuple(usize), deserialize_tuple_struct(&'static str, usize),
            deserialize_struct(&'static str, &'static [&'static str]));
        $($crate::forward_deserialize!(@$group);)+
    };
}

pub(crate) fn nonfinite_float(value: f64) -> Option<&'static str> {
    if value.is_finite() {
        None
    } else if value.is_nan() {
        Some("NaN")
    } else if value.is_sign_negative() {
        Some("-inf")
    } else {
        Some("inf")
    }
}
