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
#[link(name = "CoreMedia", kind = "framework")]
extern "C" {}
#[cfg(feature = "CMBase")]
#[path = "CMBase.rs"]
mod __CMBase;
#[cfg(feature = "CMFormatDescription")]
#[path = "CMFormatDescription.rs"]
mod __CMFormatDescription;
#[cfg(feature = "CMSampleBuffer")]
#[path = "CMSampleBuffer.rs"]
mod __CMSampleBuffer;
#[cfg(feature = "CMSync")]
#[path = "CMSync.rs"]
mod __CMSync;
#[cfg(feature = "CMTag")]
#[path = "CMTag.rs"]
mod __CMTag;
#[cfg(feature = "CMTagCollection")]
#[path = "CMTagCollection.rs"]
mod __CMTagCollection;
#[cfg(feature = "CMTaggedBufferGroup")]
#[path = "CMTaggedBufferGroup.rs"]
mod __CMTaggedBufferGroup;
#[cfg(feature = "CMTime")]
#[path = "CMTime.rs"]
mod __CMTime;
#[cfg(feature = "CMTimeRange")]
#[path = "CMTimeRange.rs"]
mod __CMTimeRange;
#[cfg(feature = "CMBase")]
pub use self::__CMBase::CMItemCount;
#[cfg(feature = "CMBase")]
pub use self::__CMBase::CMItemIndex;
#[cfg(feature = "CMBase")]
pub use self::__CMBase::CMPersistentTrackID;
#[cfg(feature = "CMFormatDescription")]
pub use self::__CMFormatDescription::CMAudioCodecType;
#[cfg(feature = "CMFormatDescription")]
pub use self::__CMFormatDescription::CMAudioFormatDescription;
#[cfg(feature = "CMFormatDescription")]
pub use self::__CMFormatDescription::CMAudioFormatDescriptionCreateSummary;
#[cfg(feature = "CMFormatDescription")]
pub use self::__CMFormatDescription::CMAudioFormatDescriptionEqual;
#[cfg(feature = "CMFormatDescription")]
pub use self::__CMFormatDescription::CMAudioFormatDescriptionGetMagicCookie;
#[cfg(feature = "CMFormatDescription")]
pub use self::__CMFormatDescription::CMAudioFormatDescriptionMask;
#[cfg(feature = "CMFormatDescription")]
pub use self::__CMFormatDescription::CMClosedCaptionFormatDescription;
#[cfg(feature = "CMFormatDescription")]
pub use self::__CMFormatDescription::CMClosedCaptionFormatType;
#[cfg(feature = "CMFormatDescription")]
pub use self::__CMFormatDescription::CMFormatDescription;
#[cfg(feature = "CMFormatDescription")]
pub use self::__CMFormatDescription::CMMediaType;
#[cfg(feature = "CMFormatDescription")]
pub use self::__CMFormatDescription::CMMetadataFormatDescription;
#[cfg(feature = "CMFormatDescription")]
pub use self::__CMFormatDescription::CMMetadataFormatDescriptionCreateByMergingMetadataFormatDescriptions;
#[cfg(feature = "CMFormatDescription")]
pub use self::__CMFormatDescription::CMMetadataFormatDescriptionCreateWithKeys;
#[cfg(feature = "CMFormatDescription")]
pub use self::__CMFormatDescription::CMMetadataFormatDescriptionCreateWithMetadataFormatDescriptionAndMetadataSpecifications;
#[cfg(feature = "CMFormatDescription")]
pub use self::__CMFormatDescription::CMMetadataFormatDescriptionCreateWithMetadataSpecifications;
#[cfg(feature = "CMFormatDescription")]
pub use self::__CMFormatDescription::CMMetadataFormatDescriptionGetIdentifiers;
#[cfg(feature = "CMFormatDescription")]
pub use self::__CMFormatDescription::CMMetadataFormatDescriptionGetKeyWithLocalID;
#[cfg(feature = "CMFormatDescription")]
pub use self::__CMFormatDescription::CMMetadataFormatType;
#[cfg(feature = "CMFormatDescription")]
pub use self::__CMFormatDescription::CMMuxedFormatDescription;
#[cfg(feature = "CMFormatDescription")]
pub use self::__CMFormatDescription::CMMuxedFormatDescriptionCreate;
#[cfg(feature = "CMFormatDescription")]
pub use self::__CMFormatDescription::CMMuxedStreamType;
#[cfg(feature = "CMFormatDescription")]
pub use self::__CMFormatDescription::CMPixelFormatType;
#[cfg(feature = "CMFormatDescription")]
pub use self::__CMFormatDescription::CMSubtitleFormatType;
#[cfg(feature = "CMFormatDescription")]
pub use self::__CMFormatDescription::CMTaggedBufferGroupFormatDescription;
#[cfg(feature = "CMFormatDescription")]
pub use self::__CMFormatDescription::CMTaggedBufferGroupFormatType;
#[cfg(feature = "CMFormatDescription")]
pub use self::__CMFormatDescription::CMTextDisplayFlags;
#[cfg(feature = "CMFormatDescription")]
pub use self::__CMFormatDescription::CMTextFormatDescription;
#[cfg(feature = "CMFormatDescription")]
pub use self::__CMFormatDescription::CMTextFormatDescriptionGetDefaultTextBox;
#[cfg(feature = "CMFormatDescription")]
pub use self::__CMFormatDescription::CMTextFormatDescriptionGetDisplayFlags;
#[cfg(feature = "CMFormatDescription")]
pub use self::__CMFormatDescription::CMTextFormatDescriptionGetFontName;
#[cfg(feature = "CMFormatDescription")]
pub use self::__CMFormatDescription::CMTextFormatDescriptionGetJustification;
#[cfg(feature = "CMFormatDescription")]
pub use self::__CMFormatDescription::CMTextFormatType;
#[cfg(feature = "CMFormatDescription")]
pub use self::__CMFormatDescription::CMTextJustificationValue;
#[cfg(feature = "CMFormatDescription")]
pub use self::__CMFormatDescription::CMTimeCodeFormatDescription;
#[cfg(all(feature = "CMFormatDescription", feature = "CMTime"))]
pub use self::__CMFormatDescription::CMTimeCodeFormatDescriptionCreate;
#[cfg(feature = "CMFormatDescription")]
pub use self::__CMFormatDescription::CMTimeCodeFormatDescriptionGetFrameQuanta;
#[cfg(feature = "CMFormatDescription")]
pub use self::__CMFormatDescription::CMTimeCodeFormatDescriptionGetTimeCodeFlags;
#[cfg(feature = "CMFormatDescription")]
pub use self::__CMFormatDescription::CMTimeCodeFormatType;
#[cfg(feature = "CMFormatDescription")]
pub use self::__CMFormatDescription::CMVideoCodecType;
#[cfg(feature = "CMFormatDescription")]
pub use self::__CMFormatDescription::CMVideoDimensions;
#[cfg(feature = "CMFormatDescription")]
pub use self::__CMFormatDescription::CMVideoFormatDescription;
#[cfg(feature = "CMFormatDescription")]
pub use self::__CMFormatDescription::CMVideoFormatDescriptionCopyTagCollectionArray;
#[cfg(feature = "CMFormatDescription")]
pub use self::__CMFormatDescription::CMVideoFormatDescriptionCreate;
#[cfg(feature = "CMFormatDescription")]
pub use self::__CMFormatDescription::CMVideoFormatDescriptionCreateFromH264ParameterSets;
#[cfg(feature = "CMFormatDescription")]
pub use self::__CMFormatDescription::CMVideoFormatDescriptionCreateFromHEVCParameterSets;
#[cfg(feature = "CMFormatDescription")]
pub use self::__CMFormatDescription::CMVideoFormatDescriptionGetCleanAperture;
#[cfg(feature = "CMFormatDescription")]
pub use self::__CMFormatDescription::CMVideoFormatDescriptionGetDimensions;
#[cfg(feature = "CMFormatDescription")]
pub use self::__CMFormatDescription::CMVideoFormatDescriptionGetExtensionKeysCommonWithImageBuffers;
#[cfg(feature = "CMFormatDescription")]
pub use self::__CMFormatDescription::CMVideoFormatDescriptionGetH264ParameterSetAtIndex;
#[cfg(feature = "CMFormatDescription")]
pub use self::__CMFormatDescription::CMVideoFormatDescriptionGetHEVCParameterSetAtIndex;
#[cfg(feature = "CMFormatDescription")]
pub use self::__CMFormatDescription::CMVideoFormatDescriptionGetPresentationDimensions;
#[cfg(feature = "CMSampleBuffer")]
pub use self::__CMSampleBuffer::CMSampleBuffer;
#[cfg(feature = "CMSampleBuffer")]
pub use self::__CMSampleBuffer::CMSampleBufferInvalidateCallback;
#[cfg(feature = "CMSampleBuffer")]
pub use self::__CMSampleBuffer::CMSampleBufferMakeDataReadyCallback;
#[cfg(all(feature = "CMSampleBuffer", feature = "CMTime"))]
pub use self::__CMSampleBuffer::CMSampleTimingInfo;
#[cfg(feature = "CMSync")]
pub use self::__CMSync::CMClock;
#[cfg(feature = "CMSync")]
pub use self::__CMSync::CMClockOrTimebase;
#[cfg(all(feature = "CMSync", feature = "CMTime"))]
pub use self::__CMSync::CMSyncConvertTime;
#[cfg(feature = "CMSync")]
pub use self::__CMSync::CMSyncGetRelativeRate;
#[cfg(all(feature = "CMSync", feature = "CMTime"))]
pub use self::__CMSync::CMSyncGetRelativeRateAndAnchorTime;
#[cfg(all(feature = "CMSync", feature = "CMTime"))]
pub use self::__CMSync::CMSyncGetTime;
#[cfg(feature = "CMSync")]
pub use self::__CMSync::CMSyncMightDrift;
#[cfg(feature = "CMSync")]
pub use self::__CMSync::CMTimebase;
#[cfg(feature = "CMTag")]
pub use self::__CMTag::CMPackingType;
#[cfg(feature = "CMTag")]
pub use self::__CMTag::CMProjectionType;
#[cfg(feature = "CMTag")]
pub use self::__CMTag::CMStereoViewComponents;
#[cfg(feature = "CMTag")]
pub use self::__CMTag::CMStereoViewInterpretationOptions;
#[cfg(feature = "CMTag")]
pub use self::__CMTag::CMTag;
#[cfg(feature = "CMTag")]
pub use self::__CMTag::CMTagCategory;
#[cfg(feature = "CMTag")]
pub use self::__CMTag::CMTagDataType;
#[cfg(feature = "CMTag")]
pub use self::__CMTag::CMTagError;
#[cfg(feature = "CMTag")]
pub use self::__CMTag::CMTagValue;
#[cfg(feature = "CMTagCollection")]
pub use self::__CMTagCollection::CMMutableTagCollection;
#[cfg(feature = "CMTagCollection")]
pub use self::__CMTagCollection::CMTagCollection;
#[cfg(all(feature = "CMTag", feature = "CMTagCollection"))]
pub use self::__CMTagCollection::CMTagCollectionApplierFunction;
#[cfg(feature = "CMTagCollection")]
pub use self::__CMTagCollection::CMTagCollectionError;
#[cfg(all(feature = "CMTag", feature = "CMTagCollection"))]
pub use self::__CMTagCollection::CMTagCollectionTagFilterFunction;
#[cfg(all(
    feature = "CMFormatDescription",
    feature = "CMSampleBuffer",
    feature = "CMTaggedBufferGroup",
    feature = "CMTime"
))]
pub use self::__CMTaggedBufferGroup::CMSampleBufferCreateForTaggedBufferGroup;
#[cfg(feature = "CMTaggedBufferGroup")]
pub use self::__CMTaggedBufferGroup::CMTaggedBufferGroup;
#[cfg(feature = "CMTaggedBufferGroup")]
pub use self::__CMTaggedBufferGroup::CMTaggedBufferGroupError;
#[cfg(feature = "CMTime")]
pub use self::__CMTime::kCMTimeZero;
#[cfg(feature = "CMTime")]
pub use self::__CMTime::CMTime;
#[cfg(feature = "CMTime")]
pub use self::__CMTime::CMTimeEpoch;
#[cfg(feature = "CMTime")]
pub use self::__CMTime::CMTimeFlags;
#[cfg(feature = "CMTime")]
pub use self::__CMTime::CMTimeRoundingMethod;
#[cfg(feature = "CMTime")]
pub use self::__CMTime::CMTimeScale;
#[cfg(feature = "CMTime")]
pub use self::__CMTime::CMTimeValue;
#[cfg(all(feature = "CMTime", feature = "CMTimeRange"))]
pub use self::__CMTimeRange::CMTimeMapping;
#[cfg(all(feature = "CMTime", feature = "CMTimeRange"))]
pub use self::__CMTimeRange::CMTimeRange;
