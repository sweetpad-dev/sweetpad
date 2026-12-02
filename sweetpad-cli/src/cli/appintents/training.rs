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
    let values = strings(&args.plist)?;
    let value = |name: &str| values.get(name).map(String::as_str);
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
            let info = strings(&folder.join("InfoPlist.strings"))?;
            let app = info
                .get("CFBundleDisplayName")
                .or_else(|| info.get("CFBundleName"))
                .map_or(app, String::as_str);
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
                app,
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
}
