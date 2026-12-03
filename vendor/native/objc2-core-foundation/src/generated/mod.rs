#![allow(unused_imports)]
#![allow(non_snake_case)]
#![allow(non_camel_case_types)]
#![allow(non_upper_case_globals)]
#![allow(missing_docs)]
#![allow(clippy::too_many_arguments)]
#![allow(clippy::type_complexity)]
#![allow(clippy::upper_case_acronyms)]
#![allow(clippy::identity_op)]
#![allow(clippy::missing_safety_doc)]
#![allow(clippy::doc_lazy_continuation)]
#![allow(rustdoc::broken_intra_doc_links)]
#![allow(rustdoc::bare_urls)]
#![allow(rustdoc::invalid_html_tags)]
#[cfg_attr(
    target_vendor = "apple",
    link(name = "CoreFoundation", kind = "framework")
)]
extern "C" {}
#[cfg(feature = "CFArray")]
#[path = "CFArray.rs"]
mod __CFArray;
#[cfg(feature = "CFCGTypes")]
#[path = "CFCGTypes.rs"]
mod __CFCGTypes;
#[cfg(feature = "CFData")]
#[path = "CFData.rs"]
mod __CFData;
#[cfg(feature = "CFDate")]
#[path = "CFDate.rs"]
mod __CFDate;
#[cfg(feature = "CFDictionary")]
#[path = "CFDictionary.rs"]
mod __CFDictionary;
#[cfg(feature = "CFRunLoop")]
#[path = "CFRunLoop.rs"]
mod __CFRunLoop;
#[cfg(feature = "CFString")]
#[path = "CFString.rs"]
mod __CFString;
#[cfg(feature = "CFArray")]
pub use self::__CFArray::kCFTypeArrayCallBacks;
#[cfg(feature = "CFArray")]
pub use self::__CFArray::CFArray;
#[cfg(feature = "CFArray")]
pub use self::__CFArray::CFArrayApplierFunction;
#[cfg(feature = "CFArray")]
pub use self::__CFArray::CFArrayCallBacks;
#[cfg(feature = "CFArray")]
pub use self::__CFArray::CFArrayCopyDescriptionCallBack;
#[cfg(feature = "CFArray")]
pub use self::__CFArray::CFArrayEqualCallBack;
#[cfg(feature = "CFArray")]
pub use self::__CFArray::CFArrayReleaseCallBack;
#[cfg(feature = "CFArray")]
pub use self::__CFArray::CFArrayRetainCallBack;
#[cfg(feature = "CFArray")]
pub use self::__CFArray::CFMutableArray;
#[cfg(feature = "CFCGTypes")]
pub use self::__CFCGTypes::CGAffineTransform;
#[cfg(feature = "CFCGTypes")]
pub use self::__CFCGTypes::CGAffineTransformComponents;
#[cfg(feature = "CFCGTypes")]
pub use self::__CFCGTypes::CGRectEdge;
#[cfg(feature = "CFCGTypes")]
pub use self::__CFCGTypes::CGVector;
#[cfg(feature = "CFData")]
pub use self::__CFData::CFData;
#[cfg(feature = "CFData")]
pub use self::__CFData::CFDataSearchFlags;
#[cfg(feature = "CFData")]
pub use self::__CFData::CFMutableData;
#[cfg(feature = "CFDate")]
pub use self::__CFDate::kCFAbsoluteTimeIntervalSince1970;
#[cfg(feature = "CFDate")]
pub use self::__CFDate::CFAbsoluteTime;
#[cfg(feature = "CFDate")]
pub use self::__CFDate::CFAbsoluteTimeGetCurrent;
#[cfg(feature = "CFDate")]
pub use self::__CFDate::CFDate;
#[cfg(feature = "CFDate")]
pub use self::__CFDate::CFGregorianDate;
#[cfg(feature = "CFDate")]
pub use self::__CFDate::CFGregorianUnitFlags;
#[cfg(feature = "CFDate")]
pub use self::__CFDate::CFGregorianUnits;
#[cfg(feature = "CFDate")]
pub use self::__CFDate::CFTimeInterval;
#[cfg(feature = "CFDate")]
pub use self::__CFDate::CFTimeZone;
#[cfg(feature = "CFDictionary")]
pub use self::__CFDictionary::kCFTypeDictionaryKeyCallBacks;
#[cfg(feature = "CFDictionary")]
pub use self::__CFDictionary::kCFTypeDictionaryValueCallBacks;
#[cfg(feature = "CFDictionary")]
pub use self::__CFDictionary::CFDictionary;
#[cfg(feature = "CFDictionary")]
pub use self::__CFDictionary::CFDictionaryApplierFunction;
#[cfg(feature = "CFDictionary")]
pub use self::__CFDictionary::CFDictionaryCopyDescriptionCallBack;
#[cfg(feature = "CFDictionary")]
pub use self::__CFDictionary::CFDictionaryEqualCallBack;
#[cfg(feature = "CFDictionary")]
pub use self::__CFDictionary::CFDictionaryHashCallBack;
#[cfg(feature = "CFDictionary")]
pub use self::__CFDictionary::CFDictionaryKeyCallBacks;
#[cfg(feature = "CFDictionary")]
pub use self::__CFDictionary::CFDictionaryReleaseCallBack;
#[cfg(feature = "CFDictionary")]
pub use self::__CFDictionary::CFDictionaryRetainCallBack;
#[cfg(feature = "CFDictionary")]
pub use self::__CFDictionary::CFDictionaryValueCallBacks;
#[cfg(feature = "CFDictionary")]
pub use self::__CFDictionary::CFMutableDictionary;
#[cfg(feature = "CFRunLoop")]
pub use self::__CFRunLoop::CFRunLoop;
#[cfg(feature = "CFRunLoop")]
pub use self::__CFRunLoop::CFRunLoopActivity;
#[cfg(feature = "CFRunLoop")]
pub use self::__CFRunLoop::CFRunLoopMode;
#[cfg(feature = "CFRunLoop")]
pub use self::__CFRunLoop::CFRunLoopObserver;
#[cfg(feature = "CFRunLoop")]
pub use self::__CFRunLoop::CFRunLoopObserverCallBack;
#[cfg(feature = "CFRunLoop")]
pub use self::__CFRunLoop::CFRunLoopObserverContext;
#[cfg(feature = "CFRunLoop")]
pub use self::__CFRunLoop::CFRunLoopRunResult;
#[cfg(feature = "CFRunLoop")]
pub use self::__CFRunLoop::CFRunLoopSource;
#[cfg(feature = "CFRunLoop")]
pub use self::__CFRunLoop::CFRunLoopSourceContext;
#[cfg(feature = "CFRunLoop")]
pub use self::__CFRunLoop::CFRunLoopTimer;
#[cfg(feature = "CFRunLoop")]
pub use self::__CFRunLoop::CFRunLoopTimerCallBack;
#[cfg(feature = "CFRunLoop")]
pub use self::__CFRunLoop::CFRunLoopTimerContext;
#[cfg(feature = "CFString")]
pub use self::__CFString::CFShow;
#[cfg(feature = "CFString")]
pub use self::__CFString::CFShowStr;
#[cfg(feature = "CFString")]
pub use self::__CFString::CFStringBuiltInEncodings;
#[cfg(feature = "CFString")]
pub use self::__CFString::CFStringCompareFlags;
#[cfg(feature = "CFString")]
pub use self::__CFString::CFStringEncoding;
#[cfg(feature = "CFString")]
pub use self::__CFString::CFStringInlineBuffer;
#[cfg(feature = "CFString")]
pub use self::__CFString::CFStringNormalizationForm;
use crate::*;
use core::cell::UnsafeCell;
use core::ffi::*;
use core::marker::{PhantomData, PhantomPinned};
use core::ptr::NonNull;
#[cfg(feature = "objc2")]
use objc2::__framework_prelude::*;
#[doc = " [Apple's documentation](https://developer.apple.com/documentation/corefoundation/cfallocatortypeid?language=objc)"]
pub type CFAllocatorTypeID = c_ulonglong;
extern "C" {}
#[doc = " [Apple's documentation](https://developer.apple.com/documentation/corefoundation/cfstring?language=objc)"]
#[doc = ""]
#[doc = " This is toll-free bridged with `NSString`."]
#[doc(alias = "CFStringRef")]
#[repr(C)]
pub struct CFString {
    inner: [u8; 0],
    _p: UnsafeCell<PhantomData<(*const UnsafeCell<()>, PhantomPinned)>>,
}
cf_type ! (unsafe impl CFString { });
#[cfg(feature = "objc2")]
cf_objc2_type!(
    unsafe impl RefEncode<"__CFString"> for CFString {}
);
#[doc = " [Apple's documentation](https://developer.apple.com/documentation/corefoundation/cfmutablestring?language=objc)"]
#[doc = ""]
#[doc = " This is toll-free bridged with `NSMutableString`."]
#[doc(alias = "CFMutableStringRef")]
#[repr(C)]
pub struct CFMutableString {
    inner: [u8; 0],
    _p: UnsafeCell<PhantomData<(*const UnsafeCell<()>, PhantomPinned)>>,
}
cf_type ! (unsafe impl CFMutableString : CFString { });
#[cfg(feature = "objc2")]
cf_objc2_type!(
    unsafe impl RefEncode<"__CFString"> for CFMutableString {}
);
#[doc = " [Apple's documentation](https://developer.apple.com/documentation/corefoundation/cfpropertylist?language=objc)"]
#[doc(alias = "CFPropertyListRef")]
pub type CFPropertyList = CFType;
#[doc = " [Apple's documentation](https://developer.apple.com/documentation/corefoundation/cfcomparisonresult?language=objc)"]
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CFComparisonResult(pub CFIndex);
impl CFComparisonResult {
    #[doc(alias = "kCFCompareLessThan")]
    pub const CompareLessThan: Self = Self(-1);
    #[doc(alias = "kCFCompareEqualTo")]
    pub const CompareEqualTo: Self = Self(0);
    #[doc(alias = "kCFCompareGreaterThan")]
    pub const CompareGreaterThan: Self = Self(1);
}
#[cfg(feature = "objc2")]
unsafe impl Encode for CFComparisonResult {
    const ENCODING: Encoding = CFIndex::ENCODING;
}
#[cfg(feature = "objc2")]
unsafe impl RefEncode for CFComparisonResult {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Self::ENCODING);
}
#[doc = " [Apple's documentation](https://developer.apple.com/documentation/corefoundation/cfcomparatorfunction?language=objc)"]
pub type CFComparatorFunction = Option<
    unsafe extern "C-unwind" fn(*const c_void, *const c_void, *mut c_void) -> CFComparisonResult,
>;
#[doc = " [Apple's documentation](https://developer.apple.com/documentation/corefoundation/cfrange?language=objc)"]
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CFRange {
    pub location: CFIndex,
    pub length: CFIndex,
}
#[cfg(feature = "objc2")]
unsafe impl Encode for CFRange {
    const ENCODING: Encoding = Encoding::Struct("?", &[<CFIndex>::ENCODING, <CFIndex>::ENCODING]);
}
#[cfg(feature = "objc2")]
unsafe impl RefEncode for CFRange {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Self::ENCODING);
}
#[doc = " [Apple's documentation](https://developer.apple.com/documentation/corefoundation/cfnull?language=objc)"]
#[doc = ""]
#[doc = " This is toll-free bridged with `NSNull`."]
#[doc(alias = "CFNullRef")]
#[repr(C)]
pub struct CFNull {
    inner: [u8; 0],
    _p: UnsafeCell<PhantomData<(*const UnsafeCell<()>, PhantomPinned)>>,
}
cf_type ! (unsafe impl CFNull { });
#[cfg(feature = "objc2")]
cf_objc2_type!(
    unsafe impl RefEncode<"__CFNull"> for CFNull {}
);
unsafe impl ConcreteType for CFNull {
    #[doc(alias = "CFNullGetTypeID")]
    #[inline]
    fn type_id() -> CFTypeID {
        extern "C-unwind" {
            fn CFNullGetTypeID() -> CFTypeID;
        }
        unsafe { CFNullGetTypeID() }
    }
}
extern "C" {}
#[doc = " [Apple's documentation](https://developer.apple.com/documentation/corefoundation/cfallocator?language=objc)"]
#[doc(alias = "CFAllocatorRef")]
#[repr(C)]
pub struct CFAllocator {
    inner: [u8; 0],
    _p: UnsafeCell<PhantomData<(*const UnsafeCell<()>, PhantomPinned)>>,
}
cf_type ! (unsafe impl CFAllocator { });
#[cfg(feature = "objc2")]
cf_objc2_type!(
    unsafe impl RefEncode<"__CFAllocator"> for CFAllocator {}
);
extern "C" {}
extern "C" {}
extern "C" {}
extern "C" {}
extern "C" {
    #[doc = " [Apple's documentation](https://developer.apple.com/documentation/corefoundation/kcfallocatornull?language=objc)"]
    pub static kCFAllocatorNull: Option<&'static CFAllocator>;
}
extern "C" {}
#[doc = " [Apple's documentation](https://developer.apple.com/documentation/corefoundation/cfallocatorretaincallback?language=objc)"]
pub type CFAllocatorRetainCallBack =
    Option<unsafe extern "C-unwind" fn(*const c_void) -> *const c_void>;
#[doc = " [Apple's documentation](https://developer.apple.com/documentation/corefoundation/cfallocatorreleasecallback?language=objc)"]
pub type CFAllocatorReleaseCallBack = Option<unsafe extern "C-unwind" fn(*const c_void)>;
#[doc = " [Apple's documentation](https://developer.apple.com/documentation/corefoundation/cfallocatorcopydescriptioncallback?language=objc)"]
pub type CFAllocatorCopyDescriptionCallBack =
    Option<unsafe extern "C-unwind" fn(*const c_void) -> *const CFString>;
#[doc = " [Apple's documentation](https://developer.apple.com/documentation/corefoundation/cfallocatorallocatecallback?language=objc)"]
pub type CFAllocatorAllocateCallBack =
    Option<unsafe extern "C-unwind" fn(CFIndex, CFOptionFlags, *mut c_void) -> *mut c_void>;
#[doc = " [Apple's documentation](https://developer.apple.com/documentation/corefoundation/cfallocatorreallocatecallback?language=objc)"]
pub type CFAllocatorReallocateCallBack = Option<
    unsafe extern "C-unwind" fn(*mut c_void, CFIndex, CFOptionFlags, *mut c_void) -> *mut c_void,
>;
#[doc = " [Apple's documentation](https://developer.apple.com/documentation/corefoundation/cfallocatordeallocatecallback?language=objc)"]
pub type CFAllocatorDeallocateCallBack =
    Option<unsafe extern "C-unwind" fn(*mut c_void, *mut c_void)>;
#[doc = " [Apple's documentation](https://developer.apple.com/documentation/corefoundation/cfallocatorpreferredsizecallback?language=objc)"]
pub type CFAllocatorPreferredSizeCallBack =
    Option<unsafe extern "C-unwind" fn(CFIndex, CFOptionFlags, *mut c_void) -> CFIndex>;
#[doc = " [Apple's documentation](https://developer.apple.com/documentation/corefoundation/cfallocatorcontext?language=objc)"]
#[repr(C)]
#[allow(unpredictable_function_pointer_comparisons)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CFAllocatorContext {
    pub version: CFIndex,
    pub info: *mut c_void,
    pub retain: CFAllocatorRetainCallBack,
    pub release: CFAllocatorReleaseCallBack,
    pub copyDescription: CFAllocatorCopyDescriptionCallBack,
    pub allocate: CFAllocatorAllocateCallBack,
    pub reallocate: CFAllocatorReallocateCallBack,
    pub deallocate: CFAllocatorDeallocateCallBack,
    pub preferredSize: CFAllocatorPreferredSizeCallBack,
}
#[cfg(feature = "objc2")]
unsafe impl Encode for CFAllocatorContext {
    const ENCODING: Encoding = Encoding::Struct(
        "?",
        &[
            <CFIndex>::ENCODING,
            <*mut c_void>::ENCODING,
            <CFAllocatorRetainCallBack>::ENCODING,
            <CFAllocatorReleaseCallBack>::ENCODING,
            <CFAllocatorCopyDescriptionCallBack>::ENCODING,
            <CFAllocatorAllocateCallBack>::ENCODING,
            <CFAllocatorReallocateCallBack>::ENCODING,
            <CFAllocatorDeallocateCallBack>::ENCODING,
            <CFAllocatorPreferredSizeCallBack>::ENCODING,
        ],
    );
}
#[cfg(feature = "objc2")]
unsafe impl RefEncode for CFAllocatorContext {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Self::ENCODING);
}
unsafe impl ConcreteType for CFAllocator {
    #[doc(alias = "CFAllocatorGetTypeID")]
    #[inline]
    fn type_id() -> CFTypeID {
        extern "C-unwind" {
            fn CFAllocatorGetTypeID() -> CFTypeID;
        }
        unsafe { CFAllocatorGetTypeID() }
    }
}
impl CFAllocator {
    #[doc(alias = "CFAllocatorSetDefault")]
    #[inline]
    pub fn set_default(allocator: Option<&CFAllocator>) {
        extern "C-unwind" {
            fn CFAllocatorSetDefault(allocator: Option<&CFAllocator>);
        }
        unsafe { CFAllocatorSetDefault(allocator) }
    }
    #[doc(alias = "CFAllocatorGetDefault")]
    #[inline]
    pub fn default() -> Option<CFRetained<CFAllocator>> {
        extern "C-unwind" {
            fn CFAllocatorGetDefault() -> Option<NonNull<CFAllocator>>;
        }
        let ret = unsafe { CFAllocatorGetDefault() };
        ret.map(|ret| unsafe { CFRetained::retain(ret) })
    }
    #[doc = " # Safety"]
    #[doc = ""]
    #[doc = " - `allocator` might not allow `None`."]
    #[doc = " - `context` must be a valid pointer."]
    #[doc(alias = "CFAllocatorCreate")]
    #[inline]
    pub unsafe fn new(
        allocator: Option<&CFAllocator>,
        context: *mut CFAllocatorContext,
    ) -> Option<CFRetained<CFAllocator>> {
        extern "C-unwind" {
            fn CFAllocatorCreate(
                allocator: Option<&CFAllocator>,
                context: *mut CFAllocatorContext,
            ) -> Option<NonNull<CFAllocator>>;
        }
        let ret = unsafe { CFAllocatorCreate(allocator, context) };
        ret.map(|ret| unsafe { CFRetained::from_raw(ret) })
    }
    #[doc = " # Safety"]
    #[doc = ""]
    #[doc = " `allocator` might not allow `None`."]
    #[doc(alias = "CFAllocatorAllocateTyped")]
    #[inline]
    pub unsafe fn allocate_typed(
        allocator: Option<&CFAllocator>,
        size: CFIndex,
        descriptor: CFAllocatorTypeID,
        hint: CFOptionFlags,
    ) -> *mut c_void {
        extern "C-unwind" {
            fn CFAllocatorAllocateTyped(
                allocator: Option<&CFAllocator>,
                size: CFIndex,
                descriptor: CFAllocatorTypeID,
                hint: CFOptionFlags,
            ) -> *mut c_void;
        }
        unsafe { CFAllocatorAllocateTyped(allocator, size, descriptor, hint) }
    }
    #[doc = " # Safety"]
    #[doc = ""]
    #[doc = " - `allocator` might not allow `None`."]
    #[doc = " - `ptr` must be a valid pointer."]
    #[doc(alias = "CFAllocatorReallocateTyped")]
    #[inline]
    pub unsafe fn reallocate_typed(
        allocator: Option<&CFAllocator>,
        ptr: *mut c_void,
        newsize: CFIndex,
        descriptor: CFAllocatorTypeID,
        hint: CFOptionFlags,
    ) -> *mut c_void {
        extern "C-unwind" {
            fn CFAllocatorReallocateTyped(
                allocator: Option<&CFAllocator>,
                ptr: *mut c_void,
                newsize: CFIndex,
                descriptor: CFAllocatorTypeID,
                hint: CFOptionFlags,
            ) -> *mut c_void;
        }
        unsafe { CFAllocatorReallocateTyped(allocator, ptr, newsize, descriptor, hint) }
    }
    #[doc(alias = "CFAllocatorAllocateBytes")]
    #[inline]
    pub fn allocate_bytes(
        allocator: Option<&CFAllocator>,
        size: CFIndex,
        hint: CFOptionFlags,
    ) -> *mut c_void {
        extern "C-unwind" {
            fn CFAllocatorAllocateBytes(
                allocator: Option<&CFAllocator>,
                size: CFIndex,
                hint: CFOptionFlags,
            ) -> *mut c_void;
        }
        unsafe { CFAllocatorAllocateBytes(allocator, size, hint) }
    }
    #[doc = " # Safety"]
    #[doc = ""]
    #[doc = " - `allocator` might not allow `None`."]
    #[doc = " - `ptr` must be a valid pointer."]
    #[doc(alias = "CFAllocatorReallocateBytes")]
    #[inline]
    pub unsafe fn reallocate_bytes(
        allocator: Option<&CFAllocator>,
        ptr: *mut c_void,
        newsize: CFIndex,
        hint: CFOptionFlags,
    ) -> *mut c_void {
        extern "C-unwind" {
            fn CFAllocatorReallocateBytes(
                allocator: Option<&CFAllocator>,
                ptr: *mut c_void,
                newsize: CFIndex,
                hint: CFOptionFlags,
            ) -> *mut c_void;
        }
        unsafe { CFAllocatorReallocateBytes(allocator, ptr, newsize, hint) }
    }
    #[doc(alias = "CFAllocatorAllocate")]
    #[inline]
    pub fn allocate(
        allocator: Option<&CFAllocator>,
        size: CFIndex,
        hint: CFOptionFlags,
    ) -> *mut c_void {
        extern "C-unwind" {
            fn CFAllocatorAllocate(
                allocator: Option<&CFAllocator>,
                size: CFIndex,
                hint: CFOptionFlags,
            ) -> *mut c_void;
        }
        unsafe { CFAllocatorAllocate(allocator, size, hint) }
    }
    #[doc = " # Safety"]
    #[doc = ""]
    #[doc = " - `allocator` might not allow `None`."]
    #[doc = " - `ptr` must be a valid pointer."]
    #[doc(alias = "CFAllocatorReallocate")]
    #[inline]
    pub unsafe fn reallocate(
        allocator: Option<&CFAllocator>,
        ptr: *mut c_void,
        newsize: CFIndex,
        hint: CFOptionFlags,
    ) -> *mut c_void {
        extern "C-unwind" {
            fn CFAllocatorReallocate(
                allocator: Option<&CFAllocator>,
                ptr: *mut c_void,
                newsize: CFIndex,
                hint: CFOptionFlags,
            ) -> *mut c_void;
        }
        unsafe { CFAllocatorReallocate(allocator, ptr, newsize, hint) }
    }
    #[doc = " # Safety"]
    #[doc = ""]
    #[doc = " - `allocator` might not allow `None`."]
    #[doc = " - `ptr` must be a valid pointer."]
    #[doc(alias = "CFAllocatorDeallocate")]
    #[inline]
    pub unsafe fn deallocate(allocator: Option<&CFAllocator>, ptr: *mut c_void) {
        extern "C-unwind" {
            fn CFAllocatorDeallocate(allocator: Option<&CFAllocator>, ptr: *mut c_void);
        }
        unsafe { CFAllocatorDeallocate(allocator, ptr) }
    }
    #[doc(alias = "CFAllocatorGetPreferredSizeForSize")]
    #[inline]
    pub fn preferred_size_for_size(
        allocator: Option<&CFAllocator>,
        size: CFIndex,
        hint: CFOptionFlags,
    ) -> CFIndex {
        extern "C-unwind" {
            fn CFAllocatorGetPreferredSizeForSize(
                allocator: Option<&CFAllocator>,
                size: CFIndex,
                hint: CFOptionFlags,
            ) -> CFIndex;
        }
        unsafe { CFAllocatorGetPreferredSizeForSize(allocator, size, hint) }
    }
    #[doc = " # Safety"]
    #[doc = ""]
    #[doc = " - `allocator` might not allow `None`."]
    #[doc = " - `context` must be a valid pointer."]
    #[doc(alias = "CFAllocatorGetContext")]
    #[inline]
    pub unsafe fn context(allocator: Option<&CFAllocator>, context: *mut CFAllocatorContext) {
        extern "C-unwind" {
            fn CFAllocatorGetContext(
                allocator: Option<&CFAllocator>,
                context: *mut CFAllocatorContext,
            );
        }
        unsafe { CFAllocatorGetContext(allocator, context) }
    }
}
#[inline]
pub extern "C-unwind" fn CFGetTypeID(cf: Option<&CFType>) -> CFTypeID {
    extern "C-unwind" {
        fn CFGetTypeID(cf: Option<&CFType>) -> CFTypeID;
    }
    unsafe { CFGetTypeID(cf) }
}
#[inline]
pub extern "C-unwind" fn CFCopyTypeIDDescription(
    type_id: CFTypeID,
) -> Option<CFRetained<CFString>> {
    extern "C-unwind" {
        fn CFCopyTypeIDDescription(type_id: CFTypeID) -> Option<NonNull<CFString>>;
    }
    let ret = unsafe { CFCopyTypeIDDescription(type_id) };
    ret.map(|ret| unsafe { CFRetained::from_raw(ret) })
}
#[inline]
pub extern "C-unwind" fn CFGetRetainCount(cf: Option<&CFType>) -> CFIndex {
    extern "C-unwind" {
        fn CFGetRetainCount(cf: Option<&CFType>) -> CFIndex;
    }
    unsafe { CFGetRetainCount(cf) }
}
#[inline]
pub extern "C-unwind" fn CFEqual(cf1: Option<&CFType>, cf2: Option<&CFType>) -> bool {
    extern "C-unwind" {
        fn CFEqual(cf1: Option<&CFType>, cf2: Option<&CFType>) -> Boolean;
    }
    let ret = unsafe { CFEqual(cf1, cf2) };
    ret != 0
}
#[inline]
pub extern "C-unwind" fn CFHash(cf: Option<&CFType>) -> CFHashCode {
    extern "C-unwind" {
        fn CFHash(cf: Option<&CFType>) -> CFHashCode;
    }
    unsafe { CFHash(cf) }
}
#[inline]
pub extern "C-unwind" fn CFCopyDescription(cf: Option<&CFType>) -> Option<CFRetained<CFString>> {
    extern "C-unwind" {
        fn CFCopyDescription(cf: Option<&CFType>) -> Option<NonNull<CFString>>;
    }
    let ret = unsafe { CFCopyDescription(cf) };
    ret.map(|ret| unsafe { CFRetained::from_raw(ret) })
}
#[inline]
pub extern "C-unwind" fn CFGetAllocator(cf: Option<&CFType>) -> Option<CFRetained<CFAllocator>> {
    extern "C-unwind" {
        fn CFGetAllocator(cf: Option<&CFType>) -> Option<NonNull<CFAllocator>>;
    }
    let ret = unsafe { CFGetAllocator(cf) };
    ret.map(|ret| unsafe { CFRetained::retain(ret) })
}
extern "C-unwind" {}
extern "C-unwind" {}
extern "C-unwind" {}
extern "C-unwind" {}
extern "C-unwind" {}
extern "C-unwind" {}
