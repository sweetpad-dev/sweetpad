//! SSUv1 shortcut models. Native captures verify the decoded phrase content.

use flatbuffers::{FlatBufferBuilder, TableFinishedWIPOffset, WIPOffset};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fmt::Write as _;
use std::path::Path;

type Table = WIPOffset<TableFinishedWIPOffset>;

#[derive(Clone, Deserialize)]
pub(super) struct Expansions {
    pub prefixes: Vec<String>,
    pub negatives: Vec<String>,
}

impl Expansions {
    pub fn english() -> Result<Self, String> {
        Ok(Self {
            prefixes: vec![String::new(), "hey Siri ".into(), "Siri ".into()],
            negatives: serde_json::from_str(include_str!(
                "../../../fixtures/appintents/nlu-negatives.json"
            ))
            .map_err(|e| e.to_string())?,
        })
    }
}

#[derive(Serialize)]
pub(super) struct Intent {
    pub identifier: String,
    pub title: String,
    utterances: Vec<String>,
    /// The phrases as `root.ssu.yaml` gives them, with the prefix, app and parameter type left
    /// as variables.
    pub templates: Vec<String>,
    /// Each parameter type a trained phrase names, with the first title it says for it. Xcode
    /// keeps these in a dictionary, so their order varies from run to run.
    values: Vec<(String, String)>,
}

#[derive(Serialize)]
pub(super) struct LanguageModel {
    pub locale: String,
    pub intents: Vec<Intent>,
    negatives: Vec<String>,
    pub negative_templates: Vec<String>,
    /// The names `+applicationName` says: the app's name, then the `INAlternativeAppNames` when
    /// the locale keeps the base name.
    pub apps: Vec<String>,
    /// Each entity or enum parameter type of a shortcut's action, with its titles.
    pub parameters: Vec<(String, Vec<String>)>,
}

impl LanguageModel {
    /// `titles` translates the entity and enum titles a parameterized phrase expands into, as
    /// the locale's `Localizable.strings` does for Xcode. Like Xcode, the phrases are trained
    /// from their templates, and the app name and titles are templates too.
    pub fn new(
        locale: &str,
        apps: &[String],
        metadata: &Value,
        titles: &std::collections::BTreeMap<String, String>,
        expansions: &Expansions,
        xcode26: bool,
    ) -> Result<Self, String> {
        let parameters = parameters(metadata, titles, xcode26);
        let mut variables = std::collections::BTreeMap::new();
        variables.insert("+applicationName".to_owned(), synonyms(apps));
        variables.insert("+prefix".to_owned(), Some(prefixes(&expansions.prefixes)?));
        for (kind, said) in &parameters {
            variables.insert(kind.clone(), synonyms(said));
        }
        let say = |template: &str| {
            super::ssu::Template::parse(template)
                .and_then(|t| t.expand(&|name| variables.get(name).cloned().flatten()))
                .map_err(|e| format!("Could not archive SSU artifacts: '{template}': {e}"))
        };
        let mut intents = Vec::new();
        for (index, shortcut) in metadata["autoShortcuts"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
        {
            let action = shortcut["actionIdentifier"]
                .as_str()
                .ok_or("shortcut has no action identifier")?;
            let (kinds, _) =
                super::metadata::phrase_parameters(&metadata["actions"][action], metadata);
            let (mut utterances, mut templates) = (Vec::new(), Vec::new());
            let mut values: Vec<(String, String)> = Vec::new();
            for key in shortcut["phraseTemplates"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|p| p["key"].as_str())
            {
                let mut template = key.to_owned();
                // A phrase names at most one entity or enum parameter, as its type.
                if let Some(name) = parameter(key) {
                    let kind = kinds.get(name).and_then(Value::as_str).ok_or_else(|| {
                        format!("shortcut phrase '{key}' names no entity or enum parameter of '{action}'")
                    })?;
                    let first = parameters
                        .iter()
                        .find(|(k, _)| k == kind)
                        .and_then(|(_, said)| said.first());
                    if let Some(first) = first
                        && !values.iter().any(|(k, _)| k == kind)
                    {
                        values.push((kind.to_owned(), first.clone()));
                    }
                    template = template.replace(&format!("${{{name}}}"), &format!("${{{kind}}}"));
                }
                let template = format!("{{${{+prefix}} }}{}", variables_of(&template));
                utterances.extend(say(&template)?);
                templates.push(template);
            }
            intents.push(Intent {
                identifier: format!("{action}_{index}"),
                title: metadata["actions"][action]["title"]["key"]
                    .as_str()
                    .or_else(|| shortcut["shortTitle"]["key"].as_str())
                    .unwrap_or(action)
                    .into(),
                utterances,
                templates,
                values,
            });
        }
        // The app's own negative phrases, then the built-in ones, which come with their prefixes.
        let negative_templates: Vec<String> = metadata["negativePhrases"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| p["phrase"]["key"].as_str())
            .map(|p| format!("{{${{+prefix}} }}{}", variables_of(p)))
            .chain(["{${+prefix} }${+standardAppShortcutNegatives}".to_owned()])
            .collect();
        let mut negatives = Vec::new();
        for template in &negative_templates[..negative_templates.len() - 1] {
            negatives.extend(say(template)?);
        }
        for negative in &expansions.negatives {
            negatives.extend(say(&variables_of(negative))?);
        }
        Ok(Self {
            locale: locale.into(),
            intents,
            negatives,
            negative_templates,
            apps: apps.to_vec(),
            parameters,
        })
    }
}

/// A variable's values: each is a template itself, read without its surrounding spaces. Xcode
/// skips a value it can't read, except the first, which leaves the variable unresolved.
fn synonyms(values: &[String]) -> Option<Vec<String>> {
    // A variable without values is unresolved too.
    values.first()?;
    let mut said = Vec::new();
    for (index, value) in values.iter().enumerate() {
        let trimmed = value.trim_matches(|c: char| {
            c == '\t'
                || c == '\u{200b}'
                || matches!(
                    u32::from(c),
                    0x20 | 0xA0 | 0x1680 | 0x2000..=0x200A | 0x202F | 0x205F | 0x3000
                )
        });
        match super::ssu::Template::parse(trimmed).and_then(|t| t.expand(&|_| None)) {
            Ok(phrases) => said.extend(phrases),
            Err(e) => {
                eprintln!("warning: unresolvable because: {e} ('{value}')");
                if index == 0 {
                    return None;
                }
            }
        }
    }
    Some(said)
}

/// The `+prefix` values: the exported prefixes are the optional `{${+prefix} }` spelled out,
/// none first, then each value with its space.
fn prefixes(spelled: &[String]) -> Result<Vec<String>, String> {
    match spelled.split_first() {
        Some((none, rest)) if none.is_empty() => rest
            .iter()
            .map(|p| {
                p.strip_suffix(' ')
                    .map(str::to_owned)
                    .ok_or_else(|| format!("unexpected App Shortcuts prefix '{p}'"))
            })
            .collect(),
        _ => Err("App Shortcuts prefixes must start with the empty prefix".into()),
    }
}

/// A phrase with the app as the `+applicationName` variable.
fn variables_of(phrase: &str) -> String {
    phrase.replace("${applicationName}", "${+applicationName}")
}

/// Each entity or enum parameter type of every shortcut's action, whether or not a phrase names
/// it, with its titles in the locale.
fn parameters(
    metadata: &Value,
    titles: &std::collections::BTreeMap<String, String>,
    xcode26: bool,
) -> Vec<(String, Vec<String>)> {
    let mut parameters: Vec<(String, Vec<String>)> = Vec::new();
    for shortcut in metadata["autoShortcuts"].as_array().into_iter().flatten() {
        let action = &metadata["actions"][shortcut["actionIdentifier"].as_str().unwrap_or("")];
        let (kinds, names) = super::metadata::phrase_parameters(action, metadata);
        for kind in kinds.values().filter_map(Value::as_str) {
            if parameters.iter().any(|(k, _)| k == kind) {
                continue;
            }
            let said = names[kind]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(|title| titles.get(title).map_or(title, String::as_str).to_owned())
                // Xcode 27 leaves out an empty title.
                .filter(|title| xcode26 || !title.is_empty())
                .collect();
            parameters.push((kind.to_owned(), said));
        }
    }
    parameters
}

/// The parameter a phrase names as `${name}`, other than the app.
fn parameter(phrase: &str) -> Option<&str> {
    phrase
        .split("${")
        .skip(1)
        .filter_map(|rest| rest.split_once('}').map(|(name, _)| name))
        .find(|name| *name != "applicationName")
}

pub(super) fn write(
    directory: &Path,
    bundle: &str,
    language: &LanguageModel,
) -> Result<(), String> {
    let (model, fingerprint) = model(bundle, language)?;
    let mut frame = b"bvx-".to_vec();
    frame.extend(
        u32::try_from(model.len())
            .map_err(|e| e.to_string())?
            .to_le_bytes(),
    );
    frame.extend(model);
    frame.extend(b"bvx$");
    std::fs::create_dir_all(directory).map_err(|e| e.to_string())?;
    for entry in std::fs::read_dir(directory).map_err(|e| e.to_string())? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.extension().is_some_and(|e| e == "version")
            && path.file_stem().is_none_or(|s| s != fingerprint.as_str())
        {
            std::fs::remove_file(path).map_err(|e| e.to_string())?;
        }
    }
    write_if_changed(&directory.join("nlu.lzfse"), &frame)?;
    write_if_changed(&directory.join(format!("{fingerprint}.version")), &[0])
}

pub(super) fn write_if_changed(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if std::fs::read(path).is_ok_and(|previous| previous == bytes) {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(path, bytes).map_err(|e| format!("{}: {e}", path.display()))
}

fn utterance(builder: &mut FlatBufferBuilder<'_>, text: &str) -> Table {
    let text = builder.create_string(text);
    let start = builder.start_table();
    builder.push_slot_always(4, text);
    let payload = builder.end_table(start);
    let start = builder.start_table();
    builder.push_slot(4, true, false);
    builder.push_slot_always(6, payload);
    builder.end_table(start)
}

fn model(bundle: &str, language: &LanguageModel) -> Result<(Vec<u8>, String), String> {
    // This is a producer fingerprint, not a schema identifier. It must change
    // when phrases change, and must agree with the adjacent .version filename.
    let content = serde_json::to_vec(&(bundle, language)).map_err(|e| e.to_string())?;
    let mut fingerprint = String::with_capacity(32);
    for byte in &sweetpad_lib::xcode_hash::sha256(&content)[..16] {
        let _ = write!(fingerprint, "{byte:02x}");
    }
    let mut builder = FlatBufferBuilder::new();
    let mut intents = Vec::new();
    for intent in &language.intents {
        let utterances = intent
            .utterances
            .iter()
            .map(|p| utterance(&mut builder, p))
            .collect::<Vec<_>>();
        let utterances = builder.create_vector(&utterances);
        let values = intent
            .values
            .iter()
            .map(|(kind, title)| {
                let kind = builder.create_string(kind);
                let title = builder.create_string(title);
                let start = builder.start_table();
                builder.push_slot_always(4, kind);
                builder.push_slot_always(6, title);
                builder.end_table(start)
            })
            .collect::<Vec<_>>();
        let values = builder.create_vector(&values);
        let id = builder.create_string(&intent.identifier);
        let start = builder.start_table();
        builder.push_slot_always(4, id);
        builder.push_slot_always(6, values);
        builder.push_slot_always(8, utterances);
        intents.push(builder.end_table(start));
    }
    let negatives = language
        .negatives
        .iter()
        .map(|p| utterance(&mut builder, p))
        .collect::<Vec<_>>();
    let negatives = builder.create_vector(&negatives);
    let intents = builder.create_vector(&intents);
    let bundle = builder.create_string(bundle);
    let start = builder.start_table();
    builder.push_slot_always(4, bundle);
    builder.push_slot_always(6, intents);
    builder.push_slot_always(8, negatives);
    let application = builder.end_table(start);
    let applications = builder.create_vector(&[application]);
    let start = builder.start_table();
    builder.push_slot_always(6, applications);
    let group = builder.end_table(start);
    let groups = builder.create_vector(&[group]);
    let locale = builder.create_string(&language.locale);
    let fingerprint_string = builder.create_string(&fingerprint);
    let empty = builder.create_string("");
    let version = builder.create_string("1.0");
    let start = builder.start_table();
    builder.push_slot_always(4, fingerprint_string);
    builder.push_slot_always(8, empty);
    builder.push_slot_always(10, version);
    let version = builder.end_table(start);
    let start = builder.start_table();
    builder.push_slot(4, 1_u16, 0);
    builder.push_slot_always(6, version);
    builder.push_slot_always(8, locale);
    builder.push_slot_always(10, groups);
    let root = builder.end_table(start);
    builder.finish(root, None);
    Ok((builder.finished_data().to_vec(), fingerprint))
}

/// What a shortcut model holds: its locale and app, each intent's phrases and parameter
/// values, and the negative examples, all sorted.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Content {
    pub locale: String,
    pub bundle: String,
    pub intents: std::collections::BTreeMap<String, Vec<String>>,
    pub values: std::collections::BTreeMap<String, Vec<(String, String)>>,
    pub negatives: Vec<String>,
}

/// Read a model as Xcode's training processor writes it (`nlu.lzfse`):
/// LZFSE around an SSUv1 FlatBuffer.
pub(crate) fn read(packed: &[u8]) -> Result<Content, String> {
    let mut data = Vec::new();
    lzfse_rust::decode_bytes(packed, &mut data)
        .map_err(|e| format!("invalid shortcut model: {e}"))?;
    content(&data)
}

/// The content of an SSUv1 FlatBuffer, checking every offset.
pub(crate) fn content(data: &[u8]) -> Result<Content, String> {
    let bad = || "invalid shortcut model offset".to_string();
    let u32_at = |at: usize| -> Result<usize, String> {
        let bytes = data.get(at..at + 4).ok_or_else(bad)?;
        Ok(u32::from_le_bytes(bytes.try_into().unwrap()) as usize)
    };
    let u16_at = |at: usize| -> Result<usize, String> {
        let bytes = data.get(at..at + 2).ok_or_else(bad)?;
        Ok(usize::from(u16::from_le_bytes(bytes.try_into().unwrap())))
    };
    // Where field `index` of the table at `at` is, if it's set.
    let field = |at: usize, index: usize| -> Result<Option<usize>, String> {
        // A table starts with a signed offset back to its vtable.
        let bytes = data.get(at..at + 4).ok_or_else(bad)?;
        let back = i64::from(i32::from_le_bytes(bytes.try_into().unwrap()));
        let at_signed = i64::try_from(at).map_err(|_| bad())?;
        let table = usize::try_from(at_signed - back).map_err(|_| bad())?;
        if 4 + index * 2 >= u16_at(table)? {
            return Ok(None);
        }
        let offset = u16_at(table + 4 + index * 2)?;
        Ok((offset != 0).then_some(at + offset))
    };
    let reference = |at: usize, index: usize| -> Result<usize, String> {
        let p = field(at, index)?.ok_or_else(bad)?;
        Ok(p + u32_at(p)?)
    };
    let vector = |at: usize| -> Result<Vec<usize>, String> {
        let count = u32_at(at)?;
        if at + 4 + 4 * count > data.len() {
            return Err("invalid shortcut model vector".into());
        }
        (0..count)
            .map(|i| {
                let p = at + 4 + 4 * i;
                Ok(p + u32_at(p)?)
            })
            .collect()
    };
    let string = |at: usize| -> Result<String, String> {
        let count = u32_at(at)?;
        let bytes = data
            .get(at + 4..at + 4 + count)
            .ok_or("invalid shortcut model string")?;
        String::from_utf8(bytes.to_vec()).map_err(|_| "invalid shortcut model string".into())
    };
    let phrases = |at: usize| -> Result<Vec<String>, String> {
        let mut phrases = vector(at)?
            .into_iter()
            .map(|t| string(reference(reference(t, 1)?, 0)?))
            .collect::<Result<Vec<_>, _>>()?;
        phrases.sort();
        Ok(phrases)
    };
    let root = u32_at(0)?;
    if u16_at(field(root, 0)?.ok_or_else(bad)?)? != 1 {
        return Err("unsupported shortcut model schema".into());
    }
    let [group] = vector(reference(root, 3)?)?[..] else {
        return Err("a shortcut model must have one group".into());
    };
    let [app] = vector(reference(group, 1)?)?[..] else {
        return Err("a shortcut model must have one app".into());
    };
    let mut intents = std::collections::BTreeMap::new();
    let mut values = std::collections::BTreeMap::new();
    for intent in vector(reference(app, 1)?)? {
        let name = string(reference(intent, 0)?)?;
        let mut pairs = vector(reference(intent, 1)?)?
            .into_iter()
            .map(|t| Ok((string(reference(t, 0)?)?, string(reference(t, 1)?)?)))
            .collect::<Result<Vec<_>, String>>()?;
        pairs.sort();
        if !pairs.is_empty() {
            values.insert(name.clone(), pairs);
        }
        if intents
            .insert(name, phrases(reference(intent, 2)?)?)
            .is_some()
        {
            return Err("duplicate shortcut model intent".into());
        }
    }
    Ok(Content {
        locale: string(reference(root, 2)?)?,
        bundle: string(reference(app, 0)?)?,
        intents,
        values,
        negatives: phrases(reference(app, 2)?)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn variable_values_are_read_as_xcode_reads_them() {
        let values =
            |titles: &[&str]| synonyms(&titles.iter().map(|t| (*t).to_owned()).collect::<Vec<_>>());
        // As Xcode 27 trained each list of enum case titles.
        assert_eq!(
            values(&[
                " lead",
                "trail\u{3000}",
                "\u{200b}zw",
                "\tt\n",
                "A|B",
                "C{D}"
            ])
            .unwrap(),
            ["lead", "trail", "zw", "t\n", "A", "B", "C", "CD"]
        );
        // A value it can't read is skipped, unless it comes first.
        assert_eq!(values(&["ok", "E$F", "|x", " "]).unwrap(), ["ok"]);
        assert_eq!(values(&["E$F", "ok"]), None);
        assert_eq!(values(&[]), None);
        // Xcode 27 leaves out an empty title before reading the rest; Xcode 26 reads it.
        let metadata: Value = serde_json::from_str(include_str!(
            "../../../fixtures/appintents/DefaultsProbe.actionsdata"
        ))
        .unwrap();
        let mut metadata = metadata;
        metadata["autoShortcuts"] =
            serde_json::json!([{"actionIdentifier": "RawValuesIntent", "phraseTemplates": []}]);
        let titles = |metadata: &Value, xcode26| {
            let found = parameters(metadata, &std::collections::BTreeMap::new(), xcode26);
            found.first().map(|(_, titles)| titles.len())
        };
        assert!(titles(&metadata, false).is_some_and(|n| n > 0));
        for case in metadata["enums"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .flat_map(|e| e["cases"].as_array_mut().unwrap().iter_mut())
        {
            case["displayRepresentation"]["title"]["key"] = Value::String(String::new());
        }
        assert_eq!(titles(&metadata, false), Some(0));
        assert!(titles(&metadata, true).is_some_and(|n| n > 0));
    }

    #[test]
    fn shortcut_language_model_matches_xcodes_phrases_and_negative_examples() {
        let metadata: Value = serde_json::from_str(include_str!(
            "../../../fixtures/appintents/extract.actionsdata"
        ))
        .unwrap();
        let language = LanguageModel::new(
            "en",
            &["DataApp".into()],
            &metadata,
            &std::collections::BTreeMap::new(),
            &Expansions::english().unwrap(),
            false,
        )
        .unwrap();
        let (actual, _) = model("dev.sweetpad.DataApp", &language).unwrap();
        let expected = include_bytes!("../../../fixtures/appintents/DataApp.nlu");
        assert_eq!(content(&actual).unwrap(), content(expected).unwrap());
        // Each entity and enum title in turn for a phrase that names that parameter.
        let metadata: Value = serde_json::from_str(include_str!(
            "../../../fixtures/appintents/ShortcutsProbe.actionsdata"
        ))
        .unwrap();
        let language = LanguageModel::new(
            "en",
            &["ShortcutsProbe".into()],
            &metadata,
            &std::collections::BTreeMap::new(),
            &Expansions::english().unwrap(),
            false,
        )
        .unwrap();
        let (actual, _) = model("dev.sweetpad.ShortcutsProbe", &language).unwrap();
        // As the training processor writes it, compressed.
        let expected = include_bytes!("../../../fixtures/appintents/ShortcutsProbe.nlu");
        assert_eq!(content(&actual).unwrap(), read(expected).unwrap());
        // The app's negative phrases ahead of the built-in ones.
        let metadata: Value = serde_json::from_str(include_str!(
            "../../../fixtures/appintents/ShortcutOptionsProbe.actionsdata"
        ))
        .unwrap();
        let language = LanguageModel::new(
            "en",
            &["ShortcutOptionsProbe".into()],
            &metadata,
            &std::collections::BTreeMap::new(),
            &Expansions::english().unwrap(),
            false,
        )
        .unwrap();
        let (actual, _) = model("dev.sweetpad.ShortcutOptionsProbe", &language).unwrap();
        let expected = include_bytes!("../../../fixtures/appintents/ShortcutOptionsProbe.nlu");
        assert_eq!(content(&actual).unwrap(), read(expected).unwrap());
    }
}
