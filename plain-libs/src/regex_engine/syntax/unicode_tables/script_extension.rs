pub const BY_NAME: &'static [(&'static str, &'static [(char, char)])] = &[
    ("Adlam", ADLAM),
    ("Ahom", super::script::AHOM),
    (
        "Anatolian_Hieroglyphs",
        super::script::ANATOLIAN_HIEROGLYPHS,
    ),
    ("Arabic", ARABIC),
    ("Armenian", ARMENIAN),
    ("Avestan", AVESTAN),
    ("Balinese", super::script::BALINESE),
    ("Bamum", super::script::BAMUM),
    ("Bassa_Vah", super::script::BASSA_VAH),
    ("Batak", super::script::BATAK),
    ("Bengali", BENGALI),
    ("Bhaiksuki", super::script::BHAIKSUKI),
    ("Bopomofo", BOPOMOFO),
    ("Brahmi", super::script::BRAHMI),
    ("Braille", super::script::BRAILLE),
    ("Buginese", BUGINESE),
    ("Buhid", BUHID),
    ("Canadian_Aboriginal", super::script::CANADIAN_ABORIGINAL),
    ("Carian", CARIAN),
    ("Caucasian_Albanian", CAUCASIAN_ALBANIAN),
    ("Chakma", CHAKMA),
    ("Cham", super::script::CHAM),
    ("Cherokee", CHEROKEE),
    ("Chorasmian", super::script::CHORASMIAN),
    ("Common", COMMON),
    ("Coptic", COPTIC),
    ("Cuneiform", super::script::CUNEIFORM),
    ("Cypriot", CYPRIOT),
    ("Cypro_Minoan", CYPRO_MINOAN),
    ("Cyrillic", CYRILLIC),
    ("Deseret", super::script::DESERET),
    ("Devanagari", DEVANAGARI),
    ("Dives_Akuru", super::script::DIVES_AKURU),
    ("Dogra", DOGRA),
    ("Duployan", DUPLOYAN),
    ("Egyptian_Hieroglyphs", super::script::EGYPTIAN_HIEROGLYPHS),
    ("Elbasan", ELBASAN),
    ("Elymaic", super::script::ELYMAIC),
    ("Ethiopic", ETHIOPIC),
    ("Garay", GARAY),
    ("Georgian", GEORGIAN),
    ("Glagolitic", GLAGOLITIC),
    ("Gothic", GOTHIC),
    ("Grantha", GRANTHA),
    ("Greek", GREEK),
    ("Gujarati", GUJARATI),
    ("Gunjala_Gondi", GUNJALA_GONDI),
    ("Gurmukhi", GURMUKHI),
    ("Gurung_Khema", GURUNG_KHEMA),
    ("Han", HAN),
    ("Hangul", HANGUL),
    ("Hanifi_Rohingya", HANIFI_ROHINGYA),
    ("Hanunoo", HANUNOO),
    ("Hatran", super::script::HATRAN),
    ("Hebrew", HEBREW),
    ("Hiragana", HIRAGANA),
    ("Imperial_Aramaic", super::script::IMPERIAL_ARAMAIC),
    ("Inherited", INHERITED),
    (
        "Inscriptional_Pahlavi",
        super::script::INSCRIPTIONAL_PAHLAVI,
    ),
    (
        "Inscriptional_Parthian",
        super::script::INSCRIPTIONAL_PARTHIAN,
    ),
    ("Javanese", JAVANESE),
    ("Kaithi", KAITHI),
    ("Kannada", KANNADA),
    ("Katakana", KATAKANA),
    ("Kawi", super::script::KAWI),
    ("Kayah_Li", KAYAH_LI),
    ("Kharoshthi", super::script::KHAROSHTHI),
    ("Khitan_Small_Script", super::script::KHITAN_SMALL_SCRIPT),
    ("Khmer", super::script::KHMER),
    ("Khojki", KHOJKI),
    ("Khudawadi", KHUDAWADI),
    ("Kirat_Rai", super::script::KIRAT_RAI),
    ("Lao", super::script::LAO),
    ("Latin", LATIN),
    ("Lepcha", super::script::LEPCHA),
    ("Limbu", LIMBU),
    ("Linear_A", LINEAR_A),
    ("Linear_B", LINEAR_B),
    ("Lisu", LISU),
    ("Lycian", LYCIAN),
    ("Lydian", LYDIAN),
    ("Mahajani", MAHAJANI),
    ("Makasar", super::script::MAKASAR),
    ("Malayalam", MALAYALAM),
    ("Mandaic", MANDAIC),
    ("Manichaean", MANICHAEAN),
    ("Marchen", super::script::MARCHEN),
    ("Masaram_Gondi", MASARAM_GONDI),
    ("Medefaidrin", super::script::MEDEFAIDRIN),
    ("Meetei_Mayek", super::script::MEETEI_MAYEK),
    ("Mende_Kikakui", super::script::MENDE_KIKAKUI),
    ("Meroitic_Cursive", super::script::MEROITIC_CURSIVE),
    ("Meroitic_Hieroglyphs", MEROITIC_HIEROGLYPHS),
    ("Miao", super::script::MIAO),
    ("Modi", MODI),
    ("Mongolian", MONGOLIAN),
    ("Mro", super::script::MRO),
    ("Multani", MULTANI),
    ("Myanmar", MYANMAR),
    ("Nabataean", super::script::NABATAEAN),
    ("Nag_Mundari", super::script::NAG_MUNDARI),
    ("Nandinagari", NANDINAGARI),
    ("New_Tai_Lue", super::script::NEW_TAI_LUE),
    ("Newa", super::script::NEWA),
    ("Nko", NKO),
    ("Nushu", super::script::NUSHU),
    (
        "Nyiakeng_Puachue_Hmong",
        super::script::NYIAKENG_PUACHUE_HMONG,
    ),
    ("Ogham", super::script::OGHAM),
    ("Ol_Chiki", super::script::OL_CHIKI),
    ("Ol_Onal", OL_ONAL),
    ("Old_Hungarian", OLD_HUNGARIAN),
    ("Old_Italic", super::script::OLD_ITALIC),
    ("Old_North_Arabian", super::script::OLD_NORTH_ARABIAN),
    ("Old_Permic", OLD_PERMIC),
    ("Old_Persian", super::script::OLD_PERSIAN),
    ("Old_Sogdian", super::script::OLD_SOGDIAN),
    ("Old_South_Arabian", super::script::OLD_SOUTH_ARABIAN),
    ("Old_Turkic", OLD_TURKIC),
    ("Old_Uyghur", OLD_UYGHUR),
    ("Oriya", ORIYA),
    ("Osage", OSAGE),
    ("Osmanya", super::script::OSMANYA),
    ("Pahawh_Hmong", super::script::PAHAWH_HMONG),
    ("Palmyrene", super::script::PALMYRENE),
    ("Pau_Cin_Hau", super::script::PAU_CIN_HAU),
    ("Phags_Pa", PHAGS_PA),
    ("Phoenician", super::script::PHOENICIAN),
    ("Psalter_Pahlavi", PSALTER_PAHLAVI),
    ("Rejang", super::script::REJANG),
    ("Runic", RUNIC),
    ("Samaritan", SAMARITAN),
    ("Saurashtra", super::script::SAURASHTRA),
    ("Sharada", SHARADA),
    ("Shavian", SHAVIAN),
    ("Siddham", super::script::SIDDHAM),
    ("SignWriting", super::script::SIGNWRITING),
    ("Sinhala", SINHALA),
    ("Sogdian", SOGDIAN),
    ("Sora_Sompeng", super::script::SORA_SOMPENG),
    ("Soyombo", super::script::SOYOMBO),
    ("Sundanese", super::script::SUNDANESE),
    ("Sunuwar", SUNUWAR),
    ("Syloti_Nagri", SYLOTI_NAGRI),
    ("Syriac", SYRIAC),
    ("Tagalog", TAGALOG),
    ("Tagbanwa", TAGBANWA),
    ("Tai_Le", TAI_LE),
    ("Tai_Tham", super::script::TAI_THAM),
    ("Tai_Viet", super::script::TAI_VIET),
    ("Takri", TAKRI),
    ("Tamil", TAMIL),
    ("Tangsa", super::script::TANGSA),
    ("Tangut", TANGUT),
    ("Telugu", TELUGU),
    ("Thaana", THAANA),
    ("Thai", THAI),
    ("Tibetan", TIBETAN),
    ("Tifinagh", TIFINAGH),
    ("Tirhuta", TIRHUTA),
    ("Todhri", TODHRI),
    ("Toto", TOTO),
    ("Tulu_Tigalari", TULU_TIGALARI),
    ("Ugaritic", super::script::UGARITIC),
    ("Vai", super::script::VAI),
    ("Vithkuqi", super::script::VITHKUQI),
    ("Wancho", super::script::WANCHO),
    ("Warang_Citi", super::script::WARANG_CITI),
    ("Yezidi", YEZIDI),
    ("Yi", YI),
    ("Zanabazar_Square", super::script::ZANABAZAR_SQUARE),
];
pub const ADLAM: super::Ranges = &super::union::<7, _>([
    super::script::ADLAM,
    &[('؟', '؟'), ('ـ', 'ـ'), ('⁏', '⁏'), ('⹁', '⹁')],
]);
pub const ARABIC: super::Ranges = &super::union::<55, _>([
    super::script::ARABIC,
    &[
        ('،', '،'),
        ('؛', '؛'),
        ('؟', '؟'),
        ('ـ', 'ـ'),
        ('ً', 'ٕ'),
        ('ٰ', 'ٰ'),
        ('⁏', '⁏'),
        ('⹁', '⹁'),
        ('﴾', '﴿'),
        ('𐋠', '𐋻'),
    ],
]);
pub const ARMENIAN: super::Ranges =
    &super::union::<5, _>([super::script::ARMENIAN, &[('\u{308}', '\u{308}')]]);
pub const AVESTAN: &'static [(char, char)] = &[('·', '·'), ('⸰', '⸱'), ('𐬀', '𐬵'), ('𐬹', '𐬿')];
pub const BENGALI: super::Ranges = &super::union::<27, _>([
    super::script::BENGALI,
    &[
        ('ʼ', 'ʼ'),
        ('॑', '॒'),
        ('।', '॥'),
        ('᳐', '᳐'),
        ('᳒', '᳒'),
        ('᳕', '᳖'),
        ('᳘', '᳘'),
        ('᳡', '᳡'),
        ('ᳪ', 'ᳪ'),
        ('᳭', '᳭'),
        ('ᳲ', 'ᳲ'),
        ('ᳵ', '᳷'),
        ('꣱', '꣱'),
    ],
]);
pub const BOPOMOFO: super::Ranges = &super::union::<15, _>([
    super::script::BOPOMOFO,
    &[
        ('ˇ', 'ˇ'),
        ('ˉ', 'ˋ'),
        ('˙', '˙'),
        ('、', '〃'),
        ('〈', '】'),
        ('〓', '〟'),
        ('〪', '〭'),
        ('〰', '〰'),
        ('〷', '〷'),
        ('・', '・'),
        ('﹅', '﹆'),
        ('｡', '･'),
    ],
]);
pub const BUGINESE: &'static [(char, char)] = &[('ᨀ', '\u{1a1b}'), ('᨞', '᨟'), ('ꧏ', 'ꧏ')];
pub const BUHID: &'static [(char, char)] = &[('᜵', '᜶'), ('ᝀ', '\u{1753}')];
pub const CARIAN: &'static [(char, char)] =
    &[('·', '·'), ('⁚', '⁚'), ('⁝', '⁝'), ('⸱', '⸱'), ('𐊠', '𐋐')];
pub const CAUCASIAN_ALBANIAN: super::Ranges = &super::union::<5, _>([
    super::script::CAUCASIAN_ALBANIAN,
    &[
        ('\u{304}', '\u{304}'),
        ('\u{331}', '\u{331}'),
        ('\u{35e}', '\u{35e}'),
    ],
]);
pub const CHAKMA: super::Ranges =
    &super::union::<4, _>([super::script::CHAKMA, &[('০', '৯'), ('၀', '၉')]]);
pub const CHEROKEE: super::Ranges = &super::union::<8, _>([
    super::script::CHEROKEE,
    &[
        ('\u{300}', '\u{302}'),
        ('\u{304}', '\u{304}'),
        ('\u{30b}', '\u{30c}'),
        ('\u{323}', '\u{324}'),
        ('\u{330}', '\u{331}'),
    ],
]);
pub const COMMON: super::Ranges = &super::subtract::<159>(
    super::script::COMMON,
    &[
        ('·', '·'),
        ('ʼ', 'ʼ'),
        ('ˇ', 'ˇ'),
        ('ˉ', 'ˋ'),
        ('ˍ', 'ˍ'),
        ('˗', '˗'),
        ('˙', '˙'),
        ('ʹ', 'ʹ'),
        ('،', '،'),
        ('؛', '؛'),
        ('؟', '؟'),
        ('ـ', 'ـ'),
        ('।', '॥'),
        ('჻', '჻'),
        ('᛫', '᛭'),
        ('᜵', '᜶'),
        ('᠂', '᠃'),
        ('᠅', '᠅'),
        ('᳓', '᳓'),
        ('᳡', '᳡'),
        ('ᳩ', 'ᳬ'),
        ('ᳮ', 'ᳳ'),
        ('ᳵ', '᳷'),
        ('ᳺ', 'ᳺ'),
        ('\u{202f}', '\u{202f}'),
        ('⁏', '⁏'),
        ('⁚', '⁚'),
        ('⁝', '⁝'),
        ('⸗', '⸗'),
        ('⸰', '⸱'),
        ('⸼', '⸼'),
        ('⹁', '⹁'),
        ('⹃', '⹃'),
        ('⿰', '⿿'),
        ('、', '〃'),
        ('〆', '〆'),
        ('〈', '】'),
        ('〓', '〟'),
        ('〰', '〵'),
        ('〷', '〷'),
        ('〼', '〿'),
        ('゛', '゜'),
        ('゠', '゠'),
        ('・', 'ー'),
        ('㆐', '㆟'),
        ('㇀', '㇥'),
        ('㇯', '㇯'),
        ('㈠', '㉇'),
        ('㊀', '㊰'),
        ('㋀', '㋋'),
        ('㋿', '㋿'),
        ('㍘', '㍰'),
        ('㍻', '㍿'),
        ('㏠', '㏾'),
        ('꜀', '꜇'),
        ('꠰', '꠹'),
        ('꤮', '꤮'),
        ('ꧏ', 'ꧏ'),
        ('﴾', '﴿'),
        ('﹅', '﹆'),
        ('｡', '･'),
        ('ｰ', 'ｰ'),
        ('ﾞ', 'ﾟ'),
        ('𐄀', '𐄂'),
        ('𐄇', '𐄳'),
        ('𐄷', '𐄿'),
        ('𐋡', '𐋻'),
        ('\u{1bca0}', '\u{1bca3}'),
        ('𝍠', '𝍱'),
        ('🉐', '🉑'),
    ],
);
pub const COPTIC: super::Ranges = &super::union::<10, _>([
    super::script::COPTIC,
    &[
        ('·', '·'),
        ('\u{300}', '\u{300}'),
        ('\u{304}', '\u{305}'),
        ('\u{307}', '\u{307}'),
        ('ʹ', '͵'),
        ('⸗', '⸗'),
        ('𐋠', '𐋻'),
    ],
]);
pub const CYPRIOT: super::Ranges = &super::union::<9, _>([
    super::script::CYPRIOT,
    &[('𐄀', '𐄂'), ('𐄇', '𐄳'), ('𐄷', '𐄿')],
]);
pub const CYPRO_MINOAN: &'static [(char, char)] = &[('𐄀', '𐄁'), ('𒾐', '𒿲')];
pub const CYRILLIC: super::Ranges = &super::union::<18, _>([
    super::script::CYRILLIC,
    &[
        ('ʼ', 'ʼ'),
        ('\u{300}', '\u{302}'),
        ('\u{304}', '\u{304}'),
        ('\u{306}', '\u{306}'),
        ('\u{308}', '\u{308}'),
        ('\u{30b}', '\u{30b}'),
        ('\u{311}', '\u{311}'),
        ('҅', '҆'),
        ('᷸', '᷸'),
        ('⹃', '⹃'),
    ],
]);
pub const DEVANAGARI: super::Ranges = &super::union::<9, _>([
    super::script::DEVANAGARI,
    &[
        ('ʼ', 'ʼ'),
        ('॑', '॒'),
        ('।', '॥'),
        ('᳐', 'ᳶ'),
        ('᳸', '᳹'),
        ('⃰', '⃰'),
        ('꠰', '꠹'),
    ],
]);
pub const DOGRA: &'static [(char, char)] = &[('।', '९'), ('꠰', '꠹'), ('𑠀', '𑠻')];
pub const DUPLOYAN: super::Ranges = &super::union::<10, _>([
    super::script::DUPLOYAN,
    &[
        ('·', '·'),
        ('\u{307}', '\u{308}'),
        ('\u{30a}', '\u{30a}'),
        ('\u{323}', '\u{324}'),
        ('⸼', '⸼'),
        ('\u{1bca0}', '\u{1bca3}'),
    ],
]);
pub const ELBASAN: &'static [(char, char)] = &[('·', '·'), ('\u{305}', '\u{305}'), ('𐔀', '𐔧')];
pub const ETHIOPIC: super::Ranges =
    &super::union::<37, _>([super::script::ETHIOPIC, &[('\u{30e}', '\u{30e}')]]);
pub const GARAY: super::Ranges =
    &super::union::<6, _>([super::script::GARAY, &[('،', '،'), ('؛', '؛'), ('؟', '؟')]]);
pub const GEORGIAN: super::Ranges = &super::union::<13, _>([
    super::script::GEORGIAN,
    &[('·', '·'), ('։', '։'), ('჻', '჻'), ('⁚', '⁚'), ('⸱', '⸱')],
]);
pub const GLAGOLITIC: super::Ranges = &super::union::<16, _>([
    super::script::GLAGOLITIC,
    &[
        ('·', '·'),
        ('\u{303}', '\u{303}'),
        ('\u{305}', '\u{305}'),
        ('҄', '҄'),
        ('҇', '҇'),
        ('։', '։'),
        ('჻', '჻'),
        ('⁚', '⁚'),
        ('⹃', '⹃'),
        ('꙯', '꙯'),
    ],
]);
pub const GOTHIC: super::Ranges = &super::union::<5, _>([
    super::script::GOTHIC,
    &[
        ('·', '·'),
        ('\u{304}', '\u{305}'),
        ('\u{308}', '\u{308}'),
        ('\u{331}', '\u{331}'),
    ],
]);
pub const GRANTHA: super::Ranges = &super::union::<25, _>([
    super::script::GRANTHA,
    &[
        ('॑', '॒'),
        ('।', '॥'),
        ('௦', '௳'),
        ('᳐', '᳐'),
        ('᳒', '᳓'),
        ('ᳲ', '᳴'),
        ('᳸', '᳹'),
        ('⃰', '⃰'),
        ('𑌻', '𑌻'),
        ('𑿐', '𑿑'),
        ('𑿓', '𑿓'),
    ],
]);
pub const GREEK: super::Ranges = &super::union::<44, _>([
    super::script::GREEK,
    &[
        ('·', '·'),
        ('\u{300}', '\u{301}'),
        ('\u{304}', '\u{304}'),
        ('\u{306}', '\u{306}'),
        ('\u{308}', '\u{308}'),
        ('\u{313}', '\u{313}'),
        ('\u{342}', '\u{342}'),
        ('\u{345}', '\u{345}'),
        ('ʹ', 'ʹ'),
        ('᷀', '᷁'),
        ('⁝', '⁝'),
    ],
]);
pub const GUJARATI: super::Ranges =
    &super::union::<17, _>([super::script::GUJARATI, &[('॑', '॒'), ('।', '॥'), ('꠰', '꠹')]]);
pub const GUNJALA_GONDI: super::Ranges =
    &super::union::<8, _>([super::script::GUNJALA_GONDI, &[('·', '·'), ('।', '॥')]]);
pub const GURMUKHI: super::Ranges =
    &super::union::<19, _>([super::script::GURMUKHI, &[('॑', '॒'), ('।', '॥'), ('꠰', '꠹')]]);
pub const GURUNG_KHEMA: &'static [(char, char)] = &[('॥', '॥'), ('𖄀', '𖄹')];
pub const HAN: super::Ranges = &super::union::<42, _>([
    super::script::HAN,
    &[
        ('·', '·'),
        ('⿰', '⿿'),
        ('、', '〃'),
        ('〆', '〆'),
        ('〈', '】'),
        ('〓', '〟'),
        ('〪', '〭'),
        ('〰', '〰'),
        ('〷', '〷'),
        ('〼', '〿'),
        ('・', '・'),
        ('㆐', '㆟'),
        ('㇀', '㇥'),
        ('㇯', '㇯'),
        ('㈠', '㉇'),
        ('㊀', '㊰'),
        ('㋀', '㋋'),
        ('㋿', '㋿'),
        ('㍘', '㍰'),
        ('㍻', '㍿'),
        ('㏠', '㏾'),
        ('꜀', '꜇'),
        ('﹅', '﹆'),
        ('｡', '･'),
        ('𝍠', '𝍱'),
        ('🉐', '🉑'),
    ],
]);
pub const HANGUL: super::Ranges = &super::union::<21, _>([
    super::script::HANGUL,
    &[
        ('、', '〃'),
        ('〈', '】'),
        ('〓', '〟'),
        ('〰', '〰'),
        ('〷', '〷'),
        ('・', '・'),
        ('﹅', '﹆'),
        ('｡', '･'),
    ],
]);
pub const HANIFI_ROHINGYA: super::Ranges = &super::union::<7, _>([
    super::script::HANIFI_ROHINGYA,
    &[('،', '،'), ('؛', '؛'), ('؟', '؟'), ('ـ', 'ـ'), ('۔', '۔')],
]);
pub const HANUNOO: &'static [(char, char)] = &[('ᜠ', '᜶')];
pub const HEBREW: super::Ranges =
    &super::union::<10, _>([super::script::HEBREW, &[('\u{307}', '\u{308}')]]);
pub const HIRAGANA: super::Ranges = &super::union::<17, _>([
    super::script::HIRAGANA,
    &[
        ('、', '〃'),
        ('〈', '】'),
        ('〓', '〟'),
        ('〰', '〵'),
        ('〷', '〷'),
        ('〼', '〽'),
        ('゙', '゜'),
        ('゠', '゠'),
        ('・', 'ー'),
        ('﹅', '﹆'),
        ('｡', '･'),
        ('ｰ', 'ｰ'),
        ('ﾞ', 'ﾟ'),
    ],
]);
pub const INHERITED: &'static [(char, char)] = &[
    ('\u{30f}', '\u{30f}'),
    ('\u{312}', '\u{312}'),
    ('\u{314}', '\u{31f}'),
    ('\u{321}', '\u{322}'),
    ('\u{326}', '\u{32c}'),
    ('\u{32f}', '\u{32f}'),
    ('\u{332}', '\u{341}'),
    ('\u{343}', '\u{344}'),
    ('\u{346}', '\u{357}'),
    ('\u{359}', '\u{35d}'),
    ('\u{35f}', '\u{362}'),
    ('\u{953}', '\u{954}'),
    ('\u{1ab0}', '\u{1ace}'),
    ('\u{1dc2}', '\u{1df7}'),
    ('\u{1df9}', '\u{1df9}'),
    ('\u{1dfb}', '\u{1dff}'),
    ('\u{200c}', '\u{200d}'),
    ('\u{20d0}', '\u{20ef}'),
    ('\u{fe00}', '\u{fe0f}'),
    ('\u{fe20}', '\u{fe2d}'),
    ('\u{101fd}', '\u{101fd}'),
    ('\u{1cf00}', '\u{1cf2d}'),
    ('\u{1cf30}', '\u{1cf46}'),
    ('\u{1d167}', '\u{1d169}'),
    ('\u{1d17b}', '\u{1d182}'),
    ('\u{1d185}', '\u{1d18b}'),
    ('\u{1d1aa}', '\u{1d1ad}'),
    ('\u{e0100}', '\u{e01ef}'),
];
pub const JAVANESE: &'static [(char, char)] = &[('\u{a980}', '꧍'), ('ꧏ', '꧙'), ('꧞', '꧟')];
pub const KAITHI: super::Ranges =
    &super::union::<5, _>([super::script::KAITHI, &[('०', '९'), ('⸱', '⸱'), ('꠰', '꠹')]]);
pub const KANNADA: super::Ranges = &super::union::<21, _>([
    super::script::KANNADA,
    &[
        ('॑', '॒'),
        ('।', '॥'),
        ('᳐', '᳐'),
        ('᳒', '᳓'),
        ('᳚', '᳚'),
        ('ᳲ', 'ᳲ'),
        ('᳴', '᳴'),
        ('꠰', '꠵'),
    ],
]);
pub const KATAKANA: super::Ranges = &super::union::<22, _>([
    super::script::KATAKANA,
    &[
        ('\u{305}', '\u{305}'),
        ('\u{323}', '\u{323}'),
        ('、', '〃'),
        ('〈', '】'),
        ('〓', '〟'),
        ('〰', '〵'),
        ('〷', '〷'),
        ('〼', '〽'),
        ('゙', '゜'),
        ('゠', '゠'),
        ('・', 'ー'),
        ('﹅', '﹆'),
        ('｡', '･'),
        ('ｰ', 'ｰ'),
        ('ﾞ', 'ﾟ'),
    ],
]);
pub const KAYAH_LI: &'static [(char, char)] = &[('꤀', '꤯')];
pub const KHOJKI: super::Ranges =
    &super::union::<4, _>([super::script::KHOJKI, &[('૦', '૯'), ('꠰', '꠹')]]);
pub const KHUDAWADI: super::Ranges =
    &super::union::<4, _>([super::script::KHUDAWADI, &[('।', '॥'), ('꠰', '꠹')]]);
pub const LATIN: super::Ranges = &super::union::<65, _>([
    super::script::LATIN,
    &[
        ('·', '·'),
        ('ʼ', 'ʼ'),
        ('ˇ', 'ˇ'),
        ('ˉ', 'ˋ'),
        ('ˍ', 'ˍ'),
        ('˗', '˗'),
        ('˙', '˙'),
        ('\u{300}', '\u{30e}'),
        ('\u{310}', '\u{311}'),
        ('\u{313}', '\u{313}'),
        ('\u{320}', '\u{320}'),
        ('\u{323}', '\u{325}'),
        ('\u{32d}', '\u{32e}'),
        ('\u{330}', '\u{331}'),
        ('\u{358}', '\u{358}'),
        ('\u{35e}', '\u{35e}'),
        ('\u{363}', '\u{36f}'),
        ('҅', '҆'),
        ('॑', '॒'),
        ('჻', '჻'),
        ('᷸', '᷸'),
        ('\u{202f}', '\u{202f}'),
        ('⃰', '⃰'),
        ('⸗', '⸗'),
        ('꜀', '꜇'),
        ('꤮', '꤮'),
    ],
]);
pub const LIMBU: super::Ranges = &super::union::<6, _>([super::script::LIMBU, &[('॥', '॥')]]);
pub const LINEAR_A: super::Ranges = &super::union::<4, _>([super::script::LINEAR_A, &[('𐄇', '𐄳')]]);
pub const LINEAR_B: super::Ranges = &super::union::<10, _>([
    super::script::LINEAR_B,
    &[('𐄀', '𐄂'), ('𐄇', '𐄳'), ('𐄷', '𐄿')],
]);
pub const LISU: &'static [(char, char)] =
    &[('ʼ', 'ʼ'), ('ˍ', 'ˍ'), ('《', '》'), ('ꓐ', '꓿'), ('𑾰', '𑾰')];
pub const LYCIAN: &'static [(char, char)] = &[('⁚', '⁚'), ('𐊀', '𐊜')];
pub const LYDIAN: &'static [(char, char)] = &[('·', '·'), ('⸱', '⸱'), ('𐤠', '𐤹'), ('𐤿', '𐤿')];
pub const MAHAJANI: &'static [(char, char)] = &[('·', '·'), ('।', '९'), ('꠰', '꠹'), ('𑅐', '𑅶')];
pub const MALAYALAM: super::Ranges = &super::union::<12, _>([
    super::script::MALAYALAM,
    &[('॑', '॒'), ('।', '॥'), ('᳚', '᳚'), ('ᳲ', 'ᳲ'), ('꠰', '꠲')],
]);
pub const MANDAIC: &'static [(char, char)] = &[('ـ', 'ـ'), ('ࡀ', '\u{85b}'), ('࡞', '࡞')];
pub const MANICHAEAN: &'static [(char, char)] = &[('ـ', 'ـ'), ('𐫀', '\u{10ae6}'), ('𐫫', '𐫶')];
pub const MASARAM_GONDI: super::Ranges =
    &super::union::<8, _>([super::script::MASARAM_GONDI, &[('।', '॥')]]);
pub const MEROITIC_HIEROGLYPHS: &'static [(char, char)] = &[('⁝', '⁝'), ('𐦀', '𐦟')];
pub const MODI: &'static [(char, char)] = &[('꠰', '꠹'), ('𑘀', '𑙄'), ('𑙐', '𑙙')];
pub const MONGOLIAN: super::Ranges = &super::union::<7, _>([
    super::script::MONGOLIAN,
    &[
        ('᠂', '᠃'),
        ('᠅', '᠅'),
        ('\u{202f}', '\u{202f}'),
        ('、', '。'),
        ('〈', '》'),
    ],
]);
pub const MULTANI: super::Ranges = &super::union::<6, _>([super::script::MULTANI, &[('੦', '੯')]]);
pub const MYANMAR: super::Ranges = &super::union::<5, _>([super::script::MYANMAR, &[('꤮', '꤮')]]);
pub const NANDINAGARI: super::Ranges = &super::union::<9, _>([
    super::script::NANDINAGARI,
    &[
        ('।', '॥'),
        ('೦', '೯'),
        ('ᳩ', 'ᳩ'),
        ('ᳲ', 'ᳲ'),
        ('ᳺ', 'ᳺ'),
        ('꠰', '꠵'),
    ],
]);
pub const NKO: super::Ranges = &super::union::<6, _>([
    super::script::NKO,
    &[('،', '،'), ('؛', '؛'), ('؟', '؟'), ('﴾', '﴿')],
]);
pub const OL_ONAL: &'static [(char, char)] = &[('।', '॥'), ('𞗐', '𞗺'), ('𞗿', '𞗿')];
pub const OLD_HUNGARIAN: super::Ranges = &super::union::<7, _>([
    super::script::OLD_HUNGARIAN,
    &[('⁚', '⁚'), ('⁝', '⁝'), ('⸱', '⸱'), ('⹁', '⹁')],
]);
pub const OLD_PERMIC: super::Ranges = &super::union::<6, _>([
    super::script::OLD_PERMIC,
    &[
        ('·', '·'),
        ('\u{300}', '\u{300}'),
        ('\u{306}', '\u{308}'),
        ('\u{313}', '\u{313}'),
        ('҃', '҃'),
    ],
]);
pub const OLD_TURKIC: &'static [(char, char)] = &[('⁚', '⁚'), ('⸰', '⸰'), ('𐰀', '𐱈')];
pub const OLD_UYGHUR: &'static [(char, char)] = &[('ـ', 'ـ'), ('𐫲', '𐫲'), ('𐽰', '𐾉')];
pub const ORIYA: super::Ranges = &super::union::<18, _>([
    super::script::ORIYA,
    &[('॑', '॒'), ('।', '॥'), ('᳚', '᳚'), ('ᳲ', 'ᳲ')],
]);
pub const OSAGE: super::Ranges = &super::union::<6, _>([
    super::script::OSAGE,
    &[
        ('\u{301}', '\u{301}'),
        ('\u{304}', '\u{304}'),
        ('\u{30b}', '\u{30b}'),
        ('\u{358}', '\u{358}'),
    ],
]);
pub const PHAGS_PA: super::Ranges = &super::union::<5, _>([
    super::script::PHAGS_PA,
    &[
        ('᠂', '᠃'),
        ('᠅', '᠅'),
        ('\u{202f}', '\u{202f}'),
        ('。', '。'),
    ],
]);
pub const PSALTER_PAHLAVI: super::Ranges =
    &super::union::<4, _>([super::script::PSALTER_PAHLAVI, &[('ـ', 'ـ')]]);
pub const RUNIC: &'static [(char, char)] = &[('ᚠ', 'ᛸ')];
pub const SAMARITAN: &'static [(char, char)] = &[('ࠀ', '\u{82d}'), ('࠰', '࠾'), ('⸱', '⸱')];
pub const SHARADA: super::Ranges = &super::union::<8, _>([
    super::script::SHARADA,
    &[
        ('॑', '॑'),
        ('᳗', '᳗'),
        ('᳙', '᳙'),
        ('᳜', '᳝'),
        ('᳠', '᳠'),
        ('꠰', '꠵'),
        ('꠸', '꠸'),
    ],
]);
pub const SHAVIAN: &'static [(char, char)] = &[('·', '·'), ('𐑐', '𐑿')];
pub const SINHALA: super::Ranges =
    &super::union::<15, _>([super::script::SINHALA, &[('।', '॥'), ('ᳲ', 'ᳲ')]]);
pub const SOGDIAN: &'static [(char, char)] = &[('ـ', 'ـ'), ('𐼰', '𐽙')];
pub const SUNUWAR: super::Ranges = &super::union::<8, _>([
    super::script::SUNUWAR,
    &[
        ('\u{300}', '\u{301}'),
        ('\u{303}', '\u{303}'),
        ('\u{30d}', '\u{30d}'),
        ('\u{310}', '\u{310}'),
        ('\u{32d}', '\u{32d}'),
        ('\u{331}', '\u{331}'),
    ],
]);
pub const SYLOTI_NAGRI: &'static [(char, char)] = &[('।', '॥'), ('০', '৯'), ('ꠀ', '\u{a82c}')];
pub const SYRIAC: super::Ranges = &super::union::<19, _>([
    super::script::SYRIAC,
    &[
        ('\u{303}', '\u{304}'),
        ('\u{307}', '\u{308}'),
        ('\u{30a}', '\u{30a}'),
        ('\u{320}', '\u{320}'),
        ('\u{323}', '\u{325}'),
        ('\u{32d}', '\u{32e}'),
        ('\u{330}', '\u{330}'),
        ('،', '،'),
        ('؛', '\u{61c}'),
        ('؟', '؟'),
        ('ـ', 'ـ'),
        ('ً', 'ٕ'),
        ('ٰ', 'ٰ'),
        ('᷸', '᷸'),
        ('᷺', '᷺'),
    ],
]);
pub const TAGALOG: &'static [(char, char)] = &[('ᜀ', '\u{1715}'), ('ᜟ', 'ᜟ'), ('᜵', '᜶')];
pub const TAGBANWA: super::Ranges = &super::union::<4, _>([super::script::TAGBANWA, &[('᜵', '᜶')]]);
pub const TAI_LE: super::Ranges = &super::union::<6, _>([
    super::script::TAI_LE,
    &[
        ('\u{300}', '\u{301}'),
        ('\u{307}', '\u{308}'),
        ('\u{30c}', '\u{30c}'),
        ('၀', '၉'),
    ],
]);
pub const TAKRI: &'static [(char, char)] = &[('।', '॥'), ('꠰', '꠹'), ('𑚀', '𑚹'), ('𑛀', '𑛉')];
pub const TAMIL: super::Ranges = &super::union::<25, _>([
    super::script::TAMIL,
    &[
        ('॑', '॒'),
        ('।', '॥'),
        ('᳚', '᳚'),
        ('ꣳ', 'ꣳ'),
        ('𑌁', '𑌁'),
        ('𑌃', '𑌃'),
        ('𑌻', '𑌼'),
    ],
]);
pub const TANGUT: super::Ranges =
    &super::union::<6, _>([super::script::TANGUT, &[('⿰', '⿿'), ('㇯', '㇯')]]);
pub const TELUGU: super::Ranges = &super::union::<17, _>([
    super::script::TELUGU,
    &[('॑', '॒'), ('।', '॥'), ('᳚', '᳚'), ('ᳲ', 'ᳲ')],
]);
pub const THAANA: super::Ranges = &super::union::<7, _>([
    super::script::THAANA,
    &[
        ('،', '،'),
        ('؛', '\u{61c}'),
        ('؟', '؟'),
        ('٠', '٩'),
        ('ﷲ', 'ﷲ'),
        ('﷽', '﷽'),
    ],
]);
pub const THAI: super::Ranges = &super::union::<6, _>([
    super::script::THAI,
    &[
        ('ʼ', 'ʼ'),
        ('˗', '˗'),
        ('\u{303}', '\u{303}'),
        ('\u{331}', '\u{331}'),
    ],
]);
pub const TIBETAN: super::Ranges = &super::union::<8, _>([super::script::TIBETAN, &[('〈', '》')]]);
pub const TIFINAGH: super::Ranges = &super::union::<7, _>([
    super::script::TIFINAGH,
    &[
        ('\u{302}', '\u{302}'),
        ('\u{304}', '\u{304}'),
        ('\u{307}', '\u{307}'),
        ('\u{309}', '\u{309}'),
    ],
]);
pub const TIRHUTA: super::Ranges = &super::union::<6, _>([
    super::script::TIRHUTA,
    &[('॑', '॒'), ('।', '॥'), ('ᳲ', 'ᳲ'), ('꠰', '꠹')],
]);
pub const TODHRI: super::Ranges = &super::union::<7, _>([
    super::script::TODHRI,
    &[
        ('\u{301}', '\u{301}'),
        ('\u{304}', '\u{304}'),
        ('\u{307}', '\u{307}'),
        ('\u{311}', '\u{311}'),
        ('\u{313}', '\u{313}'),
        ('\u{35e}', '\u{35e}'),
    ],
]);
pub const TOTO: &'static [(char, char)] = &[('ʼ', 'ʼ'), ('𞊐', '\u{1e2ae}')];
pub const TULU_TIGALARI: super::Ranges = &super::union::<16, _>([
    super::script::TULU_TIGALARI,
    &[('೦', '೯'), ('ᳲ', 'ᳲ'), ('᳴', '᳴'), ('꠰', '꠵'), ('꣱', '꣱')],
]);
pub const YEZIDI: super::Ranges = &super::union::<7, _>([
    super::script::YEZIDI,
    &[('،', '،'), ('؛', '؛'), ('؟', '؟'), ('٠', '٩')],
]);
pub const YI: super::Ranges = &super::union::<7, _>([
    super::script::YI,
    &[
        ('、', '。'),
        ('〈', '】'),
        ('〔', '〛'),
        ('・', '・'),
        ('｡', '･'),
    ],
]);
