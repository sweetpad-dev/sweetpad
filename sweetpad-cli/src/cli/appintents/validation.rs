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
    if args.sources.is_empty() {
        return Err("expected --source-file".into());
    }
    let path = args.metadata.join("extract.actionsdata");
    let metadata: Value = serde_json::from_slice(
        &std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?,
    )
    .map_err(|e| e.to_string())?;
    let messages = Messages::for_metadata(&args.metadata)?;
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
    let mut diagnostics = Vec::new();
    for source in &args.sources {
        if !matches!(
            source.file_name().and_then(|s| s.to_str()),
            Some("AppShortcuts.strings" | "AppShortcuts.xcstrings")
        ) {
            return Err("expected a path to AppShortcuts.strings or AppShortcuts.xcstrings; AssistantIntents catalogs are not supported yet".into());
        }
        for (key, locale, text) in entries(source)? {
            let mut diagnostic =
                json!({"path": source, "key": key, "languageCode": locale, "line": 1});
            if let Some(action) = used.get(key.as_str()) {
                if let Some(message) = phrase_error(
                    &text,
                    action,
                    &metadata["actions"][*action],
                    args.app_name_override,
                    &messages,
                )? {
                    diagnostic["status"] = "error".into();
                    diagnostic["message"] = message.into();
                    diagnostics.push(diagnostic);
                }
            } else {
                diagnostic["status"] = "warning".into();
                diagnostic["message"] = messages.unused.into();
                diagnostics.push(diagnostic);
            }
        }
        if !diagnostics
            .iter()
            .any(|d| d["path"] == json!(source) && d["status"] == "error")
        {
            diagnostics.push(json!({"path": source, "status": "success", "message": ""}));
        }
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

fn entries(source: &Path) -> Result<Vec<(String, String, String)>, String> {
    if source.extension().is_some_and(|s| s == "strings") {
        let locale = source
            .parent()
            .and_then(Path::file_stem)
            .and_then(|s| s.to_str())
            .unwrap_or("en");
        return Ok(super::training::strings(source)?
            .into_iter()
            .map(|(k, v)| (k, locale.to_string(), v))
            .collect());
    }
    let value: Value = serde_json::from_slice(&std::fs::read(source).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let strings = value["strings"]
        .as_object()
        .ok_or("String Catalog requires a strings dictionary")?;
    let mut result = Vec::new();
    for (key, entry) in strings {
        for (locale, value) in entry["localizations"].as_object().into_iter().flatten() {
            // Apple's validator checks no localization with variations, even its string unit.
            if value["variations"].is_object() {
                continue;
            }
            let text = value["stringUnit"]["value"]
                .as_str()
                .ok_or("Malformed AppShortcuts.strings file")?;
            result.push((key.clone(), locale.clone(), text.to_string()));
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
