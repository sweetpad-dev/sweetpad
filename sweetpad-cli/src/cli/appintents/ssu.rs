//! The training source Xcode archives beside a shortcut model (`root.ssu.yaml`): each intent's
//! phrase templates and the variables they expand, written as Xcode's YAML emitter writes them.

use super::nlu::LanguageModel;
use std::fmt::Write as _;

/// The archived training source for the app's languages, in their order. Xcode keeps the
/// variables and their locales in dictionaries, so its order of those varies from run to run.
pub(super) fn document(bundle: &str, languages: &[LanguageModel]) -> String {
    let mut out = String::from("apiVersion: ssu/v1\nnlu:\n  shortcuts:\n");
    let _ = writeln!(out, "    bundleIdentifier: {}", scalar(bundle, 6));
    out.push_str("    intents:\n");
    let intents = languages.first().map_or(0, |l| l.intents.len());
    for index in 0..intents {
        let intent = &languages[0].intents[index];
        let _ = writeln!(
            out,
            "    - metadata:\n        name: {}",
            scalar(&intent.identifier, 10)
        );
        let _ = writeln!(out, "        title: {}", scalar(&intent.title, 10));
        out.push_str("      corpuses:\n        training:\n");
        for language in languages {
            corpus(
                &mut out,
                &language.locale,
                &language.intents[index].templates,
            );
        }
    }
    out.push_str("    - metadata:\n        name: +negative\n      corpuses:\n        training:\n");
    for language in languages {
        corpus(&mut out, &language.locale, &language.negative_templates);
    }
    out.push_str("variables:\n");
    variable(
        &mut out,
        "+applicationName",
        "ssu/expansion",
        languages,
        |l| Synonyms::List(l.apps.clone()),
    );
    let mut kinds: Vec<&str> = Vec::new();
    for language in languages {
        for (kind, _) in &language.parameters {
            if !kinds.contains(&kind.as_str()) {
                kinds.push(kind);
            }
        }
    }
    for kind in kinds {
        variable(&mut out, kind, "ssu/parameter", languages, |l| {
            Synonyms::List(
                l.parameters
                    .iter()
                    .find(|(k, _)| k == kind)
                    .map(|(_, titles)| titles.clone())
                    .unwrap_or_default(),
            )
        });
    }
    for resource in ["prefix", "standardAppShortcutNegatives"] {
        variable(
            &mut out,
            &format!("+{resource}"),
            "ssu/expansion",
            languages,
            |l| Synonyms::Reference(format!("ssu://Resources/{resource}/{}.yaml", l.locale)),
        );
    }
    out
}

fn corpus(out: &mut String, locale: &str, templates: &[String]) {
    let _ = writeln!(
        out,
        "        - locale: {}\n          utterances:",
        scalar(locale, 10)
    );
    for template in templates {
        let _ = writeln!(out, "          - {}", scalar(template, 12));
    }
}

enum Synonyms {
    List(Vec<String>),
    Reference(String),
}

fn variable(
    out: &mut String,
    name: &str,
    kind: &str,
    languages: &[LanguageModel],
    synonyms: impl Fn(&LanguageModel) -> Synonyms,
) {
    let _ = writeln!(
        out,
        "- name: {}\n  type: {kind}\n  definitions:",
        scalar(name, 2)
    );
    for language in languages {
        let _ = write!(
            out,
            "  - locale: {}\n    synomyms:",
            scalar(&language.locale, 4)
        );
        match synonyms(language) {
            Synonyms::List(list) if list.is_empty() => out.push_str(" []\n"),
            Synonyms::List(list) => {
                out.push('\n');
                for synonym in list {
                    let _ = writeln!(out, "    - {}", scalar(&synonym, 6));
                }
            }
            Synonyms::Reference(path) => {
                let _ = writeln!(out, "\n      $ref: {}", scalar(&path, 8));
            }
        }
    }
}

/// A phrase template as Xcode's training processor reads it: `${name}` variables, `{…}`
/// optional parts, `(…)` groups, `|` alternatives and a backslash escaping one of `$|(){}`.
pub(super) enum Template {
    Text(String),
    Variable(String),
    Sequence(Vec<Template>),
    Alternatives(Vec<Template>),
    Optional(Box<Template>),
}

impl Template {
    pub fn parse(text: &str) -> Result<Self, String> {
        let chars: Vec<char> = text.chars().collect();
        let mut at = 0;
        let template = Self::alternatives(&chars, &mut at)?;
        if at < chars.len() {
            return Err("unbalanced brackets".into());
        }
        Ok(template)
    }

    fn alternatives(chars: &[char], at: &mut usize) -> Result<Self, String> {
        let mut options = vec![Self::sequence(chars, at)?];
        while chars.get(*at) == Some(&'|') {
            *at += 1;
            options.push(Self::sequence(chars, at)?);
        }
        Ok(Self::Alternatives(options))
    }

    fn sequence(chars: &[char], at: &mut usize) -> Result<Self, String> {
        let mut parts = Vec::new();
        let mut text = String::new();
        while let Some(&c) = chars.get(*at) {
            if matches!(c, '|' | ')' | '}') {
                break;
            }
            *at += 1;
            let part = match c {
                '\\' => match chars.get(*at) {
                    Some(&e) if "$|(){}".contains(e) => {
                        *at += 1;
                        text.push(e);
                        continue;
                    }
                    _ => {
                        return Err(
                            "\\ should be followed by one of the supported escaped chars: $, |, (, ), {, or }"
                                .into(),
                        );
                    }
                },
                '$' => {
                    if chars.get(*at) != Some(&'{') {
                        return Err(
                            "Incomplete variable reference: \u{60}$\u{60} should be followed by \u{60}{...}\u{60}."
                                .into(),
                        );
                    }
                    let rest = &chars[*at + 1..];
                    let end = rest
                        .iter()
                        .position(|&c| c == '}')
                        .ok_or("unterminated variable reference")?;
                    *at += end + 2;
                    Self::Variable(rest[..end].iter().collect())
                }
                '{' | '(' => {
                    let inner = Self::alternatives(chars, at)?;
                    let close = if c == '{' { '}' } else { ')' };
                    if chars.get(*at) != Some(&close) {
                        return Err("unbalanced brackets".into());
                    }
                    *at += 1;
                    if c == '{' {
                        Self::Optional(Box::new(inner))
                    } else {
                        inner
                    }
                }
                c => {
                    text.push(c);
                    continue;
                }
            };
            if !text.is_empty() {
                parts.push(Self::Text(std::mem::take(&mut text)));
            }
            parts.push(part);
        }
        if !text.is_empty() {
            parts.push(Self::Text(text));
        }
        // An empty alternative, group or template is a parse error to Xcode.
        if parts.is_empty() {
            return Err("empty alternative".into());
        }
        Ok(Self::Sequence(parts))
    }

    /// Every phrase the template says, in Xcode's order: the leftmost part varies slowest and
    /// an optional part's absence comes first. Nothing is deduplicated.
    pub fn expand(
        &self,
        variables: &dyn Fn(&str) -> Option<Vec<String>>,
    ) -> Result<Vec<String>, String> {
        Ok(match self {
            Self::Text(text) => vec![text.clone()],
            Self::Variable(name) => {
                variables(name).ok_or_else(|| format!("unresolved variable(s) found: {name}"))?
            }
            Self::Sequence(parts) => {
                let mut phrases = vec![String::new()];
                for part in parts {
                    let options = part.expand(variables)?;
                    phrases = phrases
                        .iter()
                        .flat_map(|phrase| options.iter().map(move |o| format!("{phrase}{o}")))
                        .collect();
                }
                phrases
            }
            Self::Alternatives(options) => {
                let mut phrases = Vec::new();
                for option in options {
                    phrases.extend(option.expand(variables)?);
                }
                phrases
            }
            Self::Optional(inner) => {
                let mut phrases = vec![String::new()];
                phrases.extend(inner.expand(variables)?);
                phrases
            }
        })
    }
}

/// A string as Xcode's emitter (libyaml, under Yams) writes it in block context: plain when
/// that reads back as the same string, otherwise single-quoted, otherwise double-quoted.
/// `indent` is the column a single-quoted scalar's continuation lines start at.
fn scalar(text: &str, indent: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    let analysis = analyze(&chars);
    // Yams quotes a string that would read back as another type.
    let plain = !resolves_to_other_type(&chars) && analysis.block_plain;
    if plain {
        text.to_owned()
    } else if analysis.single_quoted {
        single_quoted(&chars, indent)
    } else {
        double_quoted(&chars)
    }
}

struct Analysis {
    block_plain: bool,
    single_quoted: bool,
}

fn is_break(c: char) -> bool {
    matches!(c, '\r' | '\n' | '\u{85}' | '\u{2028}' | '\u{2029}')
}

fn is_blank_or_end(c: Option<char>) -> bool {
    c.is_none_or(|c| c == ' ' || c == '\t' || is_break(c))
}

fn is_printable(c: char) -> bool {
    let c = u32::from(c);
    c == 0x0A
        || (0x20..=0x7E).contains(&c)
        || (0xA0..=0xD7FF).contains(&c)
        || ((0xE000..=0xFFFD).contains(&c) && c != 0xFEFF)
}

/// libyaml's `yaml_emitter_analyze_scalar`, for the block styles.
fn analyze(chars: &[char]) -> Analysis {
    if chars.is_empty() {
        return Analysis {
            block_plain: true,
            single_quoted: true,
        };
    }
    let mut block_indicators = matches!(chars, ['-', '-', '-', ..] | ['.', '.', '.', ..]);
    let (mut special, mut line_breaks) = (false, false);
    let (mut leading, mut trailing, mut break_space, mut space_break) =
        (false, false, false, false);
    let (mut previous_space, mut previous_break) = (false, false);
    let mut preceded_by_whitespace = true;
    for (index, &c) in chars.iter().enumerate() {
        let followed_by_whitespace = is_blank_or_end(chars.get(index + 1).copied());
        let (first, last) = (index == 0, index + 1 == chars.len());
        if first {
            if "#,[]{}&*!|>'\"%@\u{60}".contains(c)
                || (matches!(c, '?' | ':' | '-') && followed_by_whitespace)
            {
                block_indicators = true;
            }
        } else if (c == ':' && followed_by_whitespace) || (c == '#' && preceded_by_whitespace) {
            block_indicators = true;
        }
        if !is_printable(c) {
            special = true;
        }
        if is_break(c) {
            line_breaks = true;
        }
        if c == ' ' {
            leading |= first;
            trailing |= last;
            break_space |= previous_break;
            (previous_space, previous_break) = (true, false);
        } else if is_break(c) {
            leading |= first;
            trailing |= last;
            space_break |= previous_space;
            (previous_space, previous_break) = (false, true);
        } else {
            (previous_space, previous_break) = (false, false);
        }
        preceded_by_whitespace = is_blank_or_end(Some(c));
    }
    Analysis {
        block_plain: !(leading
            || trailing
            || break_space
            || space_break
            || special
            || line_breaks
            || block_indicators),
        single_quoted: !(break_space || space_break || special),
    }
}

/// libyaml's `yaml_emitter_write_single_quoted`, with no line width.
fn single_quoted(chars: &[char], indent: usize) -> String {
    let mut out = String::from("'");
    let mut breaks = false;
    for &c in chars {
        if is_break(c) {
            if !breaks && c == '\n' {
                out.push('\n');
            }
            out.push(c);
            breaks = true;
        } else {
            if breaks {
                out.extend(std::iter::repeat_n(' ', indent));
            }
            if c == '\'' {
                out.push('\'');
            }
            out.push(c);
            breaks = false;
        }
    }
    if breaks {
        out.extend(std::iter::repeat_n(' ', indent));
    }
    out.push('\'');
    out
}

/// libyaml's `yaml_emitter_write_double_quoted`, with no line width.
fn double_quoted(chars: &[char]) -> String {
    let mut out = String::from("\"");
    for &c in chars {
        if is_printable(c) && !is_break(c) && c != '"' && c != '\\' {
            out.push(c);
            continue;
        }
        out.push('\\');
        match c {
            '\0' => out.push('0'),
            '\u{7}' => out.push('a'),
            '\u{8}' => out.push('b'),
            '\t' => out.push('t'),
            '\n' => out.push('n'),
            '\u{b}' => out.push('v'),
            '\u{c}' => out.push('f'),
            '\r' => out.push('r'),
            '\u{1b}' => out.push('e'),
            '"' => out.push('"'),
            '\\' => out.push('\\'),
            '\u{85}' => out.push('N'),
            '\u{a0}' => out.push('_'),
            '\u{2028}' => out.push('L'),
            '\u{2029}' => out.push('P'),
            c if u32::from(c) <= 0xFF => {
                let _ = write!(out, "x{:02X}", u32::from(c));
            }
            c if u32::from(c) <= 0xFFFF => {
                let _ = write!(out, "u{:04X}", u32::from(c));
            }
            c => {
                let _ = write!(out, "U{:08X}", u32::from(c));
            }
        }
    }
    out.push('"');
    out
}

/// Yams' default resolver patterns for the types other than string: bool, int, float, merge
/// key, null, timestamp and value key, in its own spelling.
const RESOLVED: [&str; 7] = [
    r"^(?:yes|Yes|YES|no|No|NO|true|True|TRUE|false|False|FALSE|on|On|ON|off|Off|OFF)$",
    r"^(?:[-+]?0b[0-1_]+|[-+]?0o?[0-7_]+|[-+]?(?:0|[1-9][0-9_]*)|[-+]?0x[0-9a-fA-F_]+|[-+]?[1-9][0-9_]*(?::[0-5]?[0-9])+)$",
    r"^(?:[-+]?(?:[0-9][0-9_]*)(?:\.[0-9_]*)?(?:[eE][-+]?[0-9]+)?|\.[0-9_]+(?:[eE][-+][0-9]+)?|[-+]?[0-9][0-9_]*(?::[0-5]?[0-9])+\.[0-9_]*|[-+]?\.(?:inf|Inf|INF)|\.(?:nan|NaN|NAN))$",
    r"^(?:<<)$",
    r"^(?:~|null|Null|NULL|)$",
    r"^(?:[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]|[0-9][0-9][0-9][0-9]-[0-9][0-9]?-[0-9][0-9]?(?:[Tt]|[ \t]+)[0-9][0-9]?:[0-9][0-9]:[0-9][0-9](?:\.[0-9]*)?(?:[ \t]*(?:Z|[-+][0-9][0-9]?(?::[0-9][0-9])?))?)$",
    r"^(?:=)$",
];

/// Whether Yams reads the plain text as something other than a string.
fn resolves_to_other_type(chars: &[char]) -> bool {
    RESOLVED.iter().any(|pattern| {
        let body = pattern.trim_start_matches('^').trim_end_matches('$');
        let mut source = body.chars().peekable();
        Pattern::alternation(&mut source).matches(chars, 0, &mut |end| end == chars.len())
    })
}

/// Just enough of a regular expression for Yams' resolver patterns: literals, escapes, classes,
/// `(?:…)` groups, alternation and `?`, `*`, `+`, matched with backtracking.
enum Pattern {
    Char(char),
    Class(Vec<(char, char)>),
    Seq(Vec<Pattern>),
    Alt(Vec<Pattern>),
    Opt(Box<Pattern>),
    Star(Box<Pattern>),
    Plus(Box<Pattern>),
}

type Source<'a> = std::iter::Peekable<std::str::Chars<'a>>;

impl Pattern {
    fn alternation(source: &mut Source<'_>) -> Self {
        let mut options = vec![Self::sequence(source)];
        while source.next_if_eq(&'|').is_some() {
            options.push(Self::sequence(source));
        }
        Self::Alt(options)
    }

    fn sequence(source: &mut Source<'_>) -> Self {
        let mut parts = Vec::new();
        while let Some(&c) = source.peek() {
            if c == '|' || c == ')' {
                break;
            }
            source.next();
            let atom = match c {
                '(' => {
                    // Every group in the patterns is non-capturing: `(?:`.
                    source.next();
                    source.next();
                    let inner = Self::alternation(source);
                    source.next();
                    inner
                }
                '[' => {
                    let mut ranges = Vec::new();
                    while let Some(c) = source.next().filter(|&c| c != ']') {
                        let c = if c == '\\' { escaped(source.next()) } else { c };
                        if source.next_if_eq(&'-').is_some() {
                            let end = source.next().unwrap_or(c);
                            ranges.push((c, end));
                        } else {
                            ranges.push((c, c));
                        }
                    }
                    Self::Class(ranges)
                }
                '\\' => Self::Char(escaped(source.next())),
                c => Self::Char(c),
            };
            parts.push(match source.peek() {
                Some('?') => Self::Opt(Box::new(atom)),
                Some('*') => Self::Star(Box::new(atom)),
                Some('+') => Self::Plus(Box::new(atom)),
                _ => {
                    parts.push(atom);
                    continue;
                }
            });
            source.next();
        }
        Self::Seq(parts)
    }

    /// Whether the pattern matches at `at` with `rest` accepting where it ends.
    fn matches(&self, s: &[char], at: usize, rest: &mut dyn FnMut(usize) -> bool) -> bool {
        match self {
            Self::Char(c) => s.get(at) == Some(c) && rest(at + 1),
            Self::Class(ranges) => {
                s.get(at)
                    .is_some_and(|c| ranges.iter().any(|(a, b)| (a..=b).contains(&c)))
                    && rest(at + 1)
            }
            Self::Seq(parts) => Self::sequence_matches(parts, s, at, rest),
            Self::Alt(options) => options.iter().any(|p| p.matches(s, at, rest)),
            Self::Opt(inner) => inner.matches(s, at, rest) || rest(at),
            Self::Star(inner) => Self::repeat(inner, s, at, rest),
            Self::Plus(inner) => {
                inner.matches(s, at, &mut |next| Self::repeat(inner, s, next, rest))
            }
        }
    }

    fn sequence_matches(
        parts: &[Self],
        s: &[char],
        at: usize,
        rest: &mut dyn FnMut(usize) -> bool,
    ) -> bool {
        match parts.split_first() {
            None => rest(at),
            Some((first, others)) => first.matches(s, at, &mut |next| {
                Self::sequence_matches(others, s, next, rest)
            }),
        }
    }

    fn repeat(inner: &Self, s: &[char], at: usize, rest: &mut dyn FnMut(usize) -> bool) -> bool {
        inner.matches(s, at, &mut |next| {
            next > at && Self::repeat(inner, s, next, rest)
        }) || rest(at)
    }
}

fn escaped(c: Option<char>) -> char {
    match c {
        Some('t') => '\t',
        Some(c) => c,
        None => '\\',
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::cli::appintents::nlu::{Expansions, LanguageModel};
    use serde_json::Value;

    fn training_source(metadata: &str, app: &str) -> String {
        let metadata: Value = serde_json::from_str(metadata).unwrap();
        let language = LanguageModel::new(
            "en",
            &[app.to_owned()],
            &metadata,
            &std::collections::BTreeMap::new(),
            &Expansions::english().unwrap(),
            false,
        )
        .unwrap();
        document(&format!("dev.sweetpad.{app}"), &[language])
    }

    #[test]
    fn the_training_source_is_written_as_xcode_writes_it() {
        assert_eq!(
            training_source(
                include_str!("../../../fixtures/appintents/extract.actionsdata"),
                "DataApp"
            ),
            include_str!("../../../fixtures/appintents/root.ssu.yaml")
        );
        // Negative phrases, and a parameter's type as its variable.
        assert_eq!(
            training_source(
                include_str!("../../../fixtures/appintents/ShortcutOptionsProbe.actionsdata"),
                "ShortcutOptionsProbe"
            ),
            include_str!("../../../fixtures/appintents/ShortcutOptionsProbe.ssu.yaml")
        );
    }

    #[test]
    fn templates_expand_as_xcodes_training_processor_expands_them() {
        let variables = |name: &str| match name {
            "+prefix" => Some(vec!["hey Siri".into(), "Siri".into()]),
            "Size" => Some(vec!["Small".into(), "Large".into()]),
            _ => None,
        };
        let expand = |text: &str| Template::parse(text).and_then(|t| t.expand(&variables));
        // As Xcode 27 trained each phrase: the leftmost part varies slowest, an optional
        // part's absence comes first, an alternative at the top level drops the prefix, and
        // nothing is deduplicated.
        assert_eq!(
            expand("{${+prefix} }Open {x} [y] (z) a|b in").unwrap(),
            [
                "Open  [y] z a",
                "Open x [y] z a",
                "hey Siri Open  [y] z a",
                "hey Siri Open x [y] z a",
                "Siri Open  [y] z a",
                "Siri Open x [y] z a",
                "b in"
            ]
        );
        assert_eq!(expand("{a|a} ${Size}").unwrap().len(), 6);
        assert_eq!(expand("\\$ \\| \\( \\) \\{ \\}").unwrap(), ["$ | ( ) { }"]);
        for (text, error) in [
            (
                "$5",
                "Incomplete variable reference: `$` should be followed by `{...}`.",
            ),
            (
                "a \\ b",
                "\\ should be followed by one of the supported escaped chars: $, |, (, ), {, or }",
            ),
            ("{c", "unbalanced brackets"),
            ("c }", "unbalanced brackets"),
            ("|a", "empty alternative"),
            ("()", "empty alternative"),
            ("${Unknown}", "unresolved variable(s) found: Unknown"),
        ] {
            assert_eq!(expand(text).unwrap_err(), error, "{text}");
        }
    }

    #[test]
    fn scalars_are_quoted_as_xcodes_emitter_quotes_them() {
        // Each title and the line Xcode 27's training processor wrote for it.
        for (text, expected) in [
            ("plain words", "plain words"),
            ("Yes", "'Yes'"),
            ("y", "y"),
            ("123", "'123'"),
            ("1_000", "'1_000'"),
            ("190:20:30", "'190:20:30'"),
            ("-.Inf", "'-.Inf'"),
            ("~", "'~'"),
            (
                "2001-12-14t21:59:43.10-05:00",
                "'2001-12-14t21:59:43.10-05:00'",
            ),
            ("<<", "'<<'"),
            ("a: b", "'a: b'"),
            ("a:b", "a:b"),
            ("a #b", "'a #b'"),
            ("a#b", "a#b"),
            ("- dash", "'- dash'"),
            ("-dash", "-dash"),
            ("?q", "?q"),
            ("x]", "x]"),
            ("{y}", "'{y}'"),
            ("'quote", "'''quote'"),
            (" lead", "' lead'"),
            ("it's", "it's"),
            ("naïve", "naïve"),
            ("emoji 😀", "\"emoji \\U0001F600\""),
            ("tab\there", "\"tab\\there\""),
            ("line\nbreak", "'line\n\n      break'"),
            ("--- x", "'--- x'"),
            ("1e3", "'1e3'"),
            ("+", "+"),
            ("-", "'-'"),
            ("00", "'00'"),
            ("1,000", "1,000"),
            ("\u{a0}nbsp", "\u{a0}nbsp"),
            ("", "''"),
        ] {
            assert_eq!(scalar(text, 6), expected, "{text:?}");
        }
    }
}
