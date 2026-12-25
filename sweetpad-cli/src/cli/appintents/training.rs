//! Swift Build trains localized shortcut phrases after metadata extraction.

use super::nlu::{self, Expansions, LanguageModel};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Default)]
struct Args {
    product: PathBuf,
    plist: PathBuf,
    bundle: String,
    temporary: Option<PathBuf>,
    extracted: Option<PathBuf>,
    archive: bool,
}

#[must_use]
pub fn main(args: &[String]) -> ExitCode {
    match parse_and_run(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: appintentsnltrainingprocessor: {error}");
            ExitCode::FAILURE
        }
    }
}

fn parse_and_run(args: &[String]) -> Result<(), String> {
    let mut out = Args::default();
    let mut args = args.iter();
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--archive-ssu-assets" => out.archive = true,
            "--deployment-postprocessing" => {}
            "--product-path" => out.product = super::value(flag, &mut args)?.into(),
            "--infoplist-path" => out.plist = super::value(flag, &mut args)?.into(),
            "--bundle-id" => out.bundle.clone_from(super::value(flag, &mut args)?),
            "--temp-dir-path" => out.temporary = Some(super::value(flag, &mut args)?.into()),
            "--extracted-metadata-path" => {
                out.extracted = Some(super::value(flag, &mut args)?.into());
            }
            // Xcode passes the product's Info.plist as the source file, and the processor
            // reads neither: its output is the same for a missing one.
            "--metadata-file-list" | "--source-file" => {
                super::value(flag, &mut args)?;
            }
            _ => {
                return Err(format!(
                    "unsupported language-model processor option '{flag}'"
                ));
            }
        }
    }
    if out.product.as_os_str().is_empty() || out.plist.as_os_str().is_empty() {
        return Err("expected --product-path and --infoplist-path".into());
    }
    let resources = super::super::swbuild::darwin_sdk_bundle().join("appintents-phrases.json");
    train(&out, &resources)
}

#[cfg(test)]
pub(super) fn run(product: &Path, plist: &Path, bundle: &str) -> Result<(), String> {
    train(
        &Args {
            product: product.into(),
            plist: plist.into(),
            bundle: bundle.into(),
            archive: true,
            ..Args::default()
        },
        &product.join("unused-sdk-phrases.json"),
    )
}

#[derive(Deserialize)]
struct Resources {
    version: u32,
    locales: BTreeMap<String, Expansions>,
}

fn train(args: &Args, resources: &Path) -> Result<(), String> {
    let output = args
        .extracted
        .clone()
        .unwrap_or_else(|| args.product.join("Metadata.appintents"));
    let temporary = args.temporary.clone().unwrap_or_else(|| output.clone());
    let registration = output.join("extract.actionsdata");
    let metadata: Value = if registration.is_file() {
        serde_json::from_slice(&std::fs::read(&registration).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?
    } else {
        Value::Null
    };
    // Xcode 27's training processor leaves out empty titles; Xcode 26's reads them.
    let version = output.join("version.json");
    let xcode26 = match std::fs::read(&version) {
        Ok(data) => super::built_by_xcode26(&version, &data)?,
        Err(_) => false,
    };
    let info = info_plist(&args.plist)?;
    let value = |name: &str| crate::cli::property_list::string(&info, name);
    let bundle = if args.bundle.is_empty() {
        value("CFBundleIdentifier").unwrap_or("")
    } else {
        &args.bundle
    };
    let mut locales = Vec::new();
    for entry in std::fs::read_dir(&args.product).map_err(|e| e.to_string())? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.is_dir() && path.extension().is_some_and(|e| e == "lproj") {
            let name = path
                .file_stem()
                .and_then(|n| n.to_str())
                .ok_or("invalid localization name")?;
            if name != "Base" {
                locales.push(name.to_string());
            }
        }
    }
    locales.sort();
    let localized = !locales.is_empty();
    if !localized {
        locales.push("en".into());
    }
    let mut languages = Vec::new();
    if metadata["autoShortcuts"]
        .as_array()
        .is_some_and(|s| !s.is_empty())
    {
        let app = value("CFBundleDisplayName")
            .or_else(|| value("CFBundleName"))
            .ok_or("App Shortcuts require CFBundleDisplayName or CFBundleName in Info.plist")?;
        if bundle.is_empty() {
            return Err("App Shortcuts require a bundle identifier".into());
        }
        let alternatives = alternative_app_names(&info)?;
        let resources: Option<Resources> = if resources.is_file() {
            let parsed: Resources =
                serde_json::from_slice(&std::fs::read(resources).map_err(|e| e.to_string())?)
                    .map_err(|e| e.to_string())?;
            if parsed.version != 1 {
                return Err("unsupported App Shortcuts resource export version".into());
            }
            Some(parsed)
        } else {
            None
        };
        for locale in &locales {
            let folder = args.product.join(format!("{locale}.lproj"));
            let apps = app_names(&folder, app, &alternatives)?;
            let table = folder.join("AppShortcuts.strings");
            if std::fs::metadata(&table).is_ok_and(|m| m.len() == 0) {
                return Err("Malformed AppShortcuts.strings file".into());
            }
            let translations = strings(&table)?;
            let mut translated = metadata.clone();
            localize(&mut translated, &translations);
            let expansions = if let Some(resources) = &resources {
                resources.locales.get(locale).cloned().ok_or_else(|| format!("no App Shortcuts expansions exported for locale '{locale}'; export the SDK again on a Mac with 'sweetpad sdk export'"))?
            } else if locale == "en" {
                Expansions::english()?
            } else {
                return Err("localized App Shortcuts require appintents-phrases.json in the Darwin SDK; import the SDK from a 'sweetpad sdk export' made on a Mac".into());
            };
            let titles = strings(&folder.join("Localizable.strings"))?;
            languages.push(LanguageModel::new(
                locale,
                &apps,
                &translated,
                &titles,
                &expansions,
                xcode26,
            )?);
        }
    }
    write_outputs(args, &output, &temporary, bundle, &languages, localized)
}

fn write_outputs(
    args: &Args,
    output: &Path,
    temporary: &Path,
    bundle: &str,
    languages: &[LanguageModel],
    localized: bool,
) -> Result<(), String> {
    // Remove only this processor's outputs, including locales removed from the
    // project and the previous module-level layout. Do this after validation.
    for entry in std::fs::read_dir(&args.product).map_err(|e| e.to_string())? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.extension().is_some_and(|e| e == "lproj") {
            let model = path.join("nlu.appintents");
            if model.is_dir()
                && !languages
                    .iter()
                    .any(|l| path.file_stem().is_some_and(|s| s == l.locale.as_str()))
            {
                std::fs::remove_dir_all(model).map_err(|e| e.to_string())?;
            }
        }
    }
    let module = output.join("nlu");
    if module.is_dir() && (localized || languages.is_empty()) {
        std::fs::remove_dir_all(&module).map_err(|e| e.to_string())?;
    }
    for language in languages {
        let directory = if localized {
            args.product
                .join(format!("{}.lproj/nlu.appintents", language.locale))
        } else {
            module.clone()
        };
        nlu::write(&directory, bundle, language)?;
    }
    let yaml = super::ssu::document(bundle, languages);
    nlu::write_if_changed(&temporary.join("root.ssu.yaml"), yaml.as_bytes())?;
    let archived = output.join("root.ssu.yaml");
    if args.archive && !languages.is_empty() {
        nlu::write_if_changed(&archived, yaml.as_bytes())?;
    } else if archived.is_file() && archived != temporary.join("root.ssu.yaml") {
        std::fs::remove_file(archived).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Each shortcut's phrases in the locale. Once the locale's `AppShortcuts.strings` translates
/// any phrase of a shortcut, Xcode trains only that shortcut's translated phrases; a shortcut
/// with none translated keeps its own. Entity and enum titles come from `Localizable.strings`.
fn localize(metadata: &mut Value, strings: &BTreeMap<String, String>) {
    // Each shortcut's phrases, and the negative phrases as one group: when any of a group has a
    // translation, only the translated ones are trained. Xcode's validator, not training, is
    // what rejects a translation that drops `${applicationName}`.
    let translate = |phrases: &mut Vec<Value>, key: fn(&mut Value) -> &mut Value| {
        let translated: Vec<Value> = phrases
            .iter()
            .filter_map(|phrase| {
                let mut phrase = phrase.clone();
                let translation = strings.get(key(&mut phrase).as_str()?)?;
                *key(&mut phrase) = Value::String(translation.clone());
                Some(phrase)
            })
            .collect();
        if !translated.is_empty() {
            *phrases = translated;
        }
    };
    for shortcut in metadata["autoShortcuts"]
        .as_array_mut()
        .into_iter()
        .flatten()
    {
        if let Some(phrases) = shortcut["phraseTemplates"].as_array_mut() {
            translate(phrases, |p| &mut p["key"]);
        }
    }
    if let Some(negatives) = metadata["negativePhrases"].as_array_mut() {
        translate(negatives, |p| &mut p["phrase"]["key"]);
    }
}

/// The names a locale trains `${applicationName}` with. Xcode trains a locale that translates
/// the app's name with that name alone, and a locale that keeps the base name with the base
/// `INAlternativeAppNames` after it.
fn app_names(folder: &Path, app: &str, alternatives: &[String]) -> Result<Vec<String>, String> {
    let info_strings = folder.join("InfoPlist.strings");
    if translates_alternative_names(&info_strings)? {
        // Xcode's training processor fails the build here, naming the wrong file.
        return Err("Malformed AppShortcuts.strings file".into());
    }
    let info = strings(&info_strings)?;
    Ok(
        match info
            .get("CFBundleDisplayName")
            .or_else(|| info.get("CFBundleName"))
        {
            Some(translated) => vec![translated.clone()],
            None => std::iter::once(app.to_owned())
                .chain(alternatives.iter().cloned())
                .collect(),
        },
    )
}

/// The product's `Info.plist`, XML or binary; empty when the product has none.
fn info_plist(path: &Path) -> Result<crate::cli::property_list::Plist, String> {
    use crate::cli::property_list::{self, Plist};
    if !path.is_file() {
        return Ok(Plist::Dict(Vec::new()));
    }
    let data = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    property_list::read_info(&data).map_err(|e| format!("{}: {e}", path.display()))
}

/// The base `Info.plist`'s `INAlternativeAppNames`, in order. Xcode trains each App Shortcut
/// phrase with every one of them after the app's name, repeats included.
fn alternative_app_names(info: &crate::cli::property_list::Plist) -> Result<Vec<String>, String> {
    use crate::cli::property_list::{self, Plist};
    match property_list::get(info, "INAlternativeAppNames") {
        None => Ok(Vec::new()),
        Some(Plist::Array(entries)) => entries
            .iter()
            .map(|entry| {
                property_list::string(entry, "INAlternativeAppName")
                    .map(str::to_owned)
                    .ok_or_else(|| {
                        "every INAlternativeAppNames entry in Info.plist needs an INAlternativeAppName string".to_owned()
                    })
            })
            .collect(),
        Some(_) => Err("INAlternativeAppNames in Info.plist must be an array".into()),
    }
}

/// Whether a locale's `InfoPlist.strings` translates `INAlternativeAppNames`. A text string
/// table can't hold the array, and `strings` rejects one, so only a compiled table can.
fn translates_alternative_names(path: &Path) -> Result<bool, String> {
    use crate::cli::property_list;
    if !path.is_file() {
        return Ok(false);
    }
    let data = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if !(data.starts_with(b"bplist00") || data.starts_with(b"<?xml")) {
        return Ok(false);
    }
    let table = property_list::read_info(&data).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(property_list::get(&table, "INAlternativeAppNames").is_some())
}

pub(super) fn strings(path: &Path) -> Result<BTreeMap<String, String>, String> {
    if !path.is_file() {
        return Ok(BTreeMap::new());
    }
    let data = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if data.starts_with(b"bplist00") || data.starts_with(b"<?xml") {
        return Ok(sweetpad_lib::derived_data::plist_strings(path)
            .into_iter()
            .collect());
    }
    let text = if data.starts_with(&[0xff, 0xfe]) || data.starts_with(&[0xfe, 0xff]) {
        if !data.len().is_multiple_of(2) {
            return Err(format!(
                "{}: incomplete UTF-16 string table",
                path.display()
            ));
        }
        let little = data[0] == 0xff;
        let units = data[2..]
            .chunks_exact(2)
            .map(|b| {
                if little {
                    u16::from_le_bytes([b[0], b[1]])
                } else {
                    u16::from_be_bytes([b[0], b[1]])
                }
            })
            .collect::<Vec<_>>();
        String::from_utf16(&units).map_err(|e| e.to_string())?
    } else {
        String::from_utf8(data).map_err(|e| e.to_string())?
    };
    let value = sweetpad_lib::pbxproj::parse(&format!("{{{text}}}"))
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let dict = value.as_dict().ok_or("strings table is not a dictionary")?;
    dict.iter()
        .map(|(k, v)| {
            v.as_str()
                .map(|v| (k.clone(), v.to_string()))
                .ok_or_else(|| format!("{}: non-string value for '{k}'", path.display()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::testdir::TempDir;
    use serde_json::json;

    #[test]
    fn a_shortcut_with_any_translated_phrase_trains_only_its_translations() {
        // As Xcode's training processor did for a French table translating one phrase of a
        // shortcut and one negative phrase.
        let mut metadata = json!({"autoShortcuts": [
            {"phraseTemplates": [{"key": "Plain in ${applicationName}"}, {"key": "Another in ${applicationName}"}]},
            {"phraseTemplates": [{"key": "Mix in ${applicationName}"}]},
        ], "negativePhrases": [{"phrase": {"key": "Do not open ${applicationName}"}}, {"phrase": {"key": "Never mind"}}]});
        let translations = BTreeMap::from([
            (
                "Plain in ${applicationName}".into(),
                "Simple dans ${applicationName}".into(),
            ),
            ("Never mind".into(), "Laisse tomber".into()),
        ]);
        localize(&mut metadata, &translations);
        assert_eq!(
            metadata["autoShortcuts"],
            json!([
                {"phraseTemplates": [{"key": "Simple dans ${applicationName}"}]},
                {"phraseTemplates": [{"key": "Mix in ${applicationName}"}]},
            ])
        );
        assert_eq!(
            metadata["negativePhrases"],
            json!([{"phrase": {"key": "Laisse tomber"}}])
        );
    }

    #[test]
    fn utf16_shortcut_translations_preserve_the_application_placeholder() {
        let dir = TempDir::new("shortcut-strings");
        let table = dir.join("AppShortcuts.strings");
        let text = "\"Greet in ${applicationName}\" = \"Saluer dans ${applicationName}\";";
        let mut data = vec![0xff, 0xfe];
        for unit in text.encode_utf16() {
            data.extend(unit.to_le_bytes());
        }
        std::fs::write(&table, data).unwrap();
        let mut metadata = json!({"autoShortcuts": [{"phraseTemplates": [{"key": "Greet in ${applicationName}"}]}]});
        localize(&mut metadata, &strings(&table).unwrap());
        assert_eq!(
            metadata["autoShortcuts"][0]["phraseTemplates"][0]["key"],
            "Saluer dans ${applicationName}"
        );
        // Training takes a translation without the app name as it is; the phrase validator is
        // what rejects it in a build.
        let mut bare = json!({"autoShortcuts": [{"phraseTemplates": [{"key": "Greet in ${applicationName}"}]}]});
        let translations =
            BTreeMap::from([("Greet in ${applicationName}".into(), "Saluer".into())]);
        localize(&mut bare, &translations);
        assert_eq!(
            bare["autoShortcuts"][0]["phraseTemplates"][0]["key"],
            "Saluer"
        );
    }

    #[test]
    fn localized_training_writes_its_declared_output_and_removes_obsolete_models() {
        let dir = TempDir::new("localized-shortcuts");
        let product = dir.join("App.app");
        let metadata = product.join("Metadata.appintents");
        std::fs::create_dir_all(&metadata).unwrap();
        let registration = metadata.join("extract.actionsdata");
        std::fs::write(
            &registration,
            include_bytes!("../../../fixtures/appintents/extract.actionsdata"),
        )
        .unwrap();
        let plist = product.join("Info.plist");
        std::fs::write(
            &plist,
            crate::cli::xml_plist::document(
                "<dict><key>CFBundleName</key><string>Probe</string></dict>",
            ),
        )
        .unwrap();
        let folder = product.join("fr.lproj");
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(
            folder.join("AppShortcuts.strings"),
            b"\"Greet in ${applicationName}\" = \"Saluer dans ${applicationName}\";",
        )
        .unwrap();
        let resources = dir.join("phrases.json");
        std::fs::write(
            &resources,
            serde_json::to_vec(
                &json!({"version": 1, "locales": {"fr": {"prefixes": [""], "negatives": []}}}),
            )
            .unwrap(),
        )
        .unwrap();
        let args = Args {
            product,
            plist,
            bundle: "dev.probe".into(),
            temporary: Some(dir.join("temp/ssu")),
            ..Args::default()
        };
        train(&args, &resources).unwrap();
        let model = folder.join("nlu.appintents/nlu.lzfse");
        let bytes = std::fs::read(&model).unwrap();
        assert!(
            bytes
                .windows(b"Saluer dans Probe".len())
                .any(|s| s == b"Saluer dans Probe")
        );
        assert!(dir.join("temp/ssu/root.ssu.yaml").is_file());
        assert!(!metadata.join("root.ssu.yaml").exists());
        std::fs::write(registration, br#"{"autoShortcuts":[]}"#).unwrap();
        train(&args, &resources).unwrap();
        assert!(!model.exists());
        assert!(dir.join("temp/ssu/root.ssu.yaml").is_file());
    }

    /// A `root.ssu.yaml` with each list of locales sorted, and its variables sorted by name:
    /// Xcode writes both in hash order, which changes from build to build.
    fn normalized_ssu(yaml: &str) -> String {
        let entry = |line: &str| {
            let trimmed = line.trim_start();
            trimmed
                .starts_with("- locale:")
                .then(|| line.len() - trimmed.len())
        };
        let lines: Vec<&str> = yaml.lines().collect();
        let mut out = Vec::new();
        let mut i = 0;
        while i < lines.len() {
            let Some(indent) = entry(lines[i]) else {
                out.push(lines[i]);
                i += 1;
                continue;
            };
            let mut entries = Vec::new();
            while i < lines.len() && entry(lines[i]) == Some(indent) {
                let mut lines_of_entry = vec![lines[i]];
                i += 1;
                while i < lines.len() && lines[i].len() - lines[i].trim_start().len() > indent {
                    lines_of_entry.push(lines[i]);
                    i += 1;
                }
                entries.push(lines_of_entry);
            }
            entries.sort();
            out.extend(entries.into_iter().flatten());
        }
        let Some(start) = out.iter().position(|line| *line == "variables:") else {
            return out.join("\n");
        };
        let mut variables: Vec<Vec<&str>> = Vec::new();
        for line in out.split_off(start + 1) {
            match variables.last_mut() {
                Some(variable) if !line.starts_with("- name:") => variable.push(line),
                _ => variables.push(vec![line]),
            }
        }
        variables.sort();
        out.extend(variables.into_iter().flatten());
        out.join("\n")
    }

    /// The phrases in `a` and not in `b`, at most a few, as a reader of a failure needs them.
    fn missing(a: &[String], b: &[String]) -> Vec<String> {
        let mut rest = b.to_vec();
        let mut out = Vec::new();
        for phrase in a {
            match rest.iter().position(|p| p == phrase) {
                Some(index) => {
                    rest.remove(index);
                }
                None => out.push(phrase.clone()),
            }
        }
        out.truncate(8);
        out
    }

    /// How sweetpad's phrase model differs from Xcode's: in full for English, and for another
    /// language only phrases Xcode doesn't train.
    fn model_differences(model: &Path, xcode: &nlu::Content, ours: &nlu::Content) -> Vec<String> {
        let mut differences = Vec::new();
        let mut intents: Vec<&String> = xcode.intents.keys().chain(ours.intents.keys()).collect();
        intents.sort();
        intents.dedup();
        for intent in intents {
            let theirs = xcode.intents.get(intent).cloned().unwrap_or_default();
            let mine = ours.intents.get(intent).cloned().unwrap_or_default();
            let only_ours = missing(&mine, &theirs);
            let only_xcode = if xcode.locale == "en" {
                missing(&theirs, &mine)
            } else {
                Vec::new()
            };
            if !only_ours.is_empty() || !only_xcode.is_empty() {
                differences.push(format!(
                    "{} intent {intent}: only Xcode trains {only_xcode:?}, only sweetpad trains {only_ours:?}",
                    model.display()
                ));
            }
        }
        if xcode.locale == "en" && xcode != ours {
            differences.push(format!(
                "{}: negative examples, values or identity differ: Xcode {:?} {:?} {:?}, sweetpad {:?} {:?} {:?}",
                model.display(),
                (&xcode.locale, &xcode.bundle),
                missing(&xcode.negatives, &ours.negatives),
                xcode.values,
                (&ours.locale, &ours.bundle),
                missing(&ours.negatives, &xcode.negatives),
                ours.values
            ));
        }
        differences
    }

    /// Trains a copy of `native`, an app as Xcode built it, and lists how the result differs
    /// from Xcode's: `root.ssu.yaml` with its locales sorted, and each phrase model. English
    /// trains from the built-in tables, as Xcode's processor does, so its model must match in
    /// full. Another language's prefixes and negative examples come from a Mac's SDK export,
    /// so it trains without them and must say a subset of Xcode's phrases.
    fn training_differences(native: &Path, bundle: &str) -> Vec<String> {
        let copy = |from: &Path, to: &Path| {
            std::fs::create_dir_all(to.parent().unwrap()).unwrap();
            std::fs::copy(from, to).unwrap();
        };
        let dir = TempDir::new("xcode-training");
        let product = dir.join("App.app");
        let output = product.join("Metadata.appintents");
        for name in ["extract.actionsdata", "version.json"] {
            copy(
                &native.join("Metadata.appintents").join(name),
                &output.join(name),
            );
        }
        copy(&native.join("Info.plist"), &product.join("Info.plist"));
        let mut models = Vec::new();
        let module = Path::new("Metadata.appintents/nlu/nlu.lzfse");
        if native.join(module).is_file() {
            models.push(module.to_path_buf());
        }
        let english = Expansions::english().unwrap();
        let mut tables = serde_json::Map::new();
        for entry in std::fs::read_dir(native).unwrap() {
            let folder = entry.unwrap().path();
            let Some(name) = folder.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let Some(locale) = name.strip_suffix(".lproj") else {
                continue;
            };
            std::fs::create_dir_all(product.join(name)).unwrap();
            for table in std::fs::read_dir(&folder).unwrap() {
                let table = table.unwrap().path();
                if table.extension().is_some_and(|e| e == "strings") {
                    copy(&table, &product.join(name).join(table.file_name().unwrap()));
                }
            }
            let model = Path::new(name).join("nlu.appintents/nlu.lzfse");
            if native.join(&model).is_file() {
                models.push(model);
            }
            let (prefixes, negatives) = if locale == "en" {
                (english.prefixes.clone(), english.negatives.clone())
            } else {
                (vec![String::new()], Vec::new())
            };
            tables.insert(
                locale.to_owned(),
                json!({"prefixes": prefixes, "negatives": negatives}),
            );
        }
        let resources = dir.join("phrases.json");
        if !tables.is_empty() {
            let document = json!({"version": 1, "locales": tables});
            std::fs::write(&resources, serde_json::to_vec(&document).unwrap()).unwrap();
        }
        let args = Args {
            product: product.clone(),
            plist: product.join("Info.plist"),
            bundle: bundle.into(),
            temporary: Some(dir.join("ssu")),
            archive: true,
            ..Args::default()
        };
        if let Err(error) = train(&args, &resources) {
            return vec![format!("training failed: {error}")];
        }
        let mut differences = Vec::new();
        let read = |path: &Path| std::fs::read_to_string(path).unwrap_or_default();
        let xcode = read(&native.join("Metadata.appintents/root.ssu.yaml"));
        let ours = read(&output.join("root.ssu.yaml"));
        if normalized_ssu(&xcode) != normalized_ssu(&ours) {
            differences.push(format!(
                "root.ssu.yaml differs\n--- Xcode\n{xcode}\n--- sweetpad\n{ours}"
            ));
        }
        for model in models {
            let Ok(data) = std::fs::read(product.join(&model)) else {
                differences.push(format!("sweetpad wrote no {}", model.display()));
                continue;
            };
            let xcode = nlu::read(&std::fs::read(native.join(&model)).unwrap()).unwrap();
            let ours = nlu::read(&data).unwrap();
            differences.extend(model_differences(&model, &xcode, &ours));
        }
        differences
    }

    #[test]
    fn app_name_synonyms_train_as_xcode_trains_them() {
        // AppNamesProbe as Xcode 27.2 built it; Xcode 26.6 trains the same names. English keeps
        // the base name, so it also trains INAlternativeAppNames, repeats included. French
        // translates the name in InfoPlist.strings and trains it alone.
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/appintents");
        let dir = TempDir::new("app-names-probe");
        let native = dir.join("AppNamesProbe.app");
        let place = |from: &str, to: &str| {
            std::fs::create_dir_all(native.join(to).parent().unwrap()).unwrap();
            std::fs::copy(fixtures.join(from), native.join(to)).unwrap();
        };
        place("AppNamesProbe/Info.plist", "Info.plist");
        for table in [
            "en.lproj/AppShortcuts.strings",
            "fr.lproj/AppShortcuts.strings",
            "fr.lproj/InfoPlist.strings",
        ] {
            place(&format!("AppNamesProbe/{table}"), table);
        }
        place(
            "AppNamesProbe.actionsdata",
            "Metadata.appintents/extract.actionsdata",
        );
        place("version.json", "Metadata.appintents/version.json");
        place(
            "AppNamesProbe.ssu.yaml",
            "Metadata.appintents/root.ssu.yaml",
        );
        for locale in ["en", "fr"] {
            place(
                &format!("AppNamesProbe.{locale}.nlu"),
                &format!("{locale}.lproj/nlu.appintents/nlu.lzfse"),
            );
        }
        let differences = training_differences(&native, "dev.sweetpad.AppNamesProbe");
        assert!(differences.is_empty(), "{}", differences.join("\n\n"));
    }

    /// Run as `SWEETPAD_TRAINING_CAPTURES=DIR cargo test -p sweetpad-cli
    /// training_matches_xcode_captures -- --ignored`, where DIR is a `regen.py
    /// --export-registration` capture: each App Shortcuts probe's app as Xcode built it.
    #[test]
    #[ignore = "needs SWEETPAD_TRAINING_CAPTURES from regen.py --export-registration"]
    fn training_matches_xcode_captures() {
        let captures = PathBuf::from(std::env::var_os("SWEETPAD_TRAINING_CAPTURES").expect(
            "set SWEETPAD_TRAINING_CAPTURES to a regen.py --export-registration directory",
        ));
        let mut probes: Vec<PathBuf> = std::fs::read_dir(&captures)
            .unwrap()
            .map(|e| e.unwrap().path().join("product"))
            .filter(|p| p.is_dir())
            .collect();
        probes.sort();
        assert!(
            !probes.is_empty(),
            "no training captures in {}",
            captures.display()
        );
        let mut failures = Vec::new();
        for native in &probes {
            let name = native
                .parent()
                .unwrap()
                .file_name()
                .unwrap()
                .to_string_lossy();
            for difference in training_differences(native, "") {
                failures.push(format!("{name}: {difference}"));
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n\n"));
        eprintln!(
            "{} App Shortcuts probes train as Xcode trained them",
            probes.len()
        );
    }

    #[test]
    fn a_translated_info_plist_cannot_list_alternative_app_names() {
        // Xcode's training processor fails on these, blaming AppShortcuts.strings.
        let dir = TempDir::new("translated-alternative-names");
        let product = dir.join("App.app");
        let metadata = product.join("Metadata.appintents");
        std::fs::create_dir_all(product.join("fr.lproj")).unwrap();
        std::fs::create_dir_all(&metadata).unwrap();
        std::fs::write(
            metadata.join("extract.actionsdata"),
            include_bytes!("../../../fixtures/appintents/extract.actionsdata"),
        )
        .unwrap();
        let plist = product.join("Info.plist");
        std::fs::write(
            &plist,
            crate::cli::xml_plist::document(
                "<dict><key>CFBundleName</key><string>Probe</string></dict>",
            ),
        )
        .unwrap();
        std::fs::write(
            product.join("fr.lproj/AppShortcuts.strings"),
            b"\"Greet in ${applicationName}\" = \"Saluer dans ${applicationName}\";",
        )
        .unwrap();
        let compiled = crate::cli::xml_plist::document(
            "<dict><key>INAlternativeAppNames</key><array><dict>\
             <key>INAlternativeAppName</key><string>Probie</string></dict></array></dict>",
        );
        let text = "\"INAlternativeAppNames\" = ( { \"INAlternativeAppName\" = \"Probie\"; } );";
        for table in [compiled.as_bytes(), text.as_bytes()] {
            std::fs::write(product.join("fr.lproj/InfoPlist.strings"), table).unwrap();
            assert!(run(&product, &plist, "dev.probe").is_err());
        }
        std::fs::write(
            product.join("fr.lproj/InfoPlist.strings"),
            compiled.as_bytes(),
        )
        .unwrap();
        assert_eq!(
            run(&product, &plist, "dev.probe").unwrap_err(),
            "Malformed AppShortcuts.strings file"
        );
    }

    #[test]
    fn alternative_app_names_must_name_an_app() {
        let dir = TempDir::new("alternative-names-shape");
        let plist = dir.join("Info.plist");
        let names = |body: &str| {
            std::fs::write(&plist, crate::cli::xml_plist::document(body)).unwrap();
            alternative_app_names(&info_plist(&plist).unwrap())
        };
        assert_eq!(
            names("<dict><key>INAlternativeAppNames</key><array><dict><key>INAlternativeAppName</key><string>Seven</string></dict><dict><key>INAlternativeAppName</key><string>Sev</string></dict></array></dict>").unwrap(),
            ["Seven", "Sev"]
        );
        assert!(names("<dict><key>INAlternativeAppNames</key><array><dict><key>INAlternativeAppNamePronunciationHint</key><string>sev</string></dict></array></dict>").is_err());
        assert!(
            names("<dict><key>INAlternativeAppNames</key><string>Seven</string></dict>").is_err()
        );
        assert!(names("<dict></dict>").unwrap().is_empty());
    }
}
