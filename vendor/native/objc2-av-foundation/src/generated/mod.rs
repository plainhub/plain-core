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
#[link(name = "AVFoundation", kind = "framework")]
extern "C" {}
#[cfg(feature = "AVAsset")]
#[path = "AVAsset.rs"]
mod __AVAsset;
#[cfg(feature = "AVAssetReader")]
#[path = "AVAssetReader.rs"]
mod __AVAssetReader;
#[cfg(feature = "AVAssetReaderOutput")]
#[path = "AVAssetReaderOutput.rs"]
mod __AVAssetReaderOutput;
#[cfg(feature = "AVAssetTrack")]
#[path = "AVAssetTrack.rs"]
mod __AVAssetTrack;
#[cfg(feature = "AVAssetWriter")]
#[path = "AVAssetWriter.rs"]
mod __AVAssetWriter;
#[cfg(feature = "AVAssetWriterInput")]
#[path = "AVAssetWriterInput.rs"]
mod __AVAssetWriterInput;
#[cfg(feature = "AVMediaFormat")]
#[path = "AVMediaFormat.rs"]
mod __AVMediaFormat;
#[cfg(feature = "AVVideoSettings")]
#[path = "AVVideoSettings.rs"]
mod __AVVideoSettings;
#[cfg(feature = "AVAsset")]
pub use self::__AVAsset::AVAsset;
#[cfg(feature = "AVAsset")]
pub use self::__AVAsset::AVAssetReferenceRestrictions;
#[cfg(feature = "AVAsset")]
pub use self::__AVAsset::AVFragmentMinding;
#[cfg(feature = "AVAsset")]
pub use self::__AVAsset::AVFragmentedAsset;
#[cfg(feature = "AVAsset")]
pub use self::__AVAsset::AVFragmentedAssetMinder;
#[cfg(feature = "AVAsset")]
pub use self::__AVAsset::AVMediaExtensionProperties;
#[cfg(feature = "AVAsset")]
pub use self::__AVAsset::AVURLAsset;
#[cfg(feature = "AVAssetReader")]
pub use self::__AVAssetReader::AVAssetReader;
#[cfg(feature = "AVAssetReader")]
pub use self::__AVAssetReader::AVAssetReaderStatus;
#[cfg(feature = "AVAssetReaderOutput")]
pub use self::__AVAssetReaderOutput::AVAssetReaderAudioMixOutput;
#[cfg(feature = "AVAssetReaderOutput")]
pub use self::__AVAssetReaderOutput::AVAssetReaderCaptionValidationHandling;
#[cfg(feature = "AVAssetReaderOutput")]
pub use self::__AVAssetReaderOutput::AVAssetReaderOutput;
#[cfg(feature = "AVAssetReaderOutput")]
pub use self::__AVAssetReaderOutput::AVAssetReaderOutputCaptionAdaptor;
#[cfg(feature = "AVAssetReaderOutput")]
pub use self::__AVAssetReaderOutput::AVAssetReaderOutputMetadataAdaptor;
#[cfg(feature = "AVAssetReaderOutput")]
pub use self::__AVAssetReaderOutput::AVAssetReaderSampleReferenceOutput;
#[cfg(feature = "AVAssetReaderOutput")]
pub use self::__AVAssetReaderOutput::AVAssetReaderTrackOutput;
#[cfg(feature = "AVAssetReaderOutput")]
pub use self::__AVAssetReaderOutput::AVAssetReaderVideoCompositionOutput;
#[cfg(feature = "AVAssetTrack")]
pub use self::__AVAssetTrack::AVAssetTrack;
#[cfg(feature = "AVAssetTrack")]
pub use self::__AVAssetTrack::AVFragmentedAssetTrack;
#[cfg(feature = "AVAssetTrack")]
pub use self::__AVAssetTrack::AVTrackAssociationType;
#[cfg(feature = "AVAssetWriter")]
pub use self::__AVAssetWriter::AVAssetWriter;
#[cfg(feature = "AVAssetWriter")]
pub use self::__AVAssetWriter::AVAssetWriterDelegate;
#[cfg(feature = "AVAssetWriter")]
pub use self::__AVAssetWriter::AVAssetWriterStatus;
#[cfg(feature = "AVAssetWriterInput")]
pub use self::__AVAssetWriterInput::AVAssetWriterInput;
#[cfg(feature = "AVAssetWriterInput")]
pub use self::__AVAssetWriterInput::AVAssetWriterInputCaptionAdaptor;
#[cfg(feature = "AVAssetWriterInput")]
pub use self::__AVAssetWriterInput::AVAssetWriterInputMediaDataLocation;
#[cfg(feature = "AVAssetWriterInput")]
pub use self::__AVAssetWriterInput::AVAssetWriterInputMetadataAdaptor;
#[cfg(feature = "AVAssetWriterInput")]
pub use self::__AVAssetWriterInput::AVAssetWriterInputPassDescription;
#[cfg(feature = "AVAssetWriterInput")]
pub use self::__AVAssetWriterInput::AVAssetWriterInputPixelBufferAdaptor;
#[cfg(feature = "AVAssetWriterInput")]
pub use self::__AVAssetWriterInput::AVAssetWriterInputTaggedPixelBufferGroupAdaptor;
#[cfg(feature = "AVMediaFormat")]
pub use self::__AVMediaFormat::AVFileType;
#[cfg(feature = "AVMediaFormat")]
pub use self::__AVMediaFormat::AVFileTypeMPEG4;
#[cfg(feature = "AVMediaFormat")]
pub use self::__AVMediaFormat::AVFileTypeProfile;
#[cfg(feature = "AVMediaFormat")]
pub use self::__AVMediaFormat::AVMediaCharacteristic;
#[cfg(feature = "AVMediaFormat")]
pub use self::__AVMediaFormat::AVMediaType;
#[cfg(feature = "AVMediaFormat")]
pub use self::__AVMediaFormat::AVMediaTypeAudio;
#[cfg(feature = "AVMediaFormat")]
pub use self::__AVMediaFormat::AVMediaTypeVideo;
#[cfg(feature = "AVMediaFormat")]
pub use self::__AVMediaFormat::AVVideoRange;
#[cfg(feature = "AVVideoSettings")]
pub use self::__AVVideoSettings::AVVideoApertureMode;
#[cfg(feature = "AVVideoSettings")]
pub use self::__AVVideoSettings::AVVideoCodecKey;
#[cfg(feature = "AVVideoSettings")]
pub use self::__AVVideoSettings::AVVideoCodecType;
#[cfg(feature = "AVVideoSettings")]
pub use self::__AVVideoSettings::AVVideoCodecTypeH264;
#[cfg(feature = "AVVideoSettings")]
pub use self::__AVVideoSettings::AVVideoHeightKey;
#[cfg(feature = "AVVideoSettings")]
pub use self::__AVVideoSettings::AVVideoWidthKey;
