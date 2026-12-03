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
#[link(name = "CoreVideo", kind = "framework")]
extern "C" {}
#[cfg(feature = "CVBase")]
#[path = "CVBase.rs"]
mod __CVBase;
#[cfg(feature = "CVBuffer")]
#[path = "CVBuffer.rs"]
mod __CVBuffer;
#[cfg(feature = "CVImageBuffer")]
#[path = "CVImageBuffer.rs"]
mod __CVImageBuffer;
#[cfg(feature = "CVPixelBuffer")]
#[path = "CVPixelBuffer.rs"]
mod __CVPixelBuffer;
#[cfg(feature = "CVPixelBufferPool")]
#[path = "CVPixelBufferPool.rs"]
mod __CVPixelBufferPool;
#[cfg(feature = "CVBase")]
pub use self::__CVBase::CVOptionFlags;
#[cfg(feature = "CVBase")]
pub use self::__CVBase::CVSMPTETime;
#[cfg(feature = "CVBase")]
pub use self::__CVBase::CVSMPTETimeFlags;
#[cfg(feature = "CVBase")]
pub use self::__CVBase::CVSMPTETimeType;
#[cfg(feature = "CVBase")]
pub use self::__CVBase::CVTime;
#[cfg(feature = "CVBase")]
pub use self::__CVBase::CVTimeFlags;
#[cfg(feature = "CVBase")]
pub use self::__CVBase::CVTimeStamp;
#[cfg(feature = "CVBase")]
pub use self::__CVBase::CVTimeStampFlags;
#[cfg(feature = "CVBuffer")]
pub use self::__CVBuffer::CVAttachmentMode;
#[cfg(feature = "CVBuffer")]
pub use self::__CVBuffer::CVBuffer;
#[cfg(feature = "CVImageBuffer")]
pub use self::__CVImageBuffer::CVColorPrimariesGetIntegerCodePointForString;
#[cfg(feature = "CVImageBuffer")]
pub use self::__CVImageBuffer::CVColorPrimariesGetStringForIntegerCodePoint;
#[cfg(all(feature = "CVBuffer", feature = "CVImageBuffer"))]
pub use self::__CVImageBuffer::CVImageBuffer;
#[cfg(all(feature = "CVBuffer", feature = "CVImageBuffer"))]
pub use self::__CVImageBuffer::CVImageBufferGetCleanRect;
#[cfg(all(feature = "CVBuffer", feature = "CVImageBuffer"))]
pub use self::__CVImageBuffer::CVImageBufferGetDisplaySize;
#[cfg(all(feature = "CVBuffer", feature = "CVImageBuffer"))]
pub use self::__CVImageBuffer::CVImageBufferGetEncodedSize;
#[cfg(all(feature = "CVBuffer", feature = "CVImageBuffer"))]
pub use self::__CVImageBuffer::CVImageBufferIsFlipped;
#[cfg(feature = "CVImageBuffer")]
pub use self::__CVImageBuffer::CVTransferFunctionGetIntegerCodePointForString;
#[cfg(feature = "CVImageBuffer")]
pub use self::__CVImageBuffer::CVTransferFunctionGetStringForIntegerCodePoint;
#[cfg(feature = "CVImageBuffer")]
pub use self::__CVImageBuffer::CVYCbCrMatrixGetIntegerCodePointForString;
#[cfg(feature = "CVImageBuffer")]
pub use self::__CVImageBuffer::CVYCbCrMatrixGetStringForIntegerCodePoint;
#[cfg(feature = "CVPixelBuffer")]
pub use self::__CVPixelBuffer::kCVPixelBufferPixelFormatTypeKey;
#[cfg(feature = "CVPixelBuffer")]
pub use self::__CVPixelBuffer::kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange;
#[cfg(all(
    feature = "CVBuffer",
    feature = "CVImageBuffer",
    feature = "CVPixelBuffer"
))]
pub use self::__CVPixelBuffer::CVPixelBuffer;
#[cfg(all(
    feature = "CVBuffer",
    feature = "CVImageBuffer",
    feature = "CVPixelBuffer"
))]
pub use self::__CVPixelBuffer::CVPixelBufferCopyCreationAttributes;
#[cfg(all(
    feature = "CVBuffer",
    feature = "CVImageBuffer",
    feature = "CVPixelBuffer"
))]
pub use self::__CVPixelBuffer::CVPixelBufferGetBaseAddress;
#[cfg(all(
    feature = "CVBuffer",
    feature = "CVImageBuffer",
    feature = "CVPixelBuffer"
))]
pub use self::__CVPixelBuffer::CVPixelBufferGetBaseAddressOfPlane;
#[cfg(all(
    feature = "CVBuffer",
    feature = "CVImageBuffer",
    feature = "CVPixelBuffer"
))]
pub use self::__CVPixelBuffer::CVPixelBufferGetBytesPerRow;
#[cfg(all(
    feature = "CVBuffer",
    feature = "CVImageBuffer",
    feature = "CVPixelBuffer"
))]
pub use self::__CVPixelBuffer::CVPixelBufferGetBytesPerRowOfPlane;
#[cfg(all(
    feature = "CVBuffer",
    feature = "CVImageBuffer",
    feature = "CVPixelBuffer"
))]
pub use self::__CVPixelBuffer::CVPixelBufferGetDataSize;
#[cfg(all(
    feature = "CVBuffer",
    feature = "CVImageBuffer",
    feature = "CVPixelBuffer"
))]
pub use self::__CVPixelBuffer::CVPixelBufferGetExtendedPixels;
#[cfg(all(
    feature = "CVBuffer",
    feature = "CVImageBuffer",
    feature = "CVPixelBuffer"
))]
pub use self::__CVPixelBuffer::CVPixelBufferGetHeight;
#[cfg(all(
    feature = "CVBuffer",
    feature = "CVImageBuffer",
    feature = "CVPixelBuffer"
))]
pub use self::__CVPixelBuffer::CVPixelBufferGetHeightOfPlane;
#[cfg(all(
    feature = "CVBuffer",
    feature = "CVImageBuffer",
    feature = "CVPixelBuffer"
))]
pub use self::__CVPixelBuffer::CVPixelBufferGetPixelFormatType;
#[cfg(all(
    feature = "CVBuffer",
    feature = "CVImageBuffer",
    feature = "CVPixelBuffer"
))]
pub use self::__CVPixelBuffer::CVPixelBufferGetPlaneCount;
#[cfg(feature = "CVPixelBuffer")]
pub use self::__CVPixelBuffer::CVPixelBufferGetTypeID;
#[cfg(all(
    feature = "CVBuffer",
    feature = "CVImageBuffer",
    feature = "CVPixelBuffer"
))]
pub use self::__CVPixelBuffer::CVPixelBufferGetWidth;
#[cfg(all(
    feature = "CVBuffer",
    feature = "CVImageBuffer",
    feature = "CVPixelBuffer"
))]
pub use self::__CVPixelBuffer::CVPixelBufferGetWidthOfPlane;
#[cfg(all(
    feature = "CVBuffer",
    feature = "CVImageBuffer",
    feature = "CVPixelBuffer"
))]
pub use self::__CVPixelBuffer::CVPixelBufferIsCompatibleWithAttributes;
#[cfg(all(
    feature = "CVBuffer",
    feature = "CVImageBuffer",
    feature = "CVPixelBuffer"
))]
pub use self::__CVPixelBuffer::CVPixelBufferIsPlanar;
#[cfg(all(feature = "CVBase", feature = "CVPixelBuffer"))]
pub use self::__CVPixelBuffer::CVPixelBufferLockFlags;
#[cfg(feature = "CVPixelBuffer")]
pub use self::__CVPixelBuffer::CVPixelBufferReleaseBytesCallback;
#[cfg(feature = "CVPixelBuffer")]
pub use self::__CVPixelBuffer::CVPixelBufferReleasePlanarBytesCallback;
#[cfg(feature = "CVPixelBuffer")]
pub use self::__CVPixelBuffer::CVPlanarComponentInfo;
#[cfg(feature = "CVPixelBuffer")]
pub use self::__CVPixelBuffer::CVPlanarPixelBufferInfo;
#[cfg(feature = "CVPixelBuffer")]
pub use self::__CVPixelBuffer::CVPlanarPixelBufferInfo_YCbCrBiPlanar;
#[cfg(feature = "CVPixelBuffer")]
pub use self::__CVPixelBuffer::CVPlanarPixelBufferInfo_YCbCrPlanar;
#[cfg(feature = "CVPixelBufferPool")]
pub use self::__CVPixelBufferPool::CVPixelBufferPool;
#[cfg(all(feature = "CVBase", feature = "CVPixelBufferPool"))]
pub use self::__CVPixelBufferPool::CVPixelBufferPoolFlushFlags;
