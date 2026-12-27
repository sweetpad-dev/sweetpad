//! Pointing sourcekit-lsp at an iOS (or tvOS, watchOS, visionOS) SDK for a
//! Swift package (#406).
//!
//! sourcekit-lsp reads `Package.swift` itself, but compiles every package for
//! the host, so a package that only builds for iOS gets `No such module
//! 'UIKit'` and no completion. The `swiftPM` options in the package's
//! `.sourcekit-lsp/config.json` change that. Two of them are needed:
//!
//! - `triple` names the simulator. Left without a version, SwiftPM takes the
//!   deployment target from the manifest; a version in it would replace the
//!   manifest's. `swiftSDK` takes the same names for iOS, tvOS and watchOS, but
//!   has none for visionOS.
//! - `buildSystem: swiftbuild`, because sourcekit-lsp defaults to SwiftPM's
//!   `native` build system, which keeps the macOS sysroot under an iOS triple
//!   and then can't load the standard library.
//!
//! Passing `-sdk` and `-target` as compiler flags instead reaches macros too,
//! which build for the Mac, and breaks them.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::cli::swiftpm::Manifest;
use crate::cli::{CliError, CliResult, inject, pbxedit};

/// The first Swift whose sourcekit-lsp reads `swiftPM.buildSystem`. An older
/// one ignores that key, and `triple` alone leaves it unable to load the
/// standard library.
pub const MINIMUM_SWIFT: (u32, u32) = (6, 3);

/// A platform whose simulator SDK sourcekit-lsp can analyze a package for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Platform {
    #[value(name = "ios")]
    Ios,
    #[value(name = "tvos")]
    Tvos,
    #[value(name = "watchos")]
    Watchos,
    #[value(name = "visionos")]
    Visionos,
}

impl Platform {
    const ALL: [Self; 4] = [Self::Ios, Self::Tvos, Self::Watchos, Self::Visionos];

    /// Its name in the manifest model `dump-package` prints.
    fn manifest_name(self) -> &'static str {
        match self {
            Self::Ios => "ios",
            Self::Tvos => "tvos",
            Self::Watchos => "watchos",
            Self::Visionos => "visionos",
        }
    }

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Ios => "iOS",
            Self::Tvos => "tvOS",
            Self::Watchos => "watchOS",
            Self::Visionos => "visionOS",
        }
    }

    /// The triple of its simulator on this Mac.
    fn triple(self) -> String {
        let os = match self {
            Self::Visionos => "xros",
            other => other.manifest_name(),
        };
        format!("{}-apple-{os}-simulator", inject::host_arch())
    }
}

/// The platform a package has to be analyzed for: the first it lists, in
/// [`Platform::ALL`]'s order, when it lists no macOS. SwiftPM lets a package
/// that doesn't list macOS build there anyway, but one that names only other
/// platforms is written for those. `None` leaves sourcekit-lsp on macOS.
#[must_use]
pub fn required_platform(manifest: &Manifest) -> Option<Platform> {
    let lists = |name: &str| manifest.platforms.iter().any(|p| p.name == name);
    if lists("macos") {
        return None;
    }
    Platform::ALL.into_iter().find(|p| lists(p.manifest_name()))
}

/// Where sourcekit-lsp reads a workspace's options.
#[must_use]
pub fn config_path(package_dir: &Path) -> PathBuf {
    package_dir.join(".sourcekit-lsp/config.json")
}

/// What a package's config tells sourcekit-lsp to analyze it for.
#[derive(Debug, PartialEq, Eq)]
pub enum Target {
    /// No SDK, so the Mac's.
    Unset,
    /// An SDK the `native` build system can't build for: it keeps the macOS
    /// sysroot, and the standard library doesn't load.
    NeedsSwiftBuild(String),
    /// An SDK, or compiler flags that name one, whoever wrote it.
    Set(String),
}

/// The [`Target`] of the config in `package_dir`.
pub fn target(package_dir: &Path) -> Result<Target, CliError> {
    Ok(target_of(&read(&config_path(package_dir))?))
}

fn target_of(config: &Map<String, Value>) -> Target {
    let option = |key: &str| config.get("swiftPM").and_then(|o| o.get(key));
    let flags = option("swiftCompilerFlags")
        .and_then(Value::as_array)
        .is_some_and(|flags| flags.iter().any(|f| f == "-sdk"));
    let named = ["triple", "swiftSDK"]
        .iter()
        .find_map(|key| option(key)?.as_str());
    match named {
        // An `-sdk` flag replaces the sysroot, so either build system works.
        _ if flags => Target::Set(named.unwrap_or("the SDK in swiftCompilerFlags").into()),
        None => Target::Unset,
        Some(name) if option("buildSystem").is_some_and(|b| b == "swiftbuild") => {
            Target::Set(name.into())
        }
        Some(name) => Target::NeedsSwiftBuild(name.into()),
    }
}

/// The package's config with the options for `platform` set and everything
/// else kept, or `None` when it needs no change. An SDK the config already
/// names stays, with the build system it needs, unless `replace`, which an
/// explicit `--platform` sets.
pub fn updated(
    package_dir: &Path,
    platform: Platform,
    replace: bool,
) -> Result<Option<String>, CliError> {
    let path = config_path(package_dir);
    let current = read(&path)?;
    let target = target_of(&current);
    if matches!(target, Target::Set(_)) && !replace {
        return Ok(None);
    }
    let mut updated = current.clone();
    let options = updated
        .entry("swiftPM")
        .or_insert_with(|| Value::Object(Map::new()))
        .as_object_mut()
        .ok_or_else(|| invalid(&path, "'swiftPM' is not an object"))?;
    options.insert("buildSystem".into(), "swiftbuild".into());
    if replace || target == Target::Unset {
        options.insert("triple".into(), platform.triple().into());
        // It would name a second target beside the triple's.
        options.remove("swiftSDK");
    }
    if updated == current {
        return Ok(None);
    }
    let text = serde_json::to_string_pretty(&Value::Object(updated))
        .map_err(|e| CliError::new(e.to_string()))?;
    Ok(Some(format!("{text}\n")))
}

/// Write the package's config.
pub fn write(package_dir: &Path, text: &str) -> CliResult {
    let path = config_path(package_dir);
    let dir = path.parent().unwrap_or(package_dir);
    std::fs::create_dir_all(dir)
        .map_err(|e| CliError::new(format!("failed to create {}: {e}", dir.display())))?;
    pbxedit::write_atomic(&path, text)
}

/// The config at `path`, empty when there is none. One that isn't a JSON
/// object is an error, so it is never replaced.
fn read(path: &Path) -> Result<Map<String, Value>, CliError> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Map::new()),
        Err(e) => return Err(invalid(path, &e.to_string())),
    };
    serde_json::from_str(&text).map_err(|e| invalid(path, &e.to_string()))
}

fn invalid(path: &Path, reason: &str) -> CliError {
    CliError::new(format!("can't read {}: {reason}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::testdir::TempDir;

    fn manifest(platforms: &[&str]) -> Manifest {
        let platforms: Vec<Value> = platforms
            .iter()
            .map(|p| serde_json::json!({ "platformName": p, "version": "17.0", "options": [] }))
            .collect();
        serde_json::from_value(serde_json::json!({ "name": "Pkg", "platforms": platforms }))
            .unwrap()
    }

    /// What `bsp init` does: update the config, and whether that wrote it.
    fn set(dir: &Path, platform: Platform, replace: bool) -> Result<bool, CliError> {
        let Some(text) = updated(dir, platform, replace)? else {
            return Ok(false);
        };
        write(dir, &text)?;
        Ok(true)
    }

    fn config(dir: &Path) -> Value {
        serde_json::from_str(&std::fs::read_to_string(config_path(dir)).unwrap()).unwrap()
    }

    #[test]
    fn a_package_that_lists_macos_or_nothing_stays_native() {
        assert_eq!(required_platform(&manifest(&[])), None);
        assert_eq!(required_platform(&manifest(&["macos"])), None);
        assert_eq!(required_platform(&manifest(&["ios", "macos"])), None);
        assert_eq!(required_platform(&manifest(&["linux"])), None);
    }

    #[test]
    fn a_package_without_macos_takes_a_platform_it_lists() {
        assert_eq!(required_platform(&manifest(&["ios"])), Some(Platform::Ios));
        assert_eq!(
            required_platform(&manifest(&["watchos", "ios"])),
            Some(Platform::Ios)
        );
        assert_eq!(
            required_platform(&manifest(&["visionos"])),
            Some(Platform::Visionos)
        );
    }

    #[test]
    fn writes_the_simulator_sdk_and_the_build_system() {
        let dir = TempDir::new("package-lsp-new");
        assert_eq!(target(&dir).unwrap(), Target::Unset);
        assert!(set(&dir, Platform::Visionos, false).unwrap());
        let arch = inject::host_arch();
        assert_eq!(
            config(&dir),
            serde_json::json!({ "swiftPM": {
                "buildSystem": "swiftbuild",
                "triple": format!("{arch}-apple-xros-simulator"),
            }})
        );
        assert_eq!(
            target(&dir).unwrap(),
            Target::Set(format!("{arch}-apple-xros-simulator"))
        );
        assert!(!set(&dir, Platform::Visionos, true).unwrap());
    }

    #[test]
    fn keeps_the_other_settings_and_an_sdk_already_chosen() {
        let dir = TempDir::new("package-lsp-merge");
        std::fs::create_dir_all(dir.join(".sourcekit-lsp")).unwrap();
        std::fs::write(
            config_path(&dir),
            r#"{"backgroundIndexing": false, "swiftPM": {"configuration": "release"}}"#,
        )
        .unwrap();
        assert!(set(&dir, Platform::Ios, false).unwrap());
        let written = config(&dir);
        assert_eq!(written["backgroundIndexing"], false);
        assert_eq!(written["swiftPM"]["configuration"], "release");

        let chosen = r#"{"swiftPM": {"swiftSDK": "arm64-apple-ios", "buildSystem": "swiftbuild"}}"#;
        std::fs::write(config_path(&dir), chosen).unwrap();
        assert!(!set(&dir, Platform::Ios, false).unwrap());
        assert_eq!(std::fs::read_to_string(config_path(&dir)).unwrap(), chosen);

        assert!(set(&dir, Platform::Tvos, true).unwrap());
        assert!(config(&dir)["swiftPM"].get("swiftSDK").is_none());
    }

    /// A `triple` under the default build system loads no standard library.
    #[test]
    fn an_sdk_without_its_build_system_is_completed() {
        let dir = TempDir::new("package-lsp-incomplete");
        std::fs::create_dir_all(dir.join(".sourcekit-lsp")).unwrap();
        for text in [
            r#"{"swiftPM": {"triple": "arm64-apple-tvos-simulator"}}"#,
            r#"{"swiftPM": {"triple": "arm64-apple-tvos-simulator", "buildSystem": "native"}}"#,
        ] {
            std::fs::write(config_path(&dir), text).unwrap();
            let name = "arm64-apple-tvos-simulator".to_string();
            assert_eq!(target(&dir).unwrap(), Target::NeedsSwiftBuild(name.clone()));
            assert!(set(&dir, Platform::Ios, false).unwrap());
            assert_eq!(target(&dir).unwrap(), Target::Set(name));
        }

        // The compiler flags bring their own sysroot.
        let flags = r#"{"swiftPM": {"triple": "arm64-apple-ios17.0-simulator", "swiftCompilerFlags": ["-sdk", "/sdk"]}}"#;
        std::fs::write(config_path(&dir), flags).unwrap();
        assert!(!set(&dir, Platform::Ios, false).unwrap());
    }

    #[test]
    fn leaves_a_config_it_cannot_read() {
        let dir = TempDir::new("package-lsp-broken");
        std::fs::create_dir_all(dir.join(".sourcekit-lsp")).unwrap();
        for text in ["{ // mine\n}", "[]", r#"{"swiftPM": 1}"#] {
            std::fs::write(config_path(&dir), text).unwrap();
            assert!(set(&dir, Platform::Ios, false).is_err(), "{text}");
            assert_eq!(std::fs::read_to_string(config_path(&dir)).unwrap(), text);
        }
    }
}
