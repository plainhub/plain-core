// Native media declarations adapted from objc2 0.3.2 (SOURCE.json).
#![allow(non_snake_case, non_upper_case_globals)]

use core::{
    cell::UnsafeCell,
    marker::{PhantomData, PhantomPinned},
};
use dispatch2::DispatchQueue;
use objc2::__framework_prelude::*;
use objc2::cf_objc2_type;
use objc2_foundation::*;

#[link(name = "CoreMedia", kind = "framework")]
unsafe extern "C" {
    pub static kCMTimeZero: CMTime;
}

type CMTimeValue = i64;
pub type CMTimeScale = i32;
pub type CMTimeEpoch = i64;
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CMTimeFlags(pub u32);
unsafe impl Encode for CMTimeFlags {
    const ENCODING: Encoding = u32::ENCODING;
}
unsafe impl RefEncode for CMTimeFlags {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Self::ENCODING);
}
#[repr(C, packed(4))]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CMTime {
    pub value: CMTimeValue,
    pub timescale: CMTimeScale,
    pub flags: CMTimeFlags,
    pub epoch: CMTimeEpoch,
}
unsafe impl Encode for CMTime {
    const ENCODING: Encoding = Encoding::Struct(
        "?",
        &[
            <CMTimeValue>::ENCODING,
            <CMTimeScale>::ENCODING,
            <CMTimeFlags>::ENCODING,
            <CMTimeEpoch>::ENCODING,
        ],
    );
}
unsafe impl RefEncode for CMTime {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Self::ENCODING);
}

#[cfg(target_pointer_width = "64")]
type CGFloat = f64;
#[cfg(not(target_pointer_width = "64"))]
type CGFloat = f32;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct CGSize {
    pub width: CGFloat,
    pub height: CGFloat,
}
unsafe impl Encode for CGSize {
    const ENCODING: Encoding = Encoding::Struct(
        if cfg!(all(target_os = "macos", target_pointer_width = "32")) {
            "_NSSize"
        } else {
            "CGSize"
        },
        &[CGFloat::ENCODING; 2],
    );
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct CGAffineTransform {
    pub a: CGFloat,
    pub b: CGFloat,
    pub c: CGFloat,
    pub d: CGFloat,
    pub tx: CGFloat,
    pub ty: CGFloat,
}
unsafe impl Encode for CGAffineTransform {
    const ENCODING: Encoding = Encoding::Struct("CGAffineTransform", &[CGFloat::ENCODING; 6]);
}

#[repr(C)]
pub struct CMFormatDescription {
    inner: [u8; 0],
    _p: UnsafeCell<PhantomData<(*const UnsafeCell<()>, PhantomPinned)>>,
}
cf_objc2_type!(
    unsafe impl RefEncode<"opaqueCMFormatDescription"> for CMFormatDescription {}
);

#[repr(C)]
pub struct CMSampleBuffer {
    inner: [u8; 0],
    _p: UnsafeCell<PhantomData<(*const UnsafeCell<()>, PhantomPinned)>>,
}
cf_objc2_type!(
    unsafe impl RefEncode<"opaqueCMSampleBuffer"> for CMSampleBuffer {}
);

unsafe extern "C-unwind" {
    // The sample owns its format description for the duration of the borrow.
    pub fn CMSampleBufferGetFormatDescription(
        sample: &CMSampleBuffer,
    ) -> Option<&CMFormatDescription>;
}

#[link(name = "CoreVideo", kind = "framework")]
unsafe extern "C" {
    // Core Video's CFString key is toll-free bridged to NSString.
    pub static kCVPixelBufferPixelFormatTypeKey: &'static NSString;
}

pub const kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange: u32 = 0x34323076;

#[link(name = "AVFoundation", kind = "framework")]
unsafe extern "C" {
    pub static AVFileTypeMPEG4: Option<&'static AVFileType>;
    pub static AVMediaTypeVideo: Option<&'static AVMediaType>;
    pub static AVMediaTypeAudio: Option<&'static AVMediaType>;
    pub static AVVideoCodecKey: Option<&'static NSString>;
    pub static AVVideoCodecTypeH264: Option<&'static AVVideoCodecType>;
    pub static AVVideoWidthKey: Option<&'static NSString>;
    pub static AVVideoHeightKey: Option<&'static NSString>;
}

pub type AVFileType = NSString;

pub type AVMediaType = NSString;

pub type AVVideoCodecType = NSString;

extern_class!(
    #[unsafe(super(NSObject))]
    #[derive(Debug, PartialEq, Eq, Hash)]
    pub struct AVAsset;
);
extern_conformance!(
    unsafe impl NSObjectProtocol for AVAsset {}
);
impl AVAsset {
    extern_methods!(
        #[unsafe(method(assetWithURL:))]
        #[unsafe(method_family = none)]
        pub unsafe fn assetWithURL(url: &NSURL) -> Retained<Self>;
        #[unsafe(method(duration))]
        #[unsafe(method_family = none)]
        pub unsafe fn duration(&self) -> CMTime;
        #[deprecated = "Use loadTracksWithMediaType:completionHandler: instead"]
        #[unsafe(method(tracksWithMediaType:))]
        #[unsafe(method_family = none)]
        pub unsafe fn tracksWithMediaType(
            &self,
            media_type: &AVMediaType,
        ) -> Retained<NSArray<AVAssetTrack>>;
    );
}

extern_class!(
    #[unsafe(super(NSObject))]
    #[derive(Debug, PartialEq, Eq, Hash)]
    pub struct AVAssetTrack;
);
extern_conformance!(
    unsafe impl NSObjectProtocol for AVAssetTrack {}
);
impl AVAssetTrack {
    extern_methods!(
        #[unsafe(method(extendedLanguageTag))]
        #[unsafe(method_family = none)]
        pub unsafe fn extendedLanguageTag(&self) -> Option<Retained<NSString>>;
        #[unsafe(method(naturalSize))]
        #[unsafe(method_family = none)]
        pub unsafe fn naturalSize(&self) -> CGSize;
        #[unsafe(method(preferredTransform))]
        #[unsafe(method_family = none)]
        pub unsafe fn preferredTransform(&self) -> CGAffineTransform;
    );
}

#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AVAssetReaderStatus(pub NSInteger);
impl AVAssetReaderStatus {
    pub const Reading: Self = Self(1);
    pub const Completed: Self = Self(2);
}
unsafe impl Encode for AVAssetReaderStatus {
    const ENCODING: Encoding = NSInteger::ENCODING;
}
unsafe impl RefEncode for AVAssetReaderStatus {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Self::ENCODING);
}
extern_class!(
    #[unsafe(super(NSObject))]
    #[derive(Debug, PartialEq, Eq, Hash)]
    pub struct AVAssetReader;
);
extern_conformance!(
    unsafe impl NSObjectProtocol for AVAssetReader {}
);
impl AVAssetReader {
    extern_methods!(
        #[unsafe(method(assetReaderWithAsset:error:_))]
        #[unsafe(method_family = none)]
        pub unsafe fn assetReaderWithAsset_error(
            asset: &AVAsset,
        ) -> Result<Retained<Self>, Retained<NSError>>;
        #[unsafe(method(status))]
        #[unsafe(method_family = none)]
        pub unsafe fn status(&self) -> AVAssetReaderStatus;
        #[unsafe(method(error))]
        #[unsafe(method_family = none)]
        pub unsafe fn error(&self) -> Option<Retained<NSError>>;
        #[unsafe(method(canAddOutput:))]
        #[unsafe(method_family = none)]
        pub unsafe fn canAddOutput(&self, output: &AVAssetReaderOutput) -> bool;
        #[unsafe(method(addOutput:))]
        #[unsafe(method_family = none)]
        pub unsafe fn addOutput(&self, output: &AVAssetReaderOutput);
        #[unsafe(method(startReading))]
        #[unsafe(method_family = none)]
        pub unsafe fn startReading(&self) -> bool;
        #[unsafe(method(cancelReading))]
        #[unsafe(method_family = none)]
        pub unsafe fn cancelReading(&self);
    );
}

extern_class!(
    #[unsafe(super(NSObject))]
    #[derive(Debug, PartialEq, Eq, Hash)]
    pub struct AVAssetReaderOutput;
);
extern_conformance!(
    unsafe impl NSObjectProtocol for AVAssetReaderOutput {}
);
impl AVAssetReaderOutput {
    extern_methods!(
        #[unsafe(method(setAlwaysCopiesSampleData:))]
        #[unsafe(method_family = none)]
        pub unsafe fn setAlwaysCopiesSampleData(&self, always_copies_sample_data: bool);
        #[unsafe(method(copyNextSampleBuffer))]
        #[unsafe(method_family = copy)]
        pub unsafe fn copyNextSampleBuffer(&self) -> Option<Retained<CMSampleBuffer>>;
    );
}
extern_class!(
    #[unsafe(super(AVAssetReaderOutput, NSObject))]
    #[derive(Debug, PartialEq, Eq, Hash)]
    pub struct AVAssetReaderTrackOutput;
);
extern_conformance!(
    unsafe impl NSObjectProtocol for AVAssetReaderTrackOutput {}
);
impl AVAssetReaderTrackOutput {
    extern_methods!(
        #[unsafe(method(initWithTrack:outputSettings:))]
        #[unsafe(method_family = init)]
        pub unsafe fn initWithTrack_outputSettings(
            this: Allocated<Self>,
            track: &AVAssetTrack,
            output_settings: Option<&NSDictionary<NSString, AnyObject>>,
        ) -> Retained<Self>;
    );
}

#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AVAssetWriterStatus(pub NSInteger);
impl AVAssetWriterStatus {
    pub const Writing: Self = Self(1);
    pub const Completed: Self = Self(2);
}
unsafe impl Encode for AVAssetWriterStatus {
    const ENCODING: Encoding = NSInteger::ENCODING;
}
unsafe impl RefEncode for AVAssetWriterStatus {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Self::ENCODING);
}
extern_class!(
    #[unsafe(super(NSObject))]
    #[derive(Debug, PartialEq, Eq, Hash)]
    pub struct AVAssetWriter;
);
extern_conformance!(
    unsafe impl NSObjectProtocol for AVAssetWriter {}
);
impl AVAssetWriter {
    extern_methods!(
        #[unsafe(method(assetWriterWithURL:fileType:error:_))]
        #[unsafe(method_family = none)]
        pub unsafe fn assetWriterWithURL_fileType_error(
            output_url: &NSURL,
            output_file_type: &AVFileType,
        ) -> Result<Retained<Self>, Retained<NSError>>;
        #[unsafe(method(status))]
        #[unsafe(method_family = none)]
        pub unsafe fn status(&self) -> AVAssetWriterStatus;
        #[unsafe(method(error))]
        #[unsafe(method_family = none)]
        pub unsafe fn error(&self) -> Option<Retained<NSError>>;
        #[unsafe(method(setShouldOptimizeForNetworkUse:))]
        #[unsafe(method_family = none)]
        pub unsafe fn setShouldOptimizeForNetworkUse(&self, should_optimize_for_network_use: bool);
        #[unsafe(method(canApplyOutputSettings:forMediaType:))]
        #[unsafe(method_family = none)]
        pub unsafe fn canApplyOutputSettings_forMediaType(
            &self,
            output_settings: Option<&NSDictionary<NSString, AnyObject>>,
            media_type: &AVMediaType,
        ) -> bool;
        #[unsafe(method(canAddInput:))]
        #[unsafe(method_family = none)]
        pub unsafe fn canAddInput(&self, input: &AVAssetWriterInput) -> bool;
        #[unsafe(method(addInput:))]
        #[unsafe(method_family = none)]
        pub unsafe fn addInput(&self, input: &AVAssetWriterInput);
        #[unsafe(method(startWriting))]
        #[unsafe(method_family = none)]
        pub unsafe fn startWriting(&self) -> bool;
        #[unsafe(method(startSessionAtSourceTime:))]
        #[unsafe(method_family = none)]
        pub unsafe fn startSessionAtSourceTime(&self, start_time: CMTime);
        #[unsafe(method(cancelWriting))]
        #[unsafe(method_family = none)]
        pub unsafe fn cancelWriting(&self);
        #[unsafe(method(finishWritingWithCompletionHandler:))]
        #[unsafe(method_family = none)]
        pub unsafe fn finishWritingWithCompletionHandler(
            &self,
            handler: &block2::DynBlock<dyn Fn()>,
        );
    );
}

extern_class!(
    #[unsafe(super(NSObject))]
    #[derive(Debug, PartialEq, Eq, Hash)]
    pub struct AVAssetWriterInput;
);
extern_conformance!(
    unsafe impl NSObjectProtocol for AVAssetWriterInput {}
);
impl AVAssetWriterInput {
    extern_methods!(
        #[unsafe(method(assetWriterInputWithMediaType:outputSettings:))]
        #[unsafe(method_family = none)]
        pub unsafe fn assetWriterInputWithMediaType_outputSettings(
            media_type: &AVMediaType,
            output_settings: Option<&NSDictionary<NSString, AnyObject>>,
        ) -> Retained<Self>;
        #[unsafe(method(assetWriterInputWithMediaType:outputSettings:sourceFormatHint:))]
        #[unsafe(method_family = none)]
        pub unsafe fn assetWriterInputWithMediaType_outputSettings_sourceFormatHint(
            media_type: &AVMediaType,
            output_settings: Option<&NSDictionary<NSString, AnyObject>>,
            source_format_hint: Option<&CMFormatDescription>,
        ) -> Retained<Self>;
        #[unsafe(method(isReadyForMoreMediaData))]
        #[unsafe(method_family = none)]
        pub unsafe fn isReadyForMoreMediaData(&self) -> bool;
        #[unsafe(method(requestMediaDataWhenReadyOnQueue:usingBlock:))]
        #[unsafe(method_family = none)]
        pub unsafe fn requestMediaDataWhenReadyOnQueue_usingBlock(
            &self,
            queue: &DispatchQueue,
            block: &block2::DynBlock<dyn Fn()>,
        );
        #[unsafe(method(appendSampleBuffer:))]
        #[unsafe(method_family = none)]
        pub unsafe fn appendSampleBuffer(&self, sample_buffer: &CMSampleBuffer) -> bool;
        #[unsafe(method(markAsFinished))]
        #[unsafe(method_family = none)]
        pub unsafe fn markAsFinished(&self);
        #[unsafe(method(setExtendedLanguageTag:))]
        #[unsafe(method_family = none)]
        pub unsafe fn setExtendedLanguageTag(&self, extended_language_tag: Option<&NSString>);
        #[unsafe(method(setTransform:))]
        #[unsafe(method_family = none)]
        pub unsafe fn setTransform(&self, transform: CGAffineTransform);
    );
}
