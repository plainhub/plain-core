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
#[cfg_attr(target_vendor = "apple", link(name = "Foundation", kind = "framework"))]
extern "C" {}
#[cfg(feature = "NSArray")]
#[path = "NSArray.rs"]
mod __NSArray;
#[cfg(feature = "NSData")]
#[path = "NSData.rs"]
mod __NSData;
#[cfg(feature = "NSDate")]
#[path = "NSDate.rs"]
mod __NSDate;
#[cfg(feature = "NSDictionary")]
#[path = "NSDictionary.rs"]
mod __NSDictionary;
#[cfg(feature = "NSError")]
#[path = "NSError.rs"]
mod __NSError;
#[cfg(feature = "NSItemProvider")]
#[path = "NSItemProvider.rs"]
mod __NSItemProvider;
#[cfg(feature = "NSLocale")]
#[path = "NSLocale.rs"]
mod __NSLocale;
#[cfg(feature = "NSObject")]
#[path = "NSObject.rs"]
mod __NSObject;
#[cfg(feature = "NSString")]
#[path = "NSString.rs"]
mod __NSString;
#[cfg(feature = "NSURL")]
#[path = "NSURL.rs"]
mod __NSURL;
#[cfg(feature = "NSUUID")]
#[path = "NSUUID.rs"]
mod __NSUUID;
#[cfg(feature = "NSValue")]
#[path = "NSValue.rs"]
mod __NSValue;
#[cfg(feature = "NSArray")]
pub use self::__NSArray::NSArray;
#[cfg(feature = "NSArray")]
pub use self::__NSArray::NSBinarySearchingOptions;
#[cfg(feature = "NSArray")]
pub use self::__NSArray::NSMutableArray;
#[cfg(feature = "NSData")]
pub use self::__NSData::NSData;
#[cfg(feature = "NSData")]
pub use self::__NSData::NSDataBase64DecodingOptions;
#[cfg(feature = "NSData")]
pub use self::__NSData::NSDataBase64EncodingOptions;
#[cfg(feature = "NSData")]
pub use self::__NSData::NSDataCompressionAlgorithm;
#[cfg(feature = "NSData")]
pub use self::__NSData::NSDataReadingOptions;
#[cfg(feature = "NSData")]
pub use self::__NSData::NSDataSearchOptions;
#[cfg(feature = "NSData")]
pub use self::__NSData::NSDataWritingOptions;
#[cfg(feature = "NSData")]
pub use self::__NSData::NSMutableData;
#[cfg(feature = "NSData")]
pub use self::__NSData::NSPurgeableData;
#[cfg(feature = "NSDate")]
pub use self::__NSDate::NSDate;
#[cfg(feature = "NSDate")]
pub use self::__NSDate::NSTimeInterval;
#[cfg(feature = "NSDictionary")]
pub use self::__NSDictionary::NSDictionary;
#[cfg(feature = "NSDictionary")]
pub use self::__NSDictionary::NSMutableDictionary;
#[cfg(feature = "NSError")]
pub use self::__NSError::NSError;
#[cfg(all(feature = "NSError", feature = "NSString"))]
pub use self::__NSError::NSErrorDomain;
#[cfg(all(feature = "NSError", feature = "NSString"))]
pub use self::__NSError::NSErrorUserInfoKey;
#[cfg(all(feature = "NSError", feature = "NSString"))]
pub use self::__NSError::NSLocalizedDescriptionKey;
#[cfg(feature = "NSError")]
pub use self::__NSError::NSObjectNSErrorRecoveryAttempting;
#[cfg(feature = "NSItemProvider")]
pub use self::__NSItemProvider::NSItemProvider;
#[cfg(feature = "NSItemProvider")]
pub use self::__NSItemProvider::NSItemProviderErrorCode;
#[cfg(feature = "NSItemProvider")]
pub use self::__NSItemProvider::NSItemProviderFileOptions;
#[cfg(feature = "NSItemProvider")]
pub use self::__NSItemProvider::NSItemProviderReading;
#[cfg(feature = "NSItemProvider")]
pub use self::__NSItemProvider::NSItemProviderRepresentationVisibility;
#[cfg(feature = "NSItemProvider")]
pub use self::__NSItemProvider::NSItemProviderWriting;
#[cfg(feature = "NSLocale")]
pub use self::__NSLocale::NSLocale;
#[cfg(all(feature = "NSLocale", feature = "NSString"))]
pub use self::__NSLocale::NSLocaleKey;
#[cfg(feature = "NSLocale")]
pub use self::__NSLocale::NSLocaleLanguageDirection;
#[cfg(feature = "NSObject")]
pub use self::__NSObject::NSCoding;
#[cfg(feature = "NSObject")]
pub use self::__NSObject::NSDeallocateObject;
#[cfg(feature = "NSObject")]
pub use self::__NSObject::NSDecrementExtraRefCountWasZero;
#[cfg(feature = "NSObject")]
pub use self::__NSObject::NSDiscardableContent;
#[cfg(feature = "NSObject")]
pub use self::__NSObject::NSExtraRefCount;
#[cfg(feature = "NSObject")]
pub use self::__NSObject::NSIncrementExtraRefCount;
#[cfg(feature = "NSObject")]
pub use self::__NSObject::NSObjectNSCoderMethods;
#[cfg(feature = "NSObject")]
pub use self::__NSObject::NSObjectNSDiscardableContentProxy;
#[cfg(feature = "NSObject")]
pub use self::__NSObject::NSSecureCoding;
#[cfg(feature = "NSString")]
pub use self::__NSString::unichar;
#[cfg(feature = "NSString")]
pub use self::__NSString::NSConstantString;
#[cfg(feature = "NSString")]
pub use self::__NSString::NSMutableString;
#[cfg(feature = "NSString")]
pub use self::__NSString::NSSimpleCString;
#[cfg(feature = "NSString")]
pub use self::__NSString::NSString;
#[cfg(feature = "NSString")]
pub use self::__NSString::NSStringCompareOptions;
#[cfg(feature = "NSString")]
pub use self::__NSString::NSStringEncoding;
#[cfg(feature = "NSString")]
pub use self::__NSString::NSStringEncodingConversionOptions;
#[cfg(feature = "NSString")]
pub use self::__NSString::NSStringEncodingDetectionOptionsKey;
#[cfg(feature = "NSString")]
pub use self::__NSString::NSStringEnumerationOptions;
#[cfg(feature = "NSString")]
pub use self::__NSString::NSStringTransform;
#[cfg(feature = "NSValue")]
pub use self::__NSValue::NSNumber;
#[cfg(feature = "NSValue")]
pub use self::__NSValue::NSValue;
#[cfg(feature = "NSURL")]
pub use self::__NSURL::NSFileSecurity;
#[cfg(feature = "NSURL")]
pub use self::__NSURL::NSURLBookmarkCreationOptions;
#[cfg(feature = "NSURL")]
pub use self::__NSURL::NSURLBookmarkFileCreationOptions;
#[cfg(feature = "NSURL")]
pub use self::__NSURL::NSURLBookmarkResolutionOptions;
#[cfg(feature = "NSURL")]
pub use self::__NSURL::NSURLComponents;
#[cfg(all(feature = "NSString", feature = "NSURL"))]
pub use self::__NSURL::NSURLFileProtectionType;
#[cfg(all(feature = "NSString", feature = "NSURL"))]
pub use self::__NSURL::NSURLFileResourceType;
#[cfg(feature = "NSURL")]
pub use self::__NSURL::NSURLQueryItem;
#[cfg(all(feature = "NSString", feature = "NSURL"))]
pub use self::__NSURL::NSURLResourceKey;
#[cfg(all(feature = "NSString", feature = "NSURL"))]
pub use self::__NSURL::NSURLThumbnailDictionaryItem;
#[cfg(all(feature = "NSString", feature = "NSURL"))]
pub use self::__NSURL::NSURLUbiquitousItemDownloadingStatus;
#[cfg(all(feature = "NSString", feature = "NSURL"))]
pub use self::__NSURL::NSURLUbiquitousSharedItemPermissions;
#[cfg(all(feature = "NSString", feature = "NSURL"))]
pub use self::__NSURL::NSURLUbiquitousSharedItemRole;
#[cfg(feature = "NSURL")]
pub use self::__NSURL::NSURL;
#[cfg(feature = "NSUUID")]
pub use self::__NSUUID::NSUUID;
