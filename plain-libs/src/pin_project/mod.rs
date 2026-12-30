// Adapted from pin-project-lite (SOURCE.json). Defer concrete !Unpin bounds until use.
pub struct Fields<T: ?Sized>(T);
pub trait FieldType {
    type Actual: ?Sized;
}
impl<T: ?Sized> FieldType for Fields<T> {
    type Actual = T;
}

macro_rules! pin_project {
    (@bound pin $ty:ty) => { $ty };
    (@bound $ty:ty) => { ::core::marker::PhantomData<*const $ty> };
    (@type pin $ty:ty) => { ::core::pin::Pin<&'__pin mut $ty> };
    (@type $ty:ty) => { &'__pin mut $ty };
    (@field pin $field:ident) => {
        // The guard excludes Drop and makes Unpin depend on every pinned field.
        ::core::pin::Pin::new_unchecked($field)
    };
    (@field $field:ident) => { $field };
    (@guard $vis:vis $name:ident [$($arg:tt)*] [$($bounds:tt)*] $fields:ty) => {
        $vis struct Origin<'__pin, $($arg)*> where $name<$($arg)*>: MustNotImplDrop, $($bounds)* {
            _lifetime: ::core::marker::PhantomData<&'__pin ()>,
            _fields: $fields,
        }
        impl<'__pin, $($arg)*> ::core::marker::Unpin for $name<$($arg)*>
        where
            <$crate::pin_project::Fields<Origin<'__pin, $($arg)*>>
                as $crate::pin_project::FieldType>::Actual: ::core::marker::Unpin,
            $($bounds)*
        {}
        $vis trait MustNotImplDrop {}
        #[expect(drop_bounds, reason = "A Drop implementation must cause a conflicting impl")]
        impl<T: ?::core::marker::Sized + ::core::ops::Drop> MustNotImplDrop for T {}
        impl<$($arg)*> MustNotImplDrop for $name<$($arg)*> where $($bounds)* {}
    };
    (@struct [$(#[$attr:meta])* $vis:vis $name:ident] [$($arg:tt)*] [$($bounds:tt)*] {
        $($(#[$pin:ident])? $fv:vis $field:ident: $ty:ty),+ $(,)?
    }) => {
        $(#[$attr])*
        $vis struct $name<$($arg)*> where $($bounds)* {
            $($fv $field: $ty),+
        }
        const _: () = {
            pin_project!(@guard $vis $name [$($arg)*] [$($bounds)*]
                ($(pin_project!(@bound $($pin)? $ty),)+));
            $vis struct Projection<'__pin, $($arg)*> where $name<$($arg)*>: '__pin, $($bounds)* {
                $($fv $field: pin_project!(@type $($pin)? $ty)),+
            }
            impl<$($arg)*> $name<$($arg)*> where $($bounds)* {
                fn project(self: ::core::pin::Pin<&mut Self>) -> Projection<'_, $($arg)*> {
                    // Destructuring borrows disjoint fields without moving them.
                    unsafe {
                        let Self { $($field),+ } = self.get_unchecked_mut();
                        Projection { $($field: pin_project!(@field $($pin)? $field)),+ }
                    }
                }
            }
        };
    };
    (@enum [$proj:ident $(#[$attr:meta])* $vis:vis $name:ident] [$($arg:tt)*] [$($bounds:tt)*] {
        $($variant:ident $({ $($(#[$pin:ident])? $field:ident: $ty:ty),+ $(,)? })? $((#[pin] $binding:ident : $inner:ty))?),+ $(,)?
    }) => {
        $(#[$attr])*
        $vis enum $name<$($arg)*> where $($bounds)* {
            $($variant $({ $($field: $ty),+ })? $(($inner))?),+
        }
        $vis enum $proj<'__pin, $($arg)*> where $name<$($arg)*>: '__pin, $($bounds)* {
            $($variant $({ $($field: pin_project!(@type $($pin)? $ty)),+ })? $((pin_project!(@type pin $inner)))?),+
        }
        const _: () = {
            pin_project!(@guard $vis $name [$($arg)*] [$($bounds)*]
                ($($($(pin_project!(@bound $($pin)? $ty),)+)? $($inner,)?)+));
        };
        impl<$($arg)*> $name<$($arg)*> where $($bounds)* {
            fn project(self: ::core::pin::Pin<&mut Self>) -> $proj<'_, $($arg)*> {
                // The exclusive borrow prevents switching variants while a projection lives.
                unsafe {
                    match self.get_unchecked_mut() {
                        $(Self::$variant $({ $($field),+ })? $(($binding))? =>
                            $proj::$variant $({ $($field: pin_project!(@field $($pin)? $field)),+ })? $((pin_project!(@field pin $binding)))?),+
                    }
                }
            }
        }
    };
    (#[project = $proj:ident] $(#[$attr:meta])* $vis:vis enum $name:ident
        < $($lt:lifetime,)? $($arg:ident),+ > $(where [$($bounds:tt)*])? { $($body:tt)* }) => {
        pin_project!(@enum [$proj $(#[$attr])* $vis $name] [$($lt,)? $($arg),+] [$($($bounds)*)?] { $($body)* });
    };
    ($(#[$attr:meta])* $vis:vis struct $name:ident
        $(< $($lt:lifetime,)? $($arg:ident),* >)? $(where [$($bounds:tt)*])? { $($body:tt)* }) => {
        pin_project!(@struct [$(#[$attr])* $vis $name] [$($($lt,)? $($arg),*)?] [$($($bounds)*)?] { $($body)* });
    };
}
