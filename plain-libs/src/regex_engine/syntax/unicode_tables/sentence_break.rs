pub const BY_NAME: &'static [(&'static str, &'static [(char, char)])] = &[
    ("ATerm", ATERM),
    ("CR", CR),
    ("Close", CLOSE),
    ("Extend", EXTEND),
    ("Format", FORMAT),
    ("LF", LF),
    ("Lower", LOWER),
    ("Numeric", NUMERIC),
    ("OLetter", OLETTER),
    ("SContinue", SCONTINUE),
    ("STerm", STERM),
    ("Sep", SEP),
    ("Sp", SP),
    ("Upper", UPPER),
];
pub const ATERM: &'static [(char, char)] = &[('.', '.'), ('․', '․'), ('﹒', '﹒'), ('．', '．')];
pub const CR: &'static [(char, char)] = &[('\r', '\r')];
pub const CLOSE: super::Ranges = &super::subtract::<45>(
    &super::union::<46, _>([
        super::general_category::OPEN_PUNCTUATION,
        super::general_category::CLOSE_PUNCTUATION,
        super::property_bool::QUOTATION_MARK,
        &[('❛', '❠'), ('⸀', '⸍'), ('⸜', '⸝'), ('⸠', '⸡'), ('🙶', '🙸')],
    ]),
    &[('＂', '＂'), ('＇', '＇')],
);
pub const EXTEND: super::Ranges = &super::union::<324, _>([
    super::general_category::MARK,
    &[
        ('\u{200c}', '\u{200d}'),
        ('ﾞ', 'ﾟ'),
        ('\u{e0020}', '\u{e007f}'),
    ],
]);
pub const FORMAT: super::Ranges = &super::subtract::<15>(
    super::general_category::FORMAT,
    &[
        ('\u{600}', '\u{605}'),
        ('\u{6dd}', '\u{6dd}'),
        ('\u{890}', '\u{891}'),
        ('\u{8e2}', '\u{8e2}'),
        ('\u{200c}', '\u{200d}'),
        ('\u{110bd}', '\u{110bd}'),
        ('\u{110cd}', '\u{110cd}'),
        ('\u{e0020}', '\u{e007f}'),
    ],
);
pub const LF: &'static [(char, char)] = &[('\n', '\n')];
pub const LOWER: super::Ranges = &super::subtract::<673>(
    super::property_bool::LOWERCASE,
    &[('\u{345}', '\u{345}'), ('ა', 'ჺ'), ('ჽ', 'ჿ')],
);
pub const NUMERIC: super::Ranges = &super::union::<78, _>([
    super::general_category::DECIMAL_NUMBER,
    &[
        ('\u{600}', '\u{605}'),
        ('٫', '٬'),
        ('\u{6dd}', '\u{6dd}'),
        ('\u{890}', '\u{891}'),
        ('\u{8e2}', '\u{8e2}'),
        ('᧚', '᧚'),
        ('\u{110bd}', '\u{110bd}'),
        ('\u{110cd}', '\u{110cd}'),
    ],
]);
pub const OLETTER: super::Ranges = &super::union::<561, _>([
    &super::subtract::<558>(
        &super::union::<680, _>([
            super::general_category::LETTER,
            super::general_category::LETTER_NUMBER,
        ]),
        &super::union::<160, _>([
            super::property_bool::LOWERCASE,
            super::property_bool::UPPERCASE,
            super::general_category::TITLECASE_LETTER,
            &[('ﾞ', 'ﾟ')],
        ]),
    ),
    &[('׳', '׳'), ('ა', 'ჺ'), ('ჽ', 'ჿ'), ('Ა', 'Ჺ'), ('Ჽ', 'Ჿ')],
]);
pub const SCONTINUE: &'static [(char, char)] = &[
    (',', '-'),
    (':', ';'),
    (';', ';'),
    ('՝', '՝'),
    ('،', '؍'),
    ('߸', '߸'),
    ('᠂', '᠂'),
    ('᠈', '᠈'),
    ('–', '—'),
    ('、', '、'),
    ('︐', '︑'),
    ('︓', '︔'),
    ('︱', '︲'),
    ('﹐', '﹑'),
    ('﹔', '﹕'),
    ('﹘', '﹘'),
    ('﹣', '﹣'),
    ('，', '－'),
    ('：', '；'),
    ('､', '､'),
];
pub const STERM: super::Ranges = &super::subtract::<84>(
    super::property_bool::SENTENCE_TERMINAL,
    &[('.', '.'), ('․', '․'), ('﹒', '﹒'), ('．', '．')],
);
pub const SEP: &'static [(char, char)] = &[('\u{85}', '\u{85}'), ('\u{2028}', '\u{2029}')];
pub const SP: &'static [(char, char)] = &[
    ('\t', '\t'),
    ('\u{b}', '\u{c}'),
    (' ', ' '),
    ('\u{a0}', '\u{a0}'),
    ('\u{1680}', '\u{1680}'),
    ('\u{2000}', '\u{200a}'),
    ('\u{202f}', '\u{202f}'),
    ('\u{205f}', '\u{205f}'),
    ('\u{3000}', '\u{3000}'),
];
pub const UPPER: super::Ranges = &super::subtract::<657>(
    &super::union::<659, _>([
        super::property_bool::UPPERCASE,
        super::general_category::TITLECASE_LETTER,
    ]),
    &[('Ა', 'Ჺ'), ('Ჽ', 'Ჿ')],
);
