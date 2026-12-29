use crate::zip::format::magic::Magic;
use crate::zip::result::{ZipResult, invalid};
use core::any::type_name;
use std::io::{self, Read, Write};

macro_rules! zip_block {
    ($name:ident, $magic:ident, $error:literal, { $($field:ident: $ty:ty,)* }) => {
        #[derive(Clone, Copy, Debug, Default)]
        #[repr(C, packed)]
        pub struct $name {
            $(pub $field: $ty,)*
        }

        impl $name {
            pub(crate) fn parse<R: Read + ?Sized>(reader: &mut R) -> ZipResult<Self> {
                let mut bytes = [0; 4 + size_of::<Self>()];
                if let Err(e) = reader.read_exact(&mut bytes) {
                    if e.kind() == io::ErrorKind::UnexpectedEof {
                        return Err(invalid!("Unexpected end of {}", type_name::<Self>()));
                    }
                    return Err(e.into());
                }
                let mut bytes = &bytes[..];
                let mut magic = [0; 4];
                bytes.read_exact(&mut magic)?;
                if Magic::from_le_bytes(magic) != Magic::$magic {
                    return Err(invalid!($error));
                }
                Ok(Self {
                    $($field: {
                        let mut value = [0; size_of::<$ty>()];
                        bytes.read_exact(&mut value)?;
                        <$ty>::from_le_bytes(value)
                    },)*
                })
            }

            pub(crate) fn write<W: Write + ?Sized>(self, writer: &mut W) -> ZipResult<()> {
                let mut bytes = [0; 4 + size_of::<Self>()];
                let mut out = &mut bytes[..];
                out.write_all(&Magic::$magic.to_le_bytes())?;
                $(out.write_all(&self.$field.to_le_bytes())?;)*
                writer.write_all(&bytes)?;
                Ok(())
            }
        }
    };
}

zip_block!(ZipCentralEntryBlock, CENTRAL_DIRECTORY_HEADER_SIGNATURE, "Invalid Central Directory header", {
    version_made_by: u16,
    version_to_extract: u16,
    flags: u16,
    compression_method: u16,
    last_mod_time: u16,
    last_mod_date: u16,
    crc32: u32,
    compressed_size: u32,
    uncompressed_size: u32,
    file_name_length: u16,
    extra_field_length: u16,
    file_comment_length: u16,
    disk_number: u16,
    internal_file_attributes: u16,
    external_file_attributes: u32,
    offset: u32,
});
impl ZipEntryBlock for ZipCentralEntryBlock {
    fn get_uncompressed_size(&self) -> u32 {
        self.uncompressed_size
    }
    fn get_compressed_size(&self) -> u32 {
        self.compressed_size
    }
    fn get_header_start(&self) -> Option<u32> {
        Some(self.offset)
    }
}
pub(crate) trait ZipEntryBlock {
    fn get_uncompressed_size(&self) -> u32;
    fn get_compressed_size(&self) -> u32;
    fn get_header_start(&self) -> Option<u32>;
}
zip_block!(ZipLocalEntryBlock, LOCAL_FILE_HEADER_SIGNATURE, "Invalid local file header", {
    version_made_by: u16,
    flags: u16,
    compression_method: u16,
    last_mod_time: u16,
    last_mod_date: u16,
    crc32: u32,
    compressed_size: u32,
    uncompressed_size: u32,
    file_name_length: u16,
    extra_field_length: u16,
});
impl ZipEntryBlock for ZipLocalEntryBlock {
    fn get_uncompressed_size(&self) -> u32 {
        self.uncompressed_size
    }
    fn get_compressed_size(&self) -> u32 {
        self.compressed_size
    }
    fn get_header_start(&self) -> Option<u32> {
        None
    }
}
zip_block!(Zip32CDEBlock, CENTRAL_DIRECTORY_END_SIGNATURE, "Invalid Central Directory End header", {
    disk_number: u16,
    disk_with_central_directory: u16,
    number_of_files_on_this_disk: u16,
    number_of_files: u16,
    central_directory_size: u32,
    central_directory_offset: u32,
    zip_file_comment_length: u16,
});
#[derive(Debug)]
pub struct Zip32CentralDirectoryEnd {
    pub disk_number: u16,
    pub disk_with_central_directory: u16,
    pub number_of_files_on_this_disk: u16,
    pub number_of_files: u16,
    pub central_directory_size: u32,
    pub central_directory_offset: u32,
    pub zip_file_comment: Box<[u8]>,
}
impl Zip32CentralDirectoryEnd {
    fn into_block_and_comment(self) -> (Zip32CDEBlock, Box<[u8]>) {
        let Self {
            disk_number,
            disk_with_central_directory,
            number_of_files_on_this_disk,
            number_of_files,
            central_directory_size,
            central_directory_offset,
            zip_file_comment,
        } = self;
        let block = Zip32CDEBlock {
            disk_number,
            disk_with_central_directory,
            number_of_files_on_this_disk,
            number_of_files,
            central_directory_size,
            central_directory_offset,
            zip_file_comment_length: zip_file_comment.len() as u16,
        };
        (block, zip_file_comment)
    }
    pub fn parse<T: Read + ?Sized>(reader: &mut T) -> ZipResult<Zip32CentralDirectoryEnd> {
        let Zip32CDEBlock {
            disk_number,
            disk_with_central_directory,
            number_of_files_on_this_disk,
            number_of_files,
            central_directory_size,
            central_directory_offset,
            zip_file_comment_length,
            ..
        } = Zip32CDEBlock::parse(reader)?;
        let mut zip_file_comment = vec![0u8; zip_file_comment_length as usize].into_boxed_slice();
        if let Err(e) = reader.read_exact(&mut zip_file_comment) {
            if e.kind() == io::ErrorKind::UnexpectedEof {
                return Err(invalid!("EOCD comment exceeds file boundary"));
            }
            return Err(e.into());
        }
        Ok(Zip32CentralDirectoryEnd {
            disk_number,
            disk_with_central_directory,
            number_of_files_on_this_disk,
            number_of_files,
            central_directory_size,
            central_directory_offset,
            zip_file_comment,
        })
    }
    pub fn write<T: Write>(self, writer: &mut T) -> ZipResult<()> {
        let (block, comment) = self.into_block_and_comment();
        if comment.len() > u16::MAX as usize {
            return Err(invalid!("EOCD comment length exceeds u16::MAX"));
        }
        block.write(writer)?;
        writer.write_all(&comment)?;
        Ok(())
    }
    #[must_use]
    pub fn may_be_zip64(&self) -> bool {
        self.number_of_files == u16::MAX
            || self.central_directory_size == u32::MAX
            || self.central_directory_offset == u32::MAX
    }
}
zip_block!(Zip64CentralDirectoryEndLocator, ZIP64_CENTRAL_DIRECTORY_END_LOCATOR_SIGNATURE, "Invalid ZIP64 End of Central Directory Locator header", {
    disk_with_central_directory: u32,
    end_of_central_directory_offset: u64,
    number_of_disks: u32,
});
zip_block!(Zip64CentralDirectoryEnd, ZIP64_CENTRAL_DIRECTORY_END_SIGNATURE, "Invalid ZIP64 Central Directory End header", {
    record_size: u64,
    version_made_by: u16,
    version_needed_to_extract: u16,
    disk_number: u32,
    disk_with_central_directory: u32,
    number_of_files_on_this_disk: u64,
    number_of_files: u64,
    central_directory_size: u64,
    central_directory_offset: u64,
});
impl Zip64CentralDirectoryEnd {
    pub(crate) const MIN_FULL_SIZE: usize = size_of::<Self>();
    pub(crate) const MIN_SIZE: usize = Self::MIN_FULL_SIZE - size_of::<u64>();
    pub(crate) const RECORD_OVERHEAD: u64 = (size_of::<Magic>() + size_of::<u64>()) as u64;

    pub(crate) fn read_record<T: Read + ?Sized>(reader: &mut T, max_size: u64) -> ZipResult<Self> {
        let record = Self::parse(reader)?;
        if record.record_size < (Self::MIN_SIZE - size_of::<Magic>()) as u64 {
            return Err(invalid!("Low EOCD64 record size"));
        }
        if record.record_size.saturating_add(Self::RECORD_OVERHEAD) > max_size {
            return Err(invalid!("EOCD64 extends beyond EOCD64 locator"));
        }
        let extra = record.record_size.saturating_sub(Self::MIN_SIZE as u64);
        if extra > 0 && io::copy(&mut reader.take(extra), &mut io::sink())? != extra {
            return Err(invalid!(
                "EOCD64 extensible data sector exceeds file boundary"
            ));
        }
        Ok(record)
    }
}
pub(crate) struct DataAndPosition<T> {
    pub data: T,
    pub position: u64,
}
impl<T> From<(T, u64)> for DataAndPosition<T> {
    fn from(value: (T, u64)) -> Self {
        Self {
            data: value.0,
            position: value.1,
        }
    }
}
pub(crate) struct CentralDirectoryEndInfo {
    pub eocd: DataAndPosition<Zip32CentralDirectoryEnd>,
    pub eocd64: Option<DataAndPosition<Zip64CentralDirectoryEnd>>,
    pub archive_offset: u64,
}
impl CentralDirectoryEndInfo {
    pub(crate) fn central_directory_abuts_end(&self) -> bool {
        let (relative_offset, size, end) = match &self.eocd64 {
            Some(eocd64) => (
                eocd64.data.central_directory_offset,
                eocd64.data.central_directory_size,
                eocd64.position,
            ),
            None => (
                u64::from(self.eocd.data.central_directory_offset),
                u64::from(self.eocd.data.central_directory_size),
                self.eocd.position,
            ),
        };
        relative_offset
            .checked_add(self.archive_offset)
            .and_then(|start| start.checked_add(size))
            == Some(end)
    }
}
