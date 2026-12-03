use crate::audio_tags::TextEncoding;
use crate::audio_tags::error::Result;
use crate::audio_tags::id3::v2::frame::MUSICBRAINZ_UFID_OWNER;
use crate::audio_tags::id3::v2::tag::{new_binary_frame, new_text_frame, new_url_frame};
use crate::audio_tags::id3::v2::{
    ExtendedTextFrame, ExtendedUrlFrame, Frame, FrameId,
    UniqueFileIdentifierFrame,
};
use crate::audio_tags::macros::err;
use crate::audio_tags::tag::{ItemKey, ItemValue, TagItem, TagType};

fn frame_from_unknown_item(id: FrameId<'_>, item_value: ItemValue) -> Result<Frame<'_>> {
    match item_value {
        ItemValue::Text(text) => Ok(new_text_frame(id, text)),
        ItemValue::Locator(locator) => {
            if TextEncoding::verify_latin1(&locator) {
                Ok(new_url_frame(id, locator))
            } else {
                err!(TextDecode("ID3v2 URL frames must be Latin-1"));
            }
        }
        ItemValue::Binary(binary) => Ok(new_binary_frame(id, binary.clone())),
    }
}

impl From<TagItem> for Option<Frame<'static>> {
    fn from(input: TagItem) -> Self {
        let value;
        if let Ok(id) = input.key().try_into().map(FrameId::into_owned) {
            return frame_from_unknown_item(id, input.item_value).ok();
        }

        match input.item_key.map_key(TagType::Id3v2, true) {
            Some(desc) => match input.item_value {
                ItemValue::Text(text) => {
                    value = Frame::UserText(ExtendedTextFrame::new(
                        TextEncoding::UTF8,
                        String::from(desc),
                        text,
                    ))
                }
                ItemValue::Locator(locator) => {
                    value = Frame::UserUrl(ExtendedUrlFrame::new(
                        TextEncoding::UTF8,
                        String::from(desc),
                        locator,
                    ))
                }
                ItemValue::Binary(_) => return None,
            },
            None => match (input.item_key, input.item_value) {
                (ItemKey::MusicBrainzRecordingId, ItemValue::Text(recording_id)) => {
                    if !recording_id.is_ascii() {
                        return None;
                    }
                    let frame = UniqueFileIdentifierFrame::new(
                        MUSICBRAINZ_UFID_OWNER.to_owned(),
                        recording_id.into_bytes(),
                    );
                    value = Frame::UniqueFileIdentifier(frame);
                }
                _ => {
                    return None;
                }
            },
        }

        Some(value)
    }
}
