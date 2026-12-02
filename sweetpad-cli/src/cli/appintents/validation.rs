//! The structured catalog diagnostics consumed by Swift Build.
#![allow(clippy::print_stdout)]

use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Default)]
struct Args {
    sources: Vec<PathBuf>,
    metadata: PathBuf,
    disabled: bool,
    app_name_override: bool,
}

#[must_use]
pub fn main(arguments: &[String]) -> ExitCode {
    let diagnostics = match parse(arguments).and_then(|args| validate(&args)) {
        Ok(diagnostics) => diagnostics,
        Err(message) => vec![json!({"path": "", "status": "error", "message": message})],
    };
    let failed = diagnostics.iter().any(|d| d["status"] == "error");
    println!("{}", serde_json::to_string(&diagnostics).unwrap());
    if failed {
        ExitCode::from(255)
    } else {
        ExitCode::SUCCESS
    }
}

fn parse(arguments: &[String]) -> Result<Args, String> {
    let mut out = Args::default();
    let mut args = arguments.iter();
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--source-file" => out.sources.push(super::value(flag, &mut args)?.into()),
            "--input-data-path" => out.metadata = super::value(flag, &mut args)?.into(),
            "--disable" => out.disabled = true,
            "--app-name-override" => out.app_name_override = true,
            "--validate-assistant-intents" => {}
            "--platform-family" | "--deployment-target" | "--metadata-file-list" => {
                super::value(flag, &mut args)?;
            }
            _ => {
                return Err(format!(
                    "unsupported appshortcutstringsprocessor option '{flag}'"
                ));
            }
        }
    }
    Ok(out)
}

fn validate(args: &Args) -> Result<Vec<Value>, String> {
    if args.disabled {
        return Ok(Vec::new());
    }
    let messages = Messages::for_metadata(&args.metadata)?;
    // Apple's validator reads the last source it recognizes by name, and ignores the others.
    // Xcode 26's reads an AssistantIntents catalog only when no App Shortcuts one comes with it.
    let named = |names: &[&str]| {
        args.sources.iter().rev().find(|source| {
            source
                .file_name()
                .and_then(|s| s.to_str())
                .is_some_and(|name| names.contains(&name))
        })
    };
    let shortcuts = ["AppShortcuts.strings", "AppShortcuts.xcstrings"];
    let assistant = ["AssistantIntents.strings", "AssistantIntents.xcstrings"];
    let source = if messages.xcode26 {
        named(&shortcuts).or_else(|| named(&assistant))
    } else {
        named(&[shortcuts, assistant].concat())
    }
    .ok_or("Missing or incorrect '--source-file' file path. It should be a path to 'AppShortcuts.strings' or 'AssistantIntents.strings'")?;
    let path = args.metadata.join("extract.actionsdata");
    let metadata: Value = serde_json::from_slice(
        &std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?,
    )
    .map_err(|e| e.to_string())?;
    let mut used = BTreeMap::new();
    for shortcut in metadata["autoShortcuts"].as_array().into_iter().flatten() {
        for phrase in shortcut["phraseTemplates"].as_array().into_iter().flatten() {
            if let Some(key) = phrase["key"].as_str() {
                used.insert(
                    key,
                    shortcut["actionIdentifier"].as_str().unwrap_or_default(),
                );
            }
        }
    }
    let negatives: Vec<&str> = metadata["negativePhrases"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| p["phrase"]["key"].as_str())
        .collect();
    let success = json!({"path": source, "status": "success", "message": ""});
    // Only `_AssistantIntentsProvider`, which the public SDK lacks, registers assistant phrases.
    if source
        .file_name()
        .is_some_and(|name| name.to_string_lossy().starts_with("AssistantIntents"))
    {
        if metadata["assistantIntents"]
            .as_array()
            .is_some_and(|a| !a.is_empty())
        {
            return Err("AssistantIntents phrases are not supported yet".into());
        }
        return Ok(vec![success]);
    }
    let mut diagnostics = diagnose(
        source,
        &metadata,
        &used,
        &negatives,
        args.app_name_override,
        &messages,
    )?;
    if !diagnostics.iter().any(|d| d["status"] == "error") {
        diagnostics.push(success);
    }
    Ok(diagnostics)
}

/// The diagnostics that Xcode 26 words differently.
struct Messages {
    application: &'static str,
    unused: &'static str,
    multiple: &'static str,
    xcode26: bool,
}

impl Messages {
    /// Xcode's App Intents tools number 26.x builds `17…`, as the metadata's `version.json` records.
    fn for_metadata(metadata: &Path) -> Result<Self, String> {
        let path = metadata.join("version.json");
        let version: Value = serde_json::from_slice(
            &std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?,
        )
        .map_err(|e| format!("{}: {e}", path.display()))?;
        let tools = version["toolsVersion"]
            .as_str()
            .ok_or_else(|| format!("{}: expected a toolsVersion", path.display()))?;
        Ok(Self::new(matches!(
            tools.as_bytes(),
            [b'1', b'7', b'A'..=b'Z', ..]
        )))
    }

    fn new(xcode26: bool) -> Self {
        if xcode26 {
            Self {
                application: "Invalid Utterance. Every App Shortcut utterance should have one '${applicationName}' in it.",
                unused: "This phrase is not used in any App Shortcut or as a Negative Phrase.",
                multiple: "Multiple parameters detected in phrase. A single phrase can only use a single parameter.",
                xcode26,
            }
        } else {
            Self {
                application: "Every App Shortcut utterance should contain '${applicationName}'",
                unused: "This phrase is not used in any App Shortcut or as a Negative Phrase",
                multiple: "A single phrase can only use a single parameter",
                xcode26,
            }
        }
    }

    fn negative(&self, name: &str) -> String {
        if self.xcode26 {
            format!("Invalid negative phrase. Found parameter named {name}.")
        } else {
            format!("Invalid negative phrase, found parameter named '{name}'")
        }
    }

    fn parameter_type(&self, name: &str) -> String {
        if self.xcode26 {
            format!(
                "Invalid parameter type. AppEntity and AppEnum are the only allowed types for {name}"
            )
        } else {
            format!("'AppEntity' and 'AppEnum' are the only allowed types for '{name}'")
        }
    }
}

/// Each entry's diagnostics: a negative phrase's translations by the negative rules, a shortcut
/// phrase's by the phrase rules, and anything else as unused.
fn diagnose(
    source: &Path,
    metadata: &Value,
    used: &BTreeMap<&str, &str>,
    negatives: &[&str],
    app_name_override: bool,
    messages: &Messages,
) -> Result<Vec<Value>, String> {
    let mut diagnostics = Vec::new();
    let mut report = |entry: &Entry, locale: Option<&str>, status: &str, message: &str| {
        for line in &entry.lines {
            let mut diagnostic = json!({
                "path": source, "key": entry.key, "line": line, "status": status, "message": message,
            });
            if let Some(locale) = locale {
                diagnostic["languageCode"] = json!(locale);
            }
            diagnostics.push(diagnostic);
        }
    };
    let entries = entries(source)?;
    for (index, entry) in entries.iter().enumerate() {
        let key = entry.key.as_str();
        let message = if negatives.contains(&key) {
            negative_error(&entry.text, messages)?.map(|message| ("error", message))
        } else if let Some(action) = used.get(key) {
            phrase_error(
                &entry.text,
                action,
                &metadata["actions"][*action],
                app_name_override,
                messages,
            )?
            .map(|message| ("error", message))
        } else {
            Some(("warning", messages.unused.to_string()))
        };
        if let Some((status, message)) = message {
            report(entry, entry.locale.as_deref(), status, &message);
        }
        // A key that is both a shortcut phrase and a negative phrase is itself checked as a
        // negative phrase, once, after its translations.
        let last = entries.get(index + 1).is_none_or(|next| next.key != key);
        if last
            && used.contains_key(key)
            && negatives.contains(&key)
            && let Some(message) = negative_error(key, messages)?
        {
            report(entry, None, "error", &message);
        }
    }
    Ok(diagnostics)
}

/// The names of a phrase's `${name}` parameters, `${applicationName}` included. Like Apple's
/// validator, a name is word characters only, and anything else is plain text.
fn tokens(text: &str) -> Result<Vec<&str>, String> {
    let mut names = Vec::new();
    let mut search = 0;
    while let Some(offset) = text[search..].find("${") {
        let start = search + offset + 2;
        search = start;
        let rest = &text[start..];
        let end = rest
            .find(|c: char| !(c.is_alphanumeric() || c == '_'))
            .unwrap_or(rest.len());
        match rest[end..].chars().next() {
            Some('}') if end > 0 => names.push(&rest[..end]),
            // A combining mark is a word character to Apple's validator but not to `char`.
            Some(c) if !c.is_ascii() && end > 0 => {
                return Err(format!(
                    "unsupported character '{c}' in App Shortcut parameter '{}'",
                    &rest[..end]
                ));
            }
            _ => {}
        }
    }
    Ok(names)
}

fn phrase_error(
    text: &str,
    identifier: &str,
    action: &Value,
    app_name_override: bool,
    messages: &Messages,
) -> Result<Option<String>, String> {
    let names = tokens(text)?;
    if !app_name_override && !names.contains(&"applicationName") {
        return Ok(Some(messages.application.into()));
    }
    let parameters: Vec<_> = names
        .into_iter()
        .filter(|name| *name != "applicationName")
        .collect();
    let [name] = parameters.as_slice() else {
        return Ok((parameters.len() > 1).then(|| messages.multiple.into()));
    };
    let Some(parameter) = action["parameters"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|p| p["name"] == *name)
    else {
        return Ok(Some(format!(
            "Parameter named {name} not found in {identifier}"
        )));
    };
    let kind = &parameter["valueType"];
    if kind["entity"].is_object() || kind["linkEnumeration"].is_object() {
        return Ok(None);
    }
    Ok(Some(messages.parameter_type(name)))
}

/// A negative phrase may name the app, and no parameter.
fn negative_error(text: &str, messages: &Messages) -> Result<Option<String>, String> {
    Ok(tokens(text)?
        .into_iter()
        .find(|name| *name != "applicationName")
        .map(|name| messages.negative(name)))
}

const MALFORMED: &str = "Malformed AppShortcuts.strings file";

/// One phrase as Apple's validator reports it: a catalog entry carries its locale on line 1,
/// and a strings table entry the number of each line that contains its key.
struct Entry {
    key: String,
    locale: Option<String>,
    lines: Vec<usize>,
    text: String,
}

fn entries(source: &Path) -> Result<Vec<Entry>, String> {
    let data = std::fs::read(source).map_err(|e| format!("{}: {e}", source.display()))?;
    if source.extension().is_some_and(|s| s == "strings") {
        return table(&data);
    }
    let value: Value = serde_json::from_slice(&data).map_err(|_| MALFORMED)?;
    let strings = value["strings"].as_object().ok_or(MALFORMED)?;
    let mut result = Vec::new();
    for (key, entry) in strings {
        let localizations = match entry.get("localizations") {
            _ if !entry.is_object() => return Err(MALFORMED.into()),
            None => continue,
            Some(localizations) => localizations.as_object().ok_or(MALFORMED)?,
        };
        for (locale, value) in localizations {
            // Apple's validator checks no localization with variations, even its string unit.
            if value["variations"].is_object() {
                continue;
            }
            let text = value["stringUnit"]["value"].as_str().ok_or(MALFORMED)?;
            result.push(Entry {
                key: key.clone(),
                locale: Some(locale.clone()),
                lines: vec![1],
                text: text.to_string(),
            });
        }
    }
    Ok(result)
}

/// A UTF-8 strings table, in the text or XML property list format, whose values are all
/// strings. Apple's validator finds each key's lines by searching the raw text for it.
fn table(data: &[u8]) -> Result<Vec<Entry>, String> {
    let data = data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(data);
    let text = std::str::from_utf8(data).map_err(|_| MALFORMED)?;
    if text.is_empty() {
        return Err(MALFORMED.into());
    }
    let mut pairs = Vec::new();
    if text.trim_start().starts_with("<?xml") {
        let root = sweetpad_lib::xcscheme::parse(text).map_err(|_| MALFORMED)?;
        let dict = root
            .child("dict")
            .filter(|_| root.name == "plist")
            .ok_or(MALFORMED)?;
        for pair in dict.children.chunks(2) {
            match pair {
                [key, value] if key.name == "key" && value.name == "string" => {
                    pairs.push((key.text.clone(), value.text.clone()));
                }
                _ => return Err(MALFORMED.into()),
            }
        }
    } else {
        pairs = Strings::new(text).table().ok_or(MALFORMED)?;
    }
    let lines: Vec<&str> = text.split(['\r', '\n']).collect();
    Ok(pairs
        .into_iter()
        .map(|(key, value)| Entry {
            lines: (1..=lines.len())
                .filter(|line| lines[line - 1].contains(key.as_str()))
                .collect(),
            key,
            locale: None,
            text: value,
        })
        .collect())
}

/// The strings file format of Apple's property list parser: `key = value;` and `key;` entries
/// of quoted or unquoted strings, read up to a character that can't start one. With nothing
/// read that way, the file must hold one braced dictionary of them instead.
struct Strings<'a> {
    text: &'a [u8],
    at: usize,
}

impl<'a> Strings<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            text: text.as_bytes(),
            at: 0,
        }
    }

    fn table(&mut self) -> Option<Vec<(String, String)>> {
        let pairs = self.entries()?;
        if !pairs.is_empty() {
            return Some(pairs);
        }
        self.at = 0;
        self.skip();
        if self.peek().is_none() {
            return Some(pairs);
        }
        self.expect(b'{')?;
        let pairs = self.entries()?;
        self.expect(b'}')?;
        self.skip();
        self.peek().is_none().then_some(pairs)
    }

    fn entries(&mut self) -> Option<Vec<(String, String)>> {
        let mut pairs = Vec::new();
        loop {
            self.skip();
            match self.peek() {
                Some(c) if c == b'"' || c == b'\'' || unquoted(c) => {}
                _ => return Some(pairs),
            }
            let key = self.string()?;
            self.skip();
            let value = if self.peek() == Some(b'=') {
                self.at += 1;
                self.skip();
                let value = self.string()?;
                self.skip();
                value
            } else {
                key.clone()
            };
            self.expect(b';')?;
            pairs.push((key, value));
        }
    }

    fn peek(&self) -> Option<u8> {
        self.text.get(self.at).copied()
    }

    fn expect(&mut self, byte: u8) -> Option<()> {
        self.skip();
        (self.peek() == Some(byte)).then(|| self.at += 1)
    }

    /// Whitespace and comments. An unterminated block comment runs to the end.
    fn skip(&mut self) {
        while let Some(c) = self.peek() {
            let rest = &self.text[self.at..];
            if c.is_ascii_whitespace() {
                self.at += 1;
            } else if rest.starts_with(b"//") {
                self.at += rest
                    .iter()
                    .position(|&c| c == b'\n' || c == b'\r')
                    .unwrap_or(rest.len());
            } else if rest.starts_with(b"/*") {
                self.at += rest[2..]
                    .windows(2)
                    .position(|w| w == b"*/")
                    .map_or(rest.len(), |end| end + 4);
            } else {
                break;
            }
        }
    }

    fn string(&mut self) -> Option<String> {
        let quote = self.peek()?;
        if quote != b'"' && quote != b'\'' {
            let start = self.at;
            while self.peek().is_some_and(unquoted) {
                self.at += 1;
            }
            let word = &self.text[start..self.at];
            return (!word.is_empty()).then(|| String::from_utf8_lossy(word).into_owned());
        }
        self.at += 1;
        let mut units = Vec::new();
        loop {
            let c = self.peek()?;
            self.at += 1;
            if c == quote {
                break;
            }
            if c != b'\\' {
                units.push(c);
                continue;
            }
            let escaped = self.peek()?;
            self.at += 1;
            let decoded = match escaped {
                b'a' => 7,
                b'b' => 8,
                b'f' => 12,
                b'n' => b'\n',
                b'r' => b'\r',
                b't' => b'\t',
                b'v' => 11,
                b'0'..=b'7' => {
                    let mut value = u32::from(escaped - b'0');
                    for _ in 0..2 {
                        match self.peek() {
                            Some(d @ b'0'..=b'7') => {
                                value = value * 8 + u32::from(d - b'0');
                                self.at += 1;
                            }
                            _ => break,
                        }
                    }
                    push_char(&mut units, char::from_u32(value)?);
                    continue;
                }
                b'U' => {
                    let mut value = 0;
                    for _ in 0..4 {
                        match self.peek().and_then(|d| char::from(d).to_digit(16)) {
                            Some(d) => {
                                value = value * 16 + d;
                                self.at += 1;
                            }
                            None => break,
                        }
                    }
                    push_char(&mut units, char::from_u32(value)?);
                    continue;
                }
                other => other,
            };
            units.push(decoded);
        }
        String::from_utf8(units).ok()
    }
}

fn unquoted(c: u8) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, b'_' | b'$' | b'/' | b':' | b'.' | b'-')
}

fn push_char(units: &mut Vec<u8>, c: char) {
    units.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn negative_phrases_name_the_app_and_no_parameter() {
        // As Xcode 27's and Xcode 26's validators reported for each translation.
        for (text, xcode27, xcode26) in [
            ("Laisse tomber", None, None),
            ("${applicationName} ${applicationName}", None, None),
            ("Laisse ${foo", None, None),
            (
                "Laisse ${b} ${a} ${applicationName}",
                Some("Invalid negative phrase, found parameter named 'b'"),
                Some("Invalid negative phrase. Found parameter named b."),
            ),
            (
                "${applicationName} ${zed}",
                Some("Invalid negative phrase, found parameter named 'zed'"),
                Some("Invalid negative phrase. Found parameter named zed."),
            ),
        ] {
            for (xcode26_messages, expected) in [(false, xcode27), (true, xcode26)] {
                assert_eq!(
                    negative_error(text, &Messages::new(xcode26_messages))
                        .unwrap()
                        .as_deref(),
                    expected,
                    "{text}"
                );
            }
        }
    }

    #[test]
    fn phrases_are_checked_as_apples_validator_checks_them() {
        // Each phrase and the message Xcode 27's and Xcode 26's validators reported for it.
        let action = json!({"parameters": [
            {"name": "name", "valueType": {"primitive": {"wrapper": {"typeIdentifier": 0}}}},
            {"name": "hue", "valueType": {"linkEnumeration": {"wrapper": {"identifier": "Hue"}}}},
            {"name": "thing", "valueType": {"entity": {"wrapper": {"typeName": "Thing"}}}},
            {"name": "hues", "valueType": {"array": {"wrapper": {"memberValueType":
                {"linkEnumeration": {"wrapper": {"identifier": "Hue"}}}}}}},
        ]});
        let app = Some("Every App Shortcut utterance should contain '${applicationName}'");
        let app26 = Some(
            "Invalid Utterance. Every App Shortcut utterance should have one '${applicationName}' in it.",
        );
        let multiple = Some("A single phrase can only use a single parameter");
        let multiple26 = Some(
            "Multiple parameters detected in phrase. A single phrase can only use a single parameter.",
        );
        let kind = Some("'AppEntity' and 'AppEnum' are the only allowed types for 'name'");
        let kind26 = Some(
            "Invalid parameter type. AppEntity and AppEnum are the only allowed types for name",
        );
        let missing = Some("Parameter named nope not found in Greet");
        for (phrase, current, xcode26) in [
            ("Saluer dans ${applicationName}", None, None),
            ("${applicationName} ${applicationName}", None, None),
            ("Saluer", app, app26),
            ("${ applicationName }", app, app26),
            ("${hue} ${thing}", app, app26),
            ("${applicationName} ${hue}", None, None),
            ("${applicationName} ${thing}", None, None),
            ("${applicationName} ${name}", kind, kind26),
            ("${applicationName} ${nope}", missing, missing),
            ("${applicationName} ${hue} ${hue}", multiple, multiple26),
            ("${applicationName} ${nope} ${name}", multiple, multiple26),
            ("${applicationName} ${", None, None),
            ("${applicationName} ${hue", None, None),
            ("${applicationName} ${}", None, None),
            ("${applicationName} ${${hue}}", None, None),
            ("${applicationName} ${hue-x} ${hue x} ${hue.x}", None, None),
            ("$applicationName ${applicationName}", None, None),
        ] {
            for (expected, xcode26) in [(current, false), (xcode26, true)] {
                let actual =
                    phrase_error(phrase, "Greet", &action, false, &Messages::new(xcode26)).unwrap();
                assert_eq!(actual.as_deref(), expected, "{phrase}");
            }
        }
        assert_eq!(
            phrase_error(
                "${applicationName} ${hues}",
                "Greet",
                &action,
                false,
                &Messages::new(false)
            )
            .unwrap()
            .as_deref(),
            Some("'AppEntity' and 'AppEnum' are the only allowed types for 'hues'")
        );
        let messages = Messages::new(false);
        assert_eq!(
            phrase_error("Saluer", "Greet", &action, true, &messages).unwrap(),
            None
        );
        assert!(
            phrase_error(
                "${applicationName} ${hue\u{301}}",
                "Greet",
                &action,
                false,
                &messages
            )
            .is_err()
        );
    }

    #[test]
    fn strings_tables_parse_as_apples_validator_parses_them() {
        // Each table and the entries Xcode's validator read from it, or None where it reported
        // the file malformed.
        let pair = |k: &str, v: &str| (k.to_string(), v.to_string());
        for (text, expected) in [
            ("\"a\" = \"b\";\n", Some(vec![pair("a", "b")])),
            ("a = b;", Some(vec![pair("a", "b")])),
            ("'a' = 'b';", Some(vec![pair("a", "b")])),
            ("\"a\";", Some(vec![pair("a", "a")])),
            ("/* c */\n// d\n\"a\" = \"b\";", Some(vec![pair("a", "b")])),
            ("\"a\" = \"b\"; /* open", Some(vec![pair("a", "b")])),
            (
                "\"a\" = \"b\";\n}\n\"c\" = \"d\";",
                Some(vec![pair("a", "b")]),
            ),
            ("\"a\" = \"b\";;", Some(vec![pair("a", "b")])),
            (
                "{ \"a\" = \"b\"; \"c\"; }",
                Some(vec![pair("a", "b"), pair("c", "c")]),
            ),
            ("/* c */ { a = b; } // d", Some(vec![pair("a", "b")])),
            (
                "\"O\\U0065\\145\\t\" = \"x\";",
                Some(vec![pair("Oee\t", "x")]),
            ),
            ("Ot$/:.-_9 = x;", Some(vec![pair("Ot$/:.-_9", "x")])),
            ("/* nothing */", Some(vec![])),
            ("{ }", Some(vec![])),
            ("\"a\" = \"b\"", None),
            ("\"a\" = ;", None),
            ("\"a\" = (\"b\");", None),
            ("\"a\" = <00>;", None),
            ("\"a\" = { b = c; };", None),
            ("\"a\" = \"b\";\n\"c\" = ;", None),
            ("Ot+her = x;", None),
            ("}\n\"a\" = \"b\";", None),
            ("{\n\"a\" = \"b\";", None),
            ("{ a = b; }\nc = d;", None),
            ("{ a = b }", None),
            (";", None),
            ("\"abc\"", None),
        ] {
            assert_eq!(Strings::new(text).table(), expected, "{text}");
        }
        let lines = |text: &str| -> Vec<(String, Vec<usize>)> {
            table(text.as_bytes())
                .unwrap()
                .into_iter()
                .map(|entry| (entry.key, entry.lines))
                .collect()
        };
        // Lines are every line whose raw text contains the key, CR and LF each ending one.
        assert_eq!(
            lines("/* Other */\n\"Other\" = \"y\";\r\n\"Oth\" = \"x\";"),
            [("Other".into(), vec![1, 2]), ("Oth".into(), vec![1, 2, 4])]
        );
        assert_eq!(
            lines("\"Oth\\U0065r\" = \"y\";"),
            [("Other".into(), vec![])]
        );
        assert!(table(b"").is_err());
        assert!(
            table(
                "\"a\" = \"b\";"
                    .encode_utf16()
                    .flat_map(u16::to_le_bytes)
                    .collect::<Vec<_>>()
                    .as_slice()
            )
            .is_err()
        );
        assert!(table(b"\xef\xbb\xbf\"a\" = \"b\";").is_ok());
    }
}
