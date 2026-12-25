//! App Intents registration metadata from the Swift compiler's constant values.
//! This runs as `appintentsmetadataprocessor` in a portable Swift Build.
#![allow(clippy::print_stderr)]

mod metadata;
pub(crate) mod nlu;
mod ssu;
mod training;
mod validation;

pub use training::main as training_main;
pub use validation::main as validation_main;

use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Default)]
struct Args {
    output: PathBuf,
    module: String,
    bundle: String,
    version: String,
    constants: Vec<PathBuf>,
    strings: Vec<PathBuf>,
    dynamic_dependencies: Vec<PathBuf>,
    static_dependencies: Vec<PathBuf>,
    sources: Vec<PathBuf>,
    disabled: bool,
}

fn parse(args: &[String]) -> Result<Args, String> {
    let mut out = Args::default();
    let mut args = args.iter();
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--compile-time-extraction"
            | "--deployment-aware-processing"
            | "--validate-assistant-intents"
            | "--no-app-shortcuts-localization"
            | "--app-shortcuts-app-name-override"
            | "--force"
            | "--quiet-warnings"
            | "--force-metadata-output" => {}
            "-d" | "--disable" => out.disabled = true,
            "--output" | "-o" => out.output = PathBuf::from(value(flag, &mut args)?),
            "--module-name" | "-m" => out.module.clone_from(value(flag, &mut args)?),
            "--bundle-identifier" => out.bundle.clone_from(value(flag, &mut args)?),
            "--xcode-version" | "-xcv" => out.version.clone_from(value(flag, &mut args)?),
            "--swift-const-vals-list" | "-scl" => {
                out.constants.push(PathBuf::from(value(flag, &mut args)?));
            }
            "--stringsdata-file" | "-g" => {
                out.strings.push(PathBuf::from(value(flag, &mut args)?));
            }
            "--metadata-file-list" | "-mfl" => {
                out.dynamic_dependencies
                    .push(PathBuf::from(value(flag, &mut args)?));
            }
            "--static-metadata-file-list" | "-smfl" => {
                out.static_dependencies
                    .push(PathBuf::from(value(flag, &mut args)?));
            }
            "--binary-file"
            | "--toolchain-dir"
            | "-c"
            | "--sdk-root"
            | "-r"
            | "--platform-family"
            | "-pf"
            | "--deployment-target"
            | "-dt"
            | "--target-triple"
            | "-t"
            | "--dependency-file"
            | "-p" => {
                value(flag, &mut args)?;
            }
            "--source-file-list" | "-sl" => {
                out.sources.push(PathBuf::from(value(flag, &mut args)?));
            }
            _ => return Err(format!("unsupported metadata processor option '{flag}'")),
        }
    }
    if out.module.is_empty() || out.output.as_os_str().is_empty() {
        return Err("expected --module-name and --output".into());
    }
    Ok(out)
}

fn value<'a>(
    flag: &str,
    args: &mut impl Iterator<Item = &'a String>,
) -> Result<&'a String, String> {
    args.next().ok_or_else(|| format!("'{flag}' takes a value"))
}

#[must_use]
pub fn main(args: &[String]) -> ExitCode {
    match parse(args).and_then(|args| run(&args)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: appintentsmetadataprocessor: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &Args) -> Result<(), String> {
    if args.disabled {
        return Ok(());
    }
    // Statically linked dependencies' registrations join this product's. Dynamic frameworks and
    // embedded extensions register their own actions, so their metadata only supplies the types
    // this target's parameters use, as the native Ice Cubes app and widget outputs show.
    let statics = dependencies(&args.static_dependencies, "static")?;
    let dynamics: Vec<Value> = dependencies(&args.dynamic_dependencies, "dynamic")?
        .into_iter()
        .map(|(_, value)| value)
        .collect();
    let mut types = BTreeMap::new();
    for list in &args.constants {
        for file in std::fs::read_to_string(list)
            .map_err(|e| format!("{}: {e}", list.display()))?
            .lines()
            .filter(|l| !l.trim().is_empty())
        {
            let path = file.trim().replace('\\', "");
            let values: Vec<Value> =
                serde_json::from_slice(&std::fs::read(&path).map_err(|e| format!("{path}: {e}"))?)
                    .map_err(|e| format!("{path}: {e}"))?;
            for value in values {
                if let Some(name) = value["typeName"].as_str() {
                    types.entry(name.to_string()).or_insert(value);
                }
            }
        }
    }
    let mut types: Vec<Value> = types.into_values().collect();
    for dependency in statics.iter().map(|(_, value)| value).chain(&dynamics) {
        for stub in metadata::dependency_types(dependency) {
            if !types.iter().any(|t| t["typeName"] == stub["typeName"]) {
                types.push(stub);
            }
        }
    }
    let sources = sources(args)?;
    metadata::resolve_assistant_schemas(&mut types, &sources)?;
    metadata::resolve_type_names(&mut types, &sources)?;
    let mut metadata = metadata::extract(&types, &args.version)?;
    for (path, dependency) in &statics {
        metadata::merge_static(&mut metadata, dependency, path)?;
    }
    let package = metadata::package_includes(&types)?;
    for path in &args.strings {
        if let Some(value) = metadata::strings_data(&types, &metadata) {
            write_json(path, &value)?;
        } else if path.exists() {
            std::fs::remove_file(path).map_err(|e| e.to_string())?;
        }
    }
    let output = args.output.join("Metadata.appintents");
    if output.exists() {
        std::fs::remove_dir_all(&output).map_err(|e| e.to_string())?;
    }
    // A target's package alone makes Xcode write the registration, empty as it is.
    if package.is_none()
        && metadata["actions"]
            .as_object()
            .is_none_or(serde_json::Map::is_empty)
        && metadata["entities"]
            .as_object()
            .is_none_or(serde_json::Map::is_empty)
        && metadata["enums"].as_array().is_none_or(Vec::is_empty)
        && metadata["queries"]
            .as_object()
            .is_none_or(serde_json::Map::is_empty)
    {
        return Ok(());
    }
    write_json(&output.join("extract.actionsdata"), &metadata)?;
    // Xcode records the target's package, and the packages it includes, beside the registration.
    if let Some(includes) = package {
        let data = format!(r#"{{"version":1,"includes":{}}}"#, json!(includes));
        std::fs::write(output.join("extract.packagedata"), data).map_err(|e| e.to_string())?;
    }
    write_json(
        &output.join("version.json"),
        &json!({"toolsVersion":args.version,"version":"3.0"}),
    )?;
    Ok(())
}

/// The registrations of the dependencies the lists name. Swift Build lists potential metadata
/// paths even for dependencies that have no App Intents and never create that file.
fn dependencies(lists: &[PathBuf], kind: &str) -> Result<Vec<(String, Value)>, String> {
    let mut registrations = Vec::new();
    for list in lists {
        let listed =
            std::fs::read_to_string(list).map_err(|e| format!("{}: {e}", list.display()))?;
        for path in listed
            .lines()
            .map(str::trim)
            .filter(|l| Path::new(l).is_file())
        {
            let value: Value =
                serde_json::from_slice(&std::fs::read(path).map_err(|e| format!("{path}: {e}"))?)
                    .map_err(|e| format!("{path}: {e}"))?;
            if value["version"] != 1 || !value["actions"].is_object() {
                return Err(format!(
                    "{path}: unsupported {kind} App Intents metadata schema"
                ));
            }
            registrations.push((path.to_owned(), value));
        }
    }
    Ok(registrations)
}

/// The Swift files the build's source lists name.
fn sources(args: &Args) -> Result<Vec<PathBuf>, String> {
    let mut sources = Vec::new();
    for list in &args.sources {
        let listed =
            std::fs::read_to_string(list).map_err(|e| format!("{}: {e}", list.display()))?;
        sources.extend(
            listed
                .lines()
                .filter(|l| !l.trim().is_empty())
                .map(|l| PathBuf::from(l.trim().replace('\\', ""))),
        );
    }
    Ok(sources)
}

fn write_json(path: &Path, value: &Value) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(path, serde_json::to_vec(value).map_err(|e| e.to_string())?)
        .map_err(|e| format!("{}: {e}", path.display()))
}

/// Whether a metadata `version.json` comes from Xcode 26, whose App Intents tools number their
/// builds `17…`.
fn built_by_xcode26(path: &Path, data: &[u8]) -> Result<bool, String> {
    let version: serde_json::Value =
        serde_json::from_slice(data).map_err(|e| format!("{}: {e}", path.display()))?;
    let tools = version["toolsVersion"]
        .as_str()
        .ok_or_else(|| format!("{}: expected a toolsVersion", path.display()))?;
    Ok(matches!(tools.as_bytes(), [b'1', b'7', b'A'..=b'Z', ..]))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn an_app_intents_package_writes_its_package_data() {
        let dir = crate::cli::testdir::TempDir::new("sweetpad-appintents-package");
        let constants = dir.join("Probe.swiftconstvalues");
        let intent = json!({
            "typeName": "Probe.PackageProbeIntent", "mangledTypeName": "5Probe0A6IntentV",
            "conformances": ["AppIntents.AppIntent"], "associatedTypeAliases": [],
            "properties": [{"label": "title", "isStatic": "true", "valueKind": "RawLiteral", "value": "Package"}]
        });
        let package = json!({
            "typeName": "Probe.ProbePackage", "conformances": ["AppIntents.AppIntentsPackage"],
            "properties": [], "associatedTypeAliases": []
        });
        std::fs::write(
            &constants,
            serde_json::to_vec(&json!([intent, package])).unwrap(),
        )
        .unwrap();
        let list = dir.join("constants.list");
        std::fs::write(&list, constants.display().to_string()).unwrap();
        let args = Args {
            output: dir.join("App.app"),
            module: "Probe".into(),
            version: "27B52".into(),
            constants: vec![list],
            ..Args::default()
        };
        run(&args).unwrap();
        let package = dir.join("App.app/Metadata.appintents/extract.packagedata");
        assert_eq!(
            std::fs::read(package).unwrap(),
            br#"{"version":1,"includes":[]}"#
        );
    }
    #[test]
    fn a_package_alone_writes_an_empty_registration() {
        // Xcode 26 and 27 write all three files for a target whose only type is its package.
        let dir = crate::cli::testdir::TempDir::new("sweetpad-appintents-package-only");
        let constants = dir.join("Probe.swiftconstvalues");
        let package = json!({
            "typeName": "Probe.OnlyPackage", "conformances": ["AppIntents.AppIntentsPackage"],
            "properties": [], "associatedTypeAliases": []
        });
        std::fs::write(&constants, serde_json::to_vec(&json!([package])).unwrap()).unwrap();
        let list = dir.join("constants.list");
        std::fs::write(&list, constants.display().to_string()).unwrap();
        let args = Args {
            output: dir.join("App.app"),
            module: "Probe".into(),
            version: "27B52".into(),
            constants: vec![list],
            ..Args::default()
        };
        run(&args).unwrap();
        let output = dir.join("App.app/Metadata.appintents");
        let registration: Value =
            serde_json::from_slice(&std::fs::read(output.join("extract.actionsdata")).unwrap())
                .unwrap();
        assert_eq!(registration["actions"], json!({}));
        assert_eq!(registration["enums"], json!([]));
        assert_eq!(
            std::fs::read(output.join("extract.packagedata")).unwrap(),
            br#"{"version":1,"includes":[]}"#
        );
        assert!(output.join("version.json").is_file());
    }
    #[test]
    fn dependency_lists_only_read_metadata_that_actually_exists() {
        let dir = crate::cli::testdir::TempDir::new("sweetpad-appintents-dependencies");
        let dependency = dir.join("Framework/Metadata.appintents/extract.actionsdata");
        let list = dir.join("dependencies.list");
        std::fs::write(&list, dependency.display().to_string()).unwrap();
        let args = Args {
            output: dir.join("App.app"),
            static_dependencies: vec![list],
            ..Args::default()
        };
        run(&args).unwrap();
        std::fs::create_dir_all(dependency.parent().unwrap()).unwrap();
        std::fs::write(dependency, b"{}").unwrap();
        assert!(
            run(&args)
                .unwrap_err()
                .contains("unsupported static App Intents metadata schema")
        );
    }
    #[test]
    fn embedded_dynamic_metadata_keeps_its_own_registration() {
        let dir = crate::cli::testdir::TempDir::new("sweetpad-appintents-dynamic");
        let dependency = dir.join("Widget.appex/Metadata.appintents/extract.actionsdata");
        std::fs::create_dir_all(dependency.parent().unwrap()).unwrap();
        std::fs::write(
            &dependency,
            include_bytes!("../../../fixtures/appintents/Types.actionsdata"),
        )
        .unwrap();
        let dependencies = dir.join("dynamic.list");
        std::fs::write(&dependencies, dependency.display().to_string()).unwrap();
        let values = dir.join("values.swiftconstvalues");
        std::fs::write(
            &values,
            include_bytes!("../../../fixtures/appintents/DataApp.swiftconstvalues"),
        )
        .unwrap();
        let constants = dir.join("constants.list");
        std::fs::write(&constants, values.display().to_string()).unwrap();
        let mut args = Args {
            output: dir.join("App.app"),
            constants: vec![constants],
            ..Args::default()
        };
        run(&args).unwrap();
        let registration = args.output.join("Metadata.appintents/extract.actionsdata");
        let expected = std::fs::read(&registration).unwrap();
        args.dynamic_dependencies.push(dependencies);
        run(&args).unwrap();
        assert_eq!(std::fs::read(&registration).unwrap(), expected);
        std::fs::write(dependency, br#"{"version":99,"actions":{}}"#).unwrap();
        assert!(run(&args).unwrap_err().contains("unsupported dynamic"));
    }
    #[test]
    fn removing_intents_removes_the_previous_registration_and_language_model() {
        let dir = crate::cli::testdir::TempDir::new("sweetpad-appintents-incremental");
        let constants = dir.join("values.swiftconstvalues");
        let list = dir.join("values.list");
        std::fs::write(
            &constants,
            include_bytes!("../../../fixtures/appintents/DataApp.swiftconstvalues"),
        )
        .unwrap();
        std::fs::write(&list, format!("{}\n", constants.display())).unwrap();
        let args = Args {
            output: dir.join("DataApp.app"),
            module: "DataApp".into(),
            bundle: "dev.test".into(),
            constants: vec![list],
            ..Args::default()
        };
        run(&args).unwrap();
        std::fs::write(
            args.output.join("Info.plist"),
            crate::cli::xml_plist::document(
                "<dict><key>CFBundleName</key><string>DataApp</string></dict>",
            ),
        )
        .unwrap();
        training::run(&args.output, &args.output.join("Info.plist"), &args.bundle).unwrap();
        assert!(
            args.output
                .join("Metadata.appintents/nlu/nlu.lzfse")
                .is_file()
        );
        std::fs::write(constants, b"[]").unwrap();
        run(&args).unwrap();
        assert!(!args.output.join("Metadata.appintents").exists());
    }
}
