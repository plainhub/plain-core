pub const BY_NAME: &'static [(&'static str, &'static [(char, char)])] = &[
    ("CR", CR),
    ("Control", CONTROL),
    ("Extend", EXTEND),
    ("L", L),
    ("LF", LF),
    ("LV", LV),
    ("LVT", LVT),
    ("Prepend", PREPEND),
    ("Regional_Indicator", REGIONAL_INDICATOR),
    ("SpacingMark", SPACINGMARK),
    ("T", T),
    ("V", V),
    ("ZWJ", ZWJ),
];
pub const CR: &'static [(char, char)] = &[('\r', '\r')];
pub const CONTROL: &'static [(char, char)] = &[
    ('\0', '\t'),
    ('\u{b}', '\u{c}'),
    ('\u{e}', '\u{1f}'),
    ('\u{7f}', '\u{9f}'),
    ('\u{ad}', '\u{ad}'),
    ('\u{61c}', '\u{61c}'),
    ('\u{180e}', '\u{180e}'),
    ('\u{200b}', '\u{200b}'),
    ('\u{200e}', '\u{200f}'),
    ('\u{2028}', '\u{202e}'),
    ('\u{2060}', '\u{206f}'),
    ('\u{feff}', '\u{feff}'),
    ('\u{fff0}', '\u{fffb}'),
    ('\u{13430}', '\u{1343f}'),
    ('\u{1bca0}', '\u{1bca3}'),
    ('\u{1d173}', '\u{1d17a}'),
    ('\u{e0000}', '\u{e001f}'),
    ('\u{e0080}', '\u{e00ff}'),
    ('\u{e01f0}', '\u{e0fff}'),
];
pub const EXTEND: super::Ranges =
    &super::union::<376, _>([super::property_bool::GRAPHEME_EXTEND, &[('🏻', '🏿')]]);
pub const L: &'static [(char, char)] = &[('ᄀ', 'ᅟ'), ('ꥠ', 'ꥼ')];
pub const LF: &'static [(char, char)] = &[('\n', '\n')];
pub const LV: super::Ranges = &super::repeated::<399>(&[('가', '가', 28, 399)]);
pub const LVT: super::Ranges = &super::repeated::<399>(&[('각', '갛', 28, 399)]);
pub const PREPEND: &'static [(char, char)] = &[
    ('\u{600}', '\u{605}'),
    ('\u{6dd}', '\u{6dd}'),
    ('\u{70f}', '\u{70f}'),
    ('\u{890}', '\u{891}'),
    ('\u{8e2}', '\u{8e2}'),
    ('ൎ', 'ൎ'),
    ('\u{110bd}', '\u{110bd}'),
    ('\u{110cd}', '\u{110cd}'),
    ('𑇂', '𑇃'),
    ('𑏑', '𑏑'),
    ('𑤿', '𑤿'),
    ('𑥁', '𑥁'),
    ('𑨺', '𑨺'),
    ('𑪄', '𑪉'),
    ('𑵆', '𑵆'),
    ('𑼂', '𑼂'),
];
pub const REGIONAL_INDICATOR: &'static [(char, char)] = &[('🇦', '🇿')];
pub const SPACINGMARK: super::Ranges = &super::subtract::<155>(
    &super::union::<192, _>([
        super::general_category::SPACING_MARK,
        &[('ำ', 'ำ'), ('ຳ', 'ຳ')],
    ]),
    &super::union::<373, _>([
        super::property_bool::GRAPHEME_EXTEND,
        &[
            ('ါ', 'ာ'),
            ('း', 'း'),
            ('ၢ', 'ၤ'),
            ('ၧ', 'ၭ'),
            ('ႃ', 'ႃ'),
            ('ႇ', 'ႌ'),
            ('ႏ', 'ႏ'),
            ('ႚ', 'ႜ'),
            ('ᩡ', 'ᩡ'),
            ('ᩣ', 'ᩤ'),
            ('ꩻ', 'ꩻ'),
            ('ꩽ', 'ꩽ'),
            ('𑜠', '𑜡'),
        ],
    ]),
);
pub const T: &'static [(char, char)] = &[('ᆨ', 'ᇿ'), ('ퟋ', 'ퟻ')];
pub const V: &'static [(char, char)] = &[('ᅠ', 'ᆧ'), ('ힰ', 'ퟆ'), ('𖵣', '𖵣'), ('𖵧', '𖵪')];
pub const ZWJ: &'static [(char, char)] = &[('\u{200d}', '\u{200d}')];
