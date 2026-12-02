//! How Xcode titles a `@UnionValue` case, or an untitled entity property, from its name.
//!
//! Xcode splits the name into words with Swift's `Character` predicates and capitalizes them
//! with CoreFoundation's casing, which disagree with Unicode's own properties in places: Swift
//! counts `ª` as uppercase and `一` as a number, and CoreFoundation treats `·` as a word break
//! and leaves `Ⓐ` alone. A name holding a character neither table below can place has no
//! derivable title, so extraction stops instead of guessing one.

/// Combining marks and joiners. Each extends the character before it into one grapheme and
/// leaves the casing state as it was.
const EXTEND: &[(u32, u32)] = &[
    (0x0300, 0x036F),
    (0x1AB0, 0x1ADD),
    (0x1AE0, 0x1AEB),
    (0x1DC0, 0x1DFF),
    (0x200C, 0x200D),
    (0x20D0, 0x20F0),
    (0xFE20, 0xFE2F),
];

/// Modifier letters, modifier symbols and format characters that stand as graphemes of their
/// own. The casing state passes over them.
const IGNORABLE: &[(u32, u32)] = &[
    (0x00A8, 0x00A8),
    (0x00AD, 0x00AD),
    (0x00AF, 0x00AF),
    (0x00B4, 0x00B4),
    (0x00B8, 0x00B8),
    (0x02B0, 0x02FF),
    (0x1D2C, 0x1D6A),
    (0x1D78, 0x1D78),
    (0x1D9B, 0x1DBF),
    (0x200B, 0x200B),
    (0x200E, 0x200F),
    (0x202A, 0x202E),
    (0x2060, 0x2064),
    (0x2071, 0x2071),
    (0x207F, 0x207F),
    (0x2090, 0x209C),
    (0xFEFF, 0xFEFF),
];

/// The format characters among `IGNORABLE`: a grapheme ends on each side of one, so a
/// combining mark after it starts a grapheme with no base.
const CONTROL: &[(u32, u32)] = &[
    (0x00AD, 0x00AD),
    (0x200B, 0x200B),
    (0x200E, 0x200F),
    (0x202A, 0x202E),
    (0x2060, 0x2064),
    (0xFEFF, 0xFEFF),
];

/// Characters with Unicode's Lowercase or Uppercase property that are not letters of a case:
/// modifier letters, `ª`, Roman numerals, circled letters. CoreFoundation does not case them.
const NON_LETTER_CASED: &[(u32, u32)] = &[
    (0x00AA, 0x00AA),
    (0x00BA, 0x00BA),
    (0x02B0, 0x02B8),
    (0x02C0, 0x02C1),
    (0x02E0, 0x02E4),
    (0x0345, 0x0345),
    (0x037A, 0x037A),
    (0x10FC, 0x10FC),
    (0x1D2C, 0x1D6A),
    (0x1D78, 0x1D78),
    (0x1D9B, 0x1DBF),
    (0x2071, 0x2071),
    (0x207F, 0x207F),
    (0x2090, 0x209C),
    (0x2160, 0x217F),
    (0x24B6, 0x24E9),
    (0x2C7C, 0x2C7D),
    (0xA69C, 0xA69D),
    (0xA770, 0xA770),
    (0xA7F1, 0xA7F4),
    (0xA7F8, 0xA7F9),
    (0xAB5C, 0xAB5F),
    (0xAB69, 0xAB69),
    (0x10780, 0x10780),
    (0x10783, 0x10785),
    (0x10787, 0x107B0),
    (0x107B2, 0x107BA),
    (0x1E030, 0x1E06D),
    (0x1F130, 0x1F149),
    (0x1F150, 0x1F169),
    (0x1F170, 0x1F189),
];

/// Uncased characters whose class is settled: `ª`, `º`, `·`, circled letters, and whole runs
/// of letters from scripts without case.
const UNCASED: &[(u32, u32)] = &[
    (0x00AA, 0x00AA),
    (0x00B7, 0x00B7),
    (0x00BA, 0x00BA),
    (0x05D0, 0x05EA),
    (0x0620, 0x063F),
    (0x0641, 0x064A),
    (0x0E01, 0x0E30),
    (0x24B6, 0x24E9),
    (0x3041, 0x3096),
    (0x30A1, 0x30FA),
    (0x3400, 0x4DBF),
    (0x4E00, 0x9FFF),
    (0xAC00, 0xD7A3),
    (0x20000, 0x2A6DF),
];

/// Ideographs with a numeric value, which Swift's `isNumber` accepts alongside the number
/// categories.
const NUMERIC_IDEOGRAPHS: &[(u32, u32)] = &[
    (0x3405, 0x3405),
    (0x3483, 0x3483),
    (0x382A, 0x382A),
    (0x3B4D, 0x3B4D),
    (0x4E00, 0x4E00),
    (0x4E03, 0x4E03),
    (0x4E07, 0x4E07),
    (0x4E09, 0x4E09),
    (0x4E24, 0x4E24),
    (0x4E5D, 0x4E5D),
    (0x4E8C, 0x4E8C),
    (0x4E94, 0x4E94),
    (0x4E96, 0x4E96),
    (0x4EAC, 0x4EAC),
    (0x4EBF, 0x4EC0),
    (0x4EDF, 0x4EDF),
    (0x4EE8, 0x4EE8),
    (0x4F0D, 0x4F0D),
    (0x4F70, 0x4F70),
    (0x4FE9, 0x4FE9),
    (0x5006, 0x5006),
    (0x5104, 0x5104),
    (0x5146, 0x5146),
    (0x5169, 0x5169),
    (0x516B, 0x516B),
    (0x516D, 0x516D),
    (0x5341, 0x5341),
    (0x5343, 0x5345),
    (0x534C, 0x534C),
    (0x53C1, 0x53C4),
    (0x56DB, 0x56DB),
    (0x58F1, 0x58F1),
    (0x58F9, 0x58F9),
    (0x5E7A, 0x5E7A),
    (0x5EFE, 0x5EFF),
    (0x5F0C, 0x5F0E),
    (0x5F10, 0x5F10),
    (0x62D0, 0x62D0),
    (0x62FE, 0x62FE),
    (0x634C, 0x634C),
    (0x67D2, 0x67D2),
    (0x6D1E, 0x6D1E),
    (0x6F06, 0x6F06),
    (0x7396, 0x7396),
    (0x767E, 0x767E),
    (0x7695, 0x7695),
    (0x79ED, 0x79ED),
    (0x8086, 0x8086),
    (0x842C, 0x842C),
    (0x8CAE, 0x8CAE),
    (0x8CB3, 0x8CB3),
    (0x8D30, 0x8D30),
    (0x920E, 0x920E),
    (0x94A9, 0x94A9),
    (0x9621, 0x9621),
    (0x9646, 0x9646),
    (0x964C, 0x964C),
    (0x9678, 0x9678),
    (0x96F6, 0x96F6),
    (0x20001, 0x20001),
    (0x20064, 0x20064),
    (0x200E2, 0x200E2),
    (0x20121, 0x20121),
    (0x2092A, 0x2092A),
    (0x20983, 0x20983),
    (0x2098C, 0x2098C),
    (0x2099C, 0x2099C),
    (0x20AEA, 0x20AEA),
    (0x20AFD, 0x20AFD),
    (0x20B19, 0x20B19),
    (0x22390, 0x22390),
    (0x22998, 0x22998),
    (0x23B1B, 0x23B1B),
    (0x2626D, 0x2626D),
];

/// The titlecase letters, the digraphs and the Greek capitals with prosgegrammeni.
const TITLECASE: &[(u32, u32)] = &[
    (0x01C5, 0x01C5),
    (0x01C8, 0x01C8),
    (0x01CB, 0x01CB),
    (0x01F2, 0x01F2),
    (0x1F88, 0x1F8F),
    (0x1F98, 0x1F9F),
    (0x1FA8, 0x1FAF),
    (0x1FBC, 0x1FBC),
    (0x1FCC, 0x1FCC),
    (0x1FFC, 0x1FFC),
];

/// Lowercase letters whose titlecase is not their uppercase. Georgian Mkhedruli, which
/// titlecases to itself, is handled apart.
const TITLE_MAPPINGS: &[(char, &str)] = &[
    ('\u{DF}', "Ss"),
    ('\u{1C6}', "\u{1C5}"),
    ('\u{1C9}', "\u{1C8}"),
    ('\u{1CC}', "\u{1CB}"),
    ('\u{1F3}', "\u{1F2}"),
    ('\u{587}', "\u{535}\u{582}"),
    ('\u{1F80}', "\u{1F88}"),
    ('\u{1F81}', "\u{1F89}"),
    ('\u{1F82}', "\u{1F8A}"),
    ('\u{1F83}', "\u{1F8B}"),
    ('\u{1F84}', "\u{1F8C}"),
    ('\u{1F85}', "\u{1F8D}"),
    ('\u{1F86}', "\u{1F8E}"),
    ('\u{1F87}', "\u{1F8F}"),
    ('\u{1F90}', "\u{1F98}"),
    ('\u{1F91}', "\u{1F99}"),
    ('\u{1F92}', "\u{1F9A}"),
    ('\u{1F93}', "\u{1F9B}"),
    ('\u{1F94}', "\u{1F9C}"),
    ('\u{1F95}', "\u{1F9D}"),
    ('\u{1F96}', "\u{1F9E}"),
    ('\u{1F97}', "\u{1F9F}"),
    ('\u{1FA0}', "\u{1FA8}"),
    ('\u{1FA1}', "\u{1FA9}"),
    ('\u{1FA2}', "\u{1FAA}"),
    ('\u{1FA3}', "\u{1FAB}"),
    ('\u{1FA4}', "\u{1FAC}"),
    ('\u{1FA5}', "\u{1FAD}"),
    ('\u{1FA6}', "\u{1FAE}"),
    ('\u{1FA7}', "\u{1FAF}"),
    ('\u{1FB2}', "\u{1FBA}\u{345}"),
    ('\u{1FB3}', "\u{1FBC}"),
    ('\u{1FB4}', "\u{386}\u{345}"),
    ('\u{1FB7}', "\u{391}\u{342}\u{345}"),
    ('\u{1FC2}', "\u{1FCA}\u{345}"),
    ('\u{1FC3}', "\u{1FCC}"),
    ('\u{1FC4}', "\u{389}\u{345}"),
    ('\u{1FC7}', "\u{397}\u{342}\u{345}"),
    ('\u{1FF2}', "\u{1FFA}\u{345}"),
    ('\u{1FF3}', "\u{1FFC}"),
    ('\u{1FF4}', "\u{38F}\u{345}"),
    ('\u{1FF7}', "\u{3A9}\u{342}\u{345}"),
    ('\u{FB00}', "Ff"),
    ('\u{FB01}', "Fi"),
    ('\u{FB02}', "Fl"),
    ('\u{FB03}', "Ffi"),
    ('\u{FB04}', "Ffl"),
    ('\u{FB05}', "St"),
    ('\u{FB06}', "St"),
    ('\u{FB13}', "\u{544}\u{576}"),
    ('\u{FB14}', "\u{544}\u{565}"),
    ('\u{FB15}', "\u{544}\u{56B}"),
    ('\u{FB16}', "\u{54E}\u{576}"),
    ('\u{FB17}', "\u{544}\u{56D}"),
];

fn within(c: char, ranges: &[(u32, u32)]) -> bool {
    ranges
        .iter()
        .any(|&(low, high)| (low..=high).contains(&u32::from(c)))
}

/// How CoreFoundation's capitalization sees a character.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Casing {
    Upper,
    Lower,
    Title,
    Ignorable,
    Uncased,
}

/// The casing class of `c`, or `None` for a character this module cannot place.
fn casing(c: char) -> Option<Casing> {
    if within(c, EXTEND) || within(c, IGNORABLE) {
        Some(Casing::Ignorable)
    } else if within(c, TITLECASE) {
        Some(Casing::Title)
    } else if within(c, NON_LETTER_CASED) {
        (within(c, UNCASED) || c.is_numeric()).then_some(Casing::Uncased)
    } else if c.is_uppercase() {
        Some(Casing::Upper)
    } else if c.is_lowercase() {
        Some(Casing::Lower)
    } else if c.is_ascii() || c.is_numeric() || within(c, UNCASED) || within(c, NUMERIC_IDEOGRAPHS)
    {
        Some(Casing::Uncased)
    } else {
        None
    }
}

fn titlecase(c: char) -> String {
    if let Some((_, title)) = TITLE_MAPPINGS.iter().find(|(lower, _)| *lower == c) {
        (*title).to_owned()
    } else if matches!(u32::from(c), 0x10D0..=0x10FA | 0x10FD..=0x10FF) {
        c.to_string()
    } else {
        c.to_uppercase().collect()
    }
}

/// CoreFoundation's capitalization: a lowercase letter after no cased letter takes its
/// titlecase, an uppercase or titlecase letter after a cased one takes its full lowercase,
/// and ignorable characters leave that state as it was.
fn capitalize(text: &str) -> String {
    let mut out = String::new();
    let mut after_cased = false;
    for c in text.chars() {
        let casing = casing(c).unwrap_or(Casing::Uncased);
        match casing {
            Casing::Lower if !after_cased => out.push_str(&titlecase(c)),
            Casing::Upper | Casing::Title if after_cased => out.extend(c.to_lowercase()),
            _ => out.push(c),
        }
        if casing != Casing::Ignorable {
            after_cased = matches!(casing, Casing::Upper | Casing::Lower | Casing::Title);
        }
    }
    out
}

/// The name's graphemes, or `None` when a character cannot be placed or a combining mark has
/// no base.
fn graphemes(name: &str) -> Option<Vec<String>> {
    let mut graphemes: Vec<String> = Vec::new();
    for c in name.chars() {
        casing(c)?;
        if within(c, EXTEND) {
            let last = graphemes.last_mut()?;
            if last
                .chars()
                .next()
                .is_some_and(|base| within(base, CONTROL))
            {
                return None;
            }
            last.push(c);
        } else {
            graphemes.push(c.to_string());
        }
    }
    Some(graphemes)
}

/// Swift's `Character.isUppercase`. A single scalar has the Uppercase property or is cased and
/// left alone by uppercasing. A longer grapheme is one that uppercasing leaves alone and
/// lowercasing changes.
fn swift_uppercase(grapheme: &str) -> bool {
    let mut scalars = grapheme.chars();
    if let (Some(c), None) = (scalars.next(), scalars.next()) {
        return c.is_uppercase()
            || ((c.is_lowercase() || within(c, TITLECASE))
                && c.to_uppercase().eq(std::iter::once(c)));
    }
    grapheme
        .chars()
        .flat_map(char::to_uppercase)
        .eq(grapheme.chars())
        && !grapheme
            .chars()
            .flat_map(char::to_lowercase)
            .eq(grapheme.chars())
}

/// Swift's `Character.isNumber`: the first scalar has a numeric type.
fn swift_number(grapheme: &str) -> bool {
    grapheme
        .chars()
        .next()
        .is_some_and(|c| c.is_numeric() || within(c, NUMERIC_IDEOGRAPHS))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Class {
    Number,
    Upper,
    Other,
}

/// A name with an underscore splits there: one part stands as it is, several are joined with
/// spaces and capitalized. Any other name splits where a capital follows a non-capital, before
/// an acronym's last capital when two more characters follow it, and where a number meets
/// anything but a capital. Each word in capitals stands; the rest are capitalized. So `iOSApp`
/// is "I OS App", `albumV2` is "Album V2" and `_leading` is "leading".
pub(super) fn union_case_title(name: &str) -> Option<String> {
    let graphemes = graphemes(name)?;
    if graphemes.iter().any(|g| g == "_") {
        let parts: Vec<String> = graphemes
            .split(|g| g == "_")
            .filter(|part| !part.is_empty())
            .map(<[String]>::concat)
            .collect();
        return Some(match parts.as_slice() {
            [] => name.to_owned(),
            [only] => only.clone(),
            _ => capitalize(&parts.join(" ")),
        });
    }
    let class = |g: &str| {
        if swift_number(g) {
            Class::Number
        } else if swift_uppercase(g) {
            Class::Upper
        } else {
            Class::Other
        }
    };
    let classes: Vec<Class> = graphemes.iter().map(|g| class(g)).collect();
    let mut starts = vec![0];
    for i in 1..graphemes.len() {
        let (previous, current) = (classes[i - 1], classes[i]);
        let acronym_end = previous == Class::Upper
            && current == Class::Upper
            && classes.get(i + 1).is_some_and(|&next| next != Class::Upper)
            && i + 2 < graphemes.len();
        if (current == Class::Upper && previous != Class::Upper)
            || acronym_end
            || (current == Class::Number && previous == Class::Other)
            || (previous == Class::Number && current != Class::Number)
        {
            starts.push(i);
        }
    }
    starts.push(graphemes.len());
    Some(
        starts
            .windows(2)
            .map(|bounds| {
                let word = &graphemes[bounds[0]..bounds[1]];
                if word.iter().all(|g| swift_uppercase(g)) {
                    word.concat()
                } else {
                    capitalize(&word.concat())
                }
            })
            .collect::<Vec<_>>()
            .join(" "),
    )
}
