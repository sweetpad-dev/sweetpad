//! Evaluate Swift package manifests on Linux as a Mac would, for a project
//! that opts in with `[linux] apple_manifests` in `sweetpad.toml` (#404).
//!
//! SwiftPM compiles each `Package.swift` for the host and runs it, so
//! `#if canImport(Darwin)` is false on Linux even in a build for iOS, and what
//! a package declares under it is missing. Xcode evaluates the same manifests
//! on a Mac. SwiftPM takes the compiler for manifests from
//! `SWIFT_EXEC_MANIFEST`, which [`AppleManifests::env`] points at a link to
//! this binary named [`TOOL`]. Run by that name, [`main`] compiles the
//! manifest with its conditions answered as on a Mac, and hands every other
//! compile to `swiftc` untouched.
//!
//! The changed text reaches the compiler through a VFS overlay, so the
//! checkout stays as it is, and `#filePath` and the diagnostics name the
//! package's own file. SwiftPM keys its manifest cache by the environment,
//! which keeps the two ways of evaluating a manifest, and each skip list,
//! apart.

// `main` stands in for a compiler, whose errors go to stderr.
#![allow(clippy::print_stderr)]

use std::borrow::Cow;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use sweetpad_core::scratch::ScratchDir;

use super::CliError;
use super::config::LinuxDefaults;

/// The name this binary compiles manifests under.
pub const TOOL: &str = "sweetpad-manifest-swiftc";

/// The `swiftc` [`main`] runs.
const SWIFTC: &str = "SWEETPAD_MANIFEST_SWIFTC";
/// The packages left as Linux evaluates them, separated by commas.
const SKIP: &str = "SWEETPAD_MANIFEST_SKIP";
/// Which version of [`rewrite`] answers the conditions. SwiftPM's cache keys
/// on it, so raise it whenever [`rewrite`] changes what it writes.
const VERSION: (&str, &str) = ("SWEETPAD_MANIFEST_VERSION", "1");

/// Modules every Mac has and Linux lacks, among those manifests check for.
const APPLE_MODULES: [&str; 14] = [
    "AppKit",
    "Cocoa",
    "Combine",
    "CommonCrypto",
    "CoreData",
    "CoreGraphics",
    "CryptoKit",
    "Darwin",
    "ObjectiveC",
    "Security",
    "SwiftUI",
    "XPC",
    "os",
    "simd",
];
/// Modules Linux has and a Mac lacks.
const LINUX_MODULES: [&str; 4] = ["FoundationNetworking", "FoundationXML", "Glibc", "Musl"];

/// The opted-in setting: which packages keep their Linux evaluation.
#[derive(Debug, Clone)]
pub struct AppleManifests {
    skip: Vec<String>,
}

impl AppleManifests {
    /// The setting when the project turned it on.
    #[must_use]
    pub fn of(settings: &LinuxDefaults) -> Option<Self> {
        settings.apple_manifests.unwrap_or(false).then(|| Self {
            skip: settings
                .apple_manifests_skip
                .iter()
                .map(|name| identity(name))
                .collect(),
        })
    }

    /// [`Self::of`] on a host that isn't a Mac, where it changes anything.
    #[must_use]
    pub fn for_host(settings: &LinuxDefaults) -> Option<Self> {
        Self::of(settings).filter(|_| !cfg!(target_os = "macos"))
    }

    /// What to add to the environment of a SwiftPM that evaluates manifests
    /// for an Apple build. The link to this binary goes in the state folder,
    /// so every project shares SwiftPM's cached evaluations.
    pub fn env(&self) -> Result<Vec<(String, String)>, CliError> {
        let link = sweetpad_core::paths::sweetpad_state_dir()
            .ok_or_else(|| CliError::new("couldn't find a folder for the manifest compiler"))?
            .join("manifest-compiler")
            .join(TOOL);
        link_self(&link).map_err(|e| {
            CliError::new(format!(
                "couldn't link the manifest compiler at {}: {e}",
                link.display()
            ))
        })?;
        let swiftc = super::process::program_path("swiftc");
        Ok([
            ("SWIFT_EXEC_MANIFEST", link.display().to_string()),
            (SWIFTC, swiftc.display().to_string()),
            (SKIP, self.skip.join(",")),
            (VERSION.0, VERSION.1.to_string()),
        ]
        .map(|(name, value)| (name.to_string(), value))
        .into())
    }

    /// The tip for a failure that may come from this setting: the packages
    /// among `packages` it changes, to add to the skip list. `None` when it
    /// changes none of them.
    pub fn failure_tip<'a>(&self, packages: impl IntoIterator<Item = &'a Path>) -> Option<String> {
        let mut names: Vec<String> = packages
            .into_iter()
            .filter(|dir| is_affected(dir))
            .map(package_identity)
            .filter(|name| !self.skip.contains(name))
            .map(|name| format!("\"{name}\""))
            .collect();
        names.sort();
        names.dedup();
        (!names.is_empty()).then(|| {
            format!(
                "this may come from 'apple_manifests' in sweetpad.toml, which evaluates packages \
                 as on a Mac; to evaluate a package as on Linux, add it to [linux] \
                 apple_manifests_skip: {}",
                names.join(", ")
            )
        })
    }
}

/// The tip for `errors`, SwiftPM's or Swift Build's, when the setting is off
/// and a product they miss belongs to a package that asks which system it is
/// on. SwiftPM reports a product a package misses, and Swift Build one the
/// project's own target misses.
pub fn missing_product_tip<'a>(
    errors: &str,
    packages: impl IntoIterator<Item = &'a Path>,
) -> Option<String> {
    let owners: Vec<String> = errors.lines().filter_map(missing_product_owner).collect();
    let owner = packages
        .into_iter()
        .find(|dir| owners.contains(&package_identity(dir)) && is_affected(dir))?;
    Some(format!(
        "'{}' declares some of its products only when its manifest runs on a Mac; to evaluate \
         packages that way, set 'apple_manifests = true' under [linux] in sweetpad.toml",
        package_identity(owner)
    ))
}

/// The identity of the package `error` misses a product of: SwiftPM's
/// `product 'P' … not found in package 'X'`, or Swift Build's `Missing
/// package product 'x_P.P'`.
fn missing_product_owner(error: &str) -> Option<String> {
    if let Some((_, product)) = error.split_once("Missing package product '") {
        let (owner, product) = product.split_once('\'')?.0.rsplit_once('.')?;
        return Some(identity(owner.strip_suffix(product)?.strip_suffix('_')?));
    }
    let (reason, package) = error.split_once("not found in package '")?;
    reason.contains("product '").then_some(())?;
    Some(identity(package.split_once('\'')?.0))
}

/// The packages checked out in `source_packages`.
#[must_use]
pub fn checkouts(source_packages: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(source_packages.join("checkouts"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.join("Package.swift").is_file())
        .collect()
}

/// The packages `text`, a manifest or SwiftPM's output, names by path.
#[must_use]
pub fn named_packages(text: &str) -> Vec<PathBuf> {
    text.split(['"', '\'', ':', '\n'])
        .map(Path::new)
        .filter(|path| path.is_absolute())
        .filter_map(|path| {
            if is_manifest(path) {
                path.parent()
            } else {
                Some(path)
            }
        })
        .filter(|dir| dir.join("Package.swift").is_file())
        .map(Path::to_path_buf)
        .collect()
}

/// The package holding `file`: the nearest folder above it with a manifest.
#[must_use]
pub fn package_of(file: &Path) -> Option<&Path> {
    file.ancestors()
        .skip(1)
        .find(|dir| dir.join("Package.swift").is_file())
}

/// SwiftPM's identity for a package's URL, path or name.
fn identity(name: &str) -> String {
    let name = name.trim().trim_end_matches('/');
    let name = name.rsplit('/').next().unwrap_or(name).to_lowercase();
    name.strip_suffix(".git")
        .map_or_else(|| name.clone(), str::to_string)
}

fn package_identity(dir: &Path) -> String {
    dir.file_name()
        .map(|name| identity(&name.to_string_lossy()))
        .unwrap_or_default()
}

/// Whether any manifest of the package in `dir` has a condition a Mac answers
/// differently.
fn is_affected(dir: &Path) -> bool {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| is_manifest(path))
        .filter_map(|path| std::fs::read_to_string(path).ok())
        .any(|text| matches!(rewrite(&text), Cow::Owned(_)))
}

/// `Package.swift` or a version-specific `Package@swift-6.0.swift`.
fn is_manifest(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .and_then(|name| name.strip_prefix("Package")?.strip_suffix(".swift"))
        .is_some_and(|version| version.is_empty() || version.starts_with("@swift-"))
}

/// Make `link` a link to the running binary, leaving one that already is.
fn link_self(link: &Path) -> std::io::Result<()> {
    let exe = std::env::current_exe()?;
    if std::fs::read_link(link).is_ok_and(|target| target == exe) {
        return Ok(());
    }
    if let Some(dir) = link.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let staged = link.with_file_name(format!(".{TOOL}.{}", std::process::id()));
    let _ = std::fs::remove_file(&staged);
    #[cfg(unix)]
    std::os::unix::fs::symlink(&exe, &staged)?;
    #[cfg(not(unix))]
    std::fs::copy(&exe, &staged)?;
    std::fs::rename(&staged, link)
}

/// Stand in for `swiftc` where SwiftPM compiles manifests.
#[must_use]
pub fn main(args: &[String]) -> ExitCode {
    let swiftc = std::env::var_os(SWIFTC).unwrap_or_else(|| "swiftc".into());
    let skip = std::env::var(SKIP).unwrap_or_default();
    let mut command = Command::new(&swiftc);
    // Holds the overlay until the compiler is done with it.
    let overlay = match overlay(args, &skip) {
        Ok(overlay) => overlay,
        Err(e) => {
            eprintln!("error: couldn't prepare the package manifest: {e}");
            return ExitCode::FAILURE;
        }
    };
    // The compiler finds a file in the last overlay that has it, so this one
    // follows SwiftPM's.
    command.args(args);
    if let Some(dir) = &overlay {
        command.arg("-vfsoverlay").arg(dir.join("overlay.yaml"));
    }
    match command.status() {
        Ok(status) => ExitCode::from(
            status
                .code()
                .and_then(|code| u8::try_from(code).ok())
                .unwrap_or(1),
        ),
        Err(e) => {
            eprintln!("error: couldn't run {}: {e}", swiftc.display());
            ExitCode::FAILURE
        }
    }
}

/// A folder with the changed manifest and the overlay that puts it in the
/// original's place, or `None` when `args` compile something else, a skipped
/// package, or a manifest a Mac reads the same way.
fn overlay(args: &[String], skip: &str) -> std::io::Result<Option<ScratchDir>> {
    let Some(manifest) = manifest_to_change(args, skip) else {
        return Ok(None);
    };
    let text = std::fs::read_to_string(contents_of(manifest, args)?)?;
    let Cow::Owned(changed) = rewrite(&text) else {
        return Ok(None);
    };
    let dir = ScratchDir::new("sweetpad-manifest")?;
    let contents = dir.join("Package.swift");
    std::fs::write(&contents, changed)?;
    // JSON is YAML, and quotes any path.
    let overlay = serde_json::json!({
        "version": 0,
        "roots": [{
            "type": "file",
            "name": manifest,
            "external-contents": contents,
        }],
        "use-external-names": false,
    });
    std::fs::write(dir.join("overlay.yaml"), overlay.to_string())?;
    Ok(Some(dir))
}

/// Where the text of `manifest` is on disk. SwiftPM reads a dependency's
/// manifest from its git repository while it resolves versions, before there
/// is a checkout, and compiles it as `/Package.swift` through an overlay of
/// its own.
fn contents_of(manifest: &Path, args: &[String]) -> std::io::Result<PathBuf> {
    let overlay = args
        .iter()
        .position(|arg| arg == "-vfsoverlay")
        .and_then(|at| args.get(at + 1));
    if let Some(overlay) = overlay {
        let overlay: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(overlay)?)?;
        let contents = overlay["roots"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|root| root["name"].as_str().map(Path::new) == Some(manifest))
            .and_then(|root| root["external-contents"].as_str());
        if let Some(contents) = contents {
            return Ok(contents.into());
        }
    }
    Ok(manifest.to_path_buf())
}

/// The manifest `args` compile, unless its package is in `skip`. SwiftPM
/// names the program it makes `<identity>-manifest`, which also tells a
/// manifest from a plugin's sources: plugins compile with this compiler too.
fn manifest_to_change<'a>(args: &'a [String], skip: &str) -> Option<&'a Path> {
    let output = args.iter().position(|arg| arg == "-o")?;
    let package = Path::new(args.get(output + 1)?)
        .file_name()?
        .to_str()?
        .strip_suffix("-manifest")?;
    if skip.split(',').any(|name| name == identity(package)) {
        return None;
    }
    args.iter()
        .map(Path::new)
        .find(|arg| arg.is_absolute() && is_manifest(arg))
}

/// `source` with the conditions of its `#if` and `#elseif` lines that ask
/// about the host answered as on a Mac, and `import Darwin`, which those
/// conditions guard, importing Glibc. Borrowed when no condition changes.
/// Each answer is padded to the length of what it replaces, so every column a
/// diagnostic names stays right.
fn rewrite(source: &str) -> Cow<'_, str> {
    let mut out = String::with_capacity(source.len());
    let mut changed = false;
    let mut rest = source;
    while !rest.is_empty() {
        let code = code_prefix(rest);
        if code == 0 {
            let skipped = literal_or_comment(rest);
            out.push_str(&rest[..skipped]);
            rest = &rest[skipped..];
            continue;
        }
        for line in rest[..code].split_inclusive('\n') {
            let word = line.trim_start();
            if word.starts_with("#if") || word.starts_with("#elseif") {
                let answered = answer(line);
                changed |= answered != line;
                out.push_str(&answered);
            } else if word.trim_end() == "import Darwin" {
                out.push_str(&line.replacen("import Darwin", "import Glibc ", 1));
            } else {
                out.push_str(line);
            }
        }
        rest = &rest[code..];
    }
    if changed {
        Cow::Owned(out)
    } else {
        Cow::Borrowed(source)
    }
}

/// How much of `text` comes before its first comment or string literal.
fn code_prefix(text: &str) -> usize {
    ["//", "/*", "\"", "#\"", "##"]
        .iter()
        .filter_map(|start| text.find(start))
        .min()
        .unwrap_or(text.len())
}

/// The length of the comment or string literal `text` starts with. An
/// interpolation holding a string of its own ends the literal early, which
/// only matters if a line of what follows starts with `#if`.
fn literal_or_comment(text: &str) -> usize {
    if text.starts_with("//") {
        return text.find('\n').unwrap_or(text.len());
    }
    if text.starts_with("/*") {
        let mut depth = 0usize;
        let mut at = 0;
        while at < text.len() {
            let rest = &text.as_bytes()[at..];
            if rest.starts_with(b"/*") {
                depth += 1;
                at += 2;
            } else if rest.starts_with(b"*/") {
                depth -= 1;
                at += 2;
                if depth == 0 {
                    return at;
                }
            } else {
                at += 1;
            }
        }
        return text.len();
    }
    let hashes = text.len() - text.trim_start_matches('#').len();
    let quoted = &text[hashes..];
    let quote = if quoted.starts_with("\"\"\"") {
        "\"\"\""
    } else if quoted.starts_with('"') {
        "\""
    } else {
        return hashes;
    };
    let end = format!("{quote}{}", "#".repeat(hashes));
    let bytes = text.as_bytes();
    let mut at = hashes + quote.len();
    while at < bytes.len() {
        if bytes[at..].starts_with(end.as_bytes()) {
            return at + end.len();
        }
        // A single-line literal that never closes doesn't compile either.
        if quote.len() == 1 && bytes[at] == b'\n' {
            return at;
        }
        at += if hashes == 0 && bytes[at] == b'\\' {
            2
        } else {
            1
        };
    }
    text.len()
}

/// A condition line with its host checks answered as on a Mac.
fn answer(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(open) = rest.find('(') {
        let Some(close) = rest[open..].find(')').map(|at| open + at) else {
            break;
        };
        let name_at = rest[..open]
            .trim_end()
            .rfind(|c: char| !c.is_alphanumeric() && c != '_')
            .map_or(0, |at| at + 1);
        let answer = mac_answer(rest[name_at..open].trim_end(), rest[open + 1..close].trim());
        if let Some(answer) = answer {
            out.push_str(&rest[..name_at]);
            let width = close + 1 - name_at;
            let _ = write!(out, "{answer:<width$}");
            rest = &rest[close + 1..];
        } else {
            out.push_str(&rest[..=open]);
            rest = &rest[open + 1..];
        }
    }
    out.push_str(rest);
    out
}

/// What a Mac answers to `check(argument)` where Linux answers otherwise.
fn mac_answer(check: &str, argument: &str) -> Option<bool> {
    match check {
        "canImport" if APPLE_MODULES.contains(&argument) => Some(true),
        "canImport" if LINUX_MODULES.contains(&argument) => Some(false),
        "os" if matches!(argument, "macOS" | "OSX") => Some(true),
        "os" if argument == "Linux" => Some(false),
        "_runtime" if argument == "_ObjC" => Some(true),
        "_runtime" if argument == "_Native" => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::testdir::TempDir;

    fn on(skip: &[&str]) -> AppleManifests {
        AppleManifests::of(&LinuxDefaults {
            apple_manifests: Some(true),
            apple_manifests_skip: skip.iter().map(|s| (*s).to_string()).collect(),
        })
        .unwrap()
    }

    #[test]
    fn conditions_are_answered_as_on_a_mac_without_moving_a_column() {
        let source = "#if canImport(Darwin) && !os(Linux) // Apple\n\
                      import Darwin\n\
                      #elseif (os( macOS ) || os(iOS)) && swift(>=6.0)\n\
                      #elseif canImport(Glibc)\n\
                      import Glibc\n\
                      #endif\n";
        let changed = rewrite(source);
        assert_eq!(
            changed,
            "#if true              && !false     // Apple\n\
             import Glibc \n\
             #elseif (true        || os(iOS)) && swift(>=6.0)\n\
             #elseif false           \n\
             import Glibc\n\
             #endif\n"
        );
        assert_eq!(changed.len(), source.len());
    }

    #[test]
    fn a_manifest_that_asks_nothing_about_the_host_is_left_alone() {
        for source in [
            "// #if os(Linux)\nlet a = 1\n",
            "/* /* */\n#if os(Linux)\n*/\n",
            "let s = \"\"\"\n#if os(Linux)\n\\\"\"\"\n#if os(Linux)\n\"\"\"\n",
            "let s = #\"\"\"\n#if os(Linux)\n\"\"\"\n#if os(Linux)\n\"\"\"#\n",
            "#if swift(>=6.0) || compiler(>=6.4) || DEBUG\n#endif\n",
            "let p: Platform = .when(platforms: [.linux])\nlet x = os(Linux)\n",
            "import Darwin\n",
        ] {
            assert!(matches!(rewrite(source), Cow::Borrowed(_)), "{source}");
        }
    }

    #[test]
    fn conditions_after_strings_and_comments_are_still_answered() {
        let source =
            "let u = \"https://a.b/\\\"c\" // it's \"open\nlet é = #\"\\\"#\n#if os(Linux)\n";
        assert!(rewrite(source).ends_with("#if false    \n"));
    }

    #[test]
    fn only_a_manifest_outside_the_skip_list_is_changed() {
        let args = |file: &str, output: &str| {
            ["-L", "/lib", file, "-o", output]
                .map(str::to_string)
                .to_vec()
        };
        let manifest = args("/p/Package@swift-5.9.swift", "/tmp/x/swift-nio-manifest");
        assert_eq!(
            manifest_to_change(&manifest, ""),
            Some(Path::new("/p/Package@swift-5.9.swift"))
        );
        assert_eq!(manifest_to_change(&manifest, "a,swift-nio"), None);
        let plugin = args("/p/Plugins/P/Package.swift", "/tmp/x/P");
        assert_eq!(manifest_to_change(&plugin, ""), None);
        assert_eq!(
            manifest_to_change(&["-print-target-info".to_string()], ""),
            None
        );
    }

    #[test]
    fn a_manifest_swiftpm_overlays_is_read_through_its_overlay() {
        let dir = TempDir::new("apple-manifests-overlay");
        let contents = dir.join("manifest.swift");
        std::fs::write(&contents, "#if os(Linux)\n#endif\n").unwrap();
        // As SwiftPM 6.4.2 writes it for a manifest in a git repository.
        let vfs = dir.join("vfs.yaml");
        let roots = serde_json::json!({
            "roots": [{
                "external-contents": contents,
                "type": "file",
                "name": "/Package.swift",
            }],
            "version": 0,
            "use-external-names": false,
        });
        std::fs::write(&vfs, roots.to_string()).unwrap();
        let args = [
            "-vfsoverlay",
            vfs.to_str().unwrap(),
            "/Package.swift",
            "-o",
            "/tmp/x/dep-manifest",
        ]
        .map(str::to_string);
        let changed = overlay(&args, "").unwrap().unwrap();
        assert_eq!(
            std::fs::read_to_string(changed.join("Package.swift")).unwrap(),
            "#if false    \n#endif\n"
        );
    }

    #[test]
    fn the_skip_list_takes_a_name_or_a_url() {
        assert_eq!(
            on(&["Swift-NIO", "https://github.com/apple/swift-crypto.git"]).skip,
            ["swift-nio", "swift-crypto"]
        );
        assert!(AppleManifests::of(&LinuxDefaults::default()).is_none());
    }

    #[test]
    fn tips_name_only_the_packages_the_setting_changes() {
        let root = TempDir::new("apple-manifests");
        for (name, text) in [
            ("Dep", "#if canImport(Darwin)\n#endif\n"),
            ("Plain", "import PackageDescription\n"),
        ] {
            let dir = root.join("checkouts").join(name);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("Package.swift"), text).unwrap();
        }
        let found = checkouts(&root);
        assert_eq!(found.len(), 2);
        let packages = || found.iter().map(PathBuf::as_path);
        let tip = on(&[]).failure_tip(packages()).unwrap();
        assert!(tip.ends_with("apple_manifests_skip: \"dep\""), "{tip}");
        assert_eq!(on(&["Dep"]).failure_tip(packages()), None);

        let error = |package: &str| {
            format!(
                "'app': product 'X' required by package 'app' target 'A' not found in package '{package}'."
            )
        };
        assert!(missing_product_tip(&error("Dep"), packages()).is_some());
        let swift_build = "Missing package product 'dep_My_Lib.My_Lib'";
        assert!(missing_product_tip(swift_build, packages()).is_some());
        assert_eq!(missing_product_tip(&error("Plain"), packages()), None);
        assert_eq!(missing_product_tip("other error", packages()), None);
    }
}
