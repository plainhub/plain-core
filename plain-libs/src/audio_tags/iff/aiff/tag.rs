use crate::audio_tags::error::LoftyError;
use crate::audio_tags::iff::chunk::Chunks;
use crate::audio_tags::tag::{
    Accessor, ItemKey, ItemValue, MergeTag, SplitTag, Tag, TagExt, TagItem, TagType,
};

use std::borrow::Cow;
use std::io::{SeekFrom, Write};

use crate::binary::BigEndian;

#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct Comment {
    pub timestamp: u32,

    pub marker_id: u16,

    pub text: String,
}

#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct AiffTextChunks {
    pub name: Option<String>,

    pub author: Option<String>,

    pub copyright: Option<String>,

    pub annotations: Option<Vec<String>>,

    pub comments: Option<Vec<Comment>>,
}

impl Accessor for AiffTextChunks {
    fn artist(&self) -> Option<Cow<'_, str>> {
        self.author.as_deref().map(Cow::Borrowed)
    }
    fn set_artist(&mut self, value: String) {
        self.author = Some(value)
    }
    fn remove_artist(&mut self) {
        self.author = None
    }

    fn title(&self) -> Option<Cow<'_, str>> {
        self.name.as_deref().map(Cow::Borrowed)
    }
    fn set_title(&mut self, value: String) {
        self.name = Some(value)
    }
    fn remove_title(&mut self) {
        self.name = None
    }

    fn comment(&self) -> Option<Cow<'_, str>> {
        if let Some(ref anno) = self.annotations {
            if !anno.is_empty() {
                return anno.first().map(String::as_str).map(Cow::Borrowed);
            }
        }

        if let Some(ref comm) = self.comments {
            return comm.first().map(|c| c.text.as_str()).map(Cow::Borrowed);
        }

        None
    }
    fn set_comment(&mut self, value: String) {
        self.annotations = Some(vec![value]);
    }
    fn remove_comment(&mut self) {
        self.annotations = None;
    }
}

impl AiffTextChunks {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn copyright(&self) -> Option<&str> {
        self.copyright.as_deref()
    }

    pub fn set_copyright(&mut self, value: String) {
        self.copyright = Some(value)
    }

    pub fn remove_copyright(&mut self) {
        self.copyright = None
    }
}

impl TagExt for AiffTextChunks {
    type Err = LoftyError;
    type RefKey<'a> = &'a ItemKey;

    #[inline]
    fn tag_type(&self) -> TagType {
        TagType::AiffText
    }

    fn len(&self) -> usize {
        usize::from(self.name.is_some())
            + usize::from(self.author.is_some())
            + usize::from(self.copyright.is_some())
            + self.annotations.as_ref().map_or(0, Vec::len)
            + self.comments.as_ref().map_or(0, Vec::len)
    }

    fn contains<'a>(&'a self, key: Self::RefKey<'a>) -> bool {
        match key {
            ItemKey::TrackTitle => self.name.is_some(),
            ItemKey::TrackArtist => self.author.is_some(),
            ItemKey::CopyrightMessage => self.copyright.is_some(),
            ItemKey::Comment => self.annotations.is_some() || self.comments.is_some(),
            _ => false,
        }
    }

    fn is_empty(&self) -> bool {
        matches!(
            self,
            AiffTextChunks {
                name: None,
                author: None,
                copyright: None,
                annotations: None,
                comments: None
            }
        )
    }

    fn clear(&mut self) {
        *self = Self::default();
    }
}

#[derive(Debug, Clone, Default)]
pub struct SplitTagRemainder;

impl SplitTag for AiffTextChunks {
    type Remainder = SplitTagRemainder;

    fn split_tag(self) -> (Self::Remainder, Tag) {
        (SplitTagRemainder, self.into())
    }
}

impl MergeTag for SplitTagRemainder {
    type Merged = AiffTextChunks;

    fn merge_tag(self, tag: Tag) -> Self::Merged {
        tag.into()
    }
}

impl From<AiffTextChunks> for Tag {
    fn from(input: AiffTextChunks) -> Self {
        let mut tag = Self::new(TagType::AiffText);

        let push_item = |field: Option<String>, item_key: ItemKey, tag: &mut Tag| {
            if let Some(text) = field {
                tag.items
                    .push(TagItem::new(item_key, ItemValue::Text(text)))
            }
        };

        push_item(input.name, ItemKey::TrackTitle, &mut tag);
        push_item(input.author, ItemKey::TrackArtist, &mut tag);
        push_item(input.copyright, ItemKey::CopyrightMessage, &mut tag);

        if let Some(annotations) = input.annotations {
            for anno in annotations {
                tag.items
                    .push(TagItem::new(ItemKey::Comment, ItemValue::Text(anno)));
            }
        }

        if let Some(comments) = input.comments {
            for comt in comments {
                tag.items
                    .push(TagItem::new(ItemKey::Comment, ItemValue::Text(comt.text)));
            }
        }

        tag
    }
}

impl From<Tag> for AiffTextChunks {
    fn from(mut input: Tag) -> Self {
        let name = input.take_strings(&ItemKey::TrackTitle).next();
        let author = input.take_strings(&ItemKey::TrackArtist).next();
        let copyright = input.take_strings(&ItemKey::CopyrightMessage).next();
        let annotations = input.take_strings(&ItemKey::Comment).collect::<Vec<_>>();

        Self {
            name,
            author,
            copyright,
            annotations: (!annotations.is_empty()).then_some(annotations),
            comments: None,
        }
    }
}

#[cfg(test)]
#[path = "../../../../../tests/plain-libs/unit/audio_tags/iff/aiff/tag/tests.rs"]
mod tests;
