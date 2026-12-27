//! `sweetpad bsp …` — Build Server Protocol integration. `bsp init` writes a
//! `buildServer.json` pointing sourcekit-lsp at this binary's bundled BSP
//! server (see [`sweetpad_core::bsp`]), enabling cross-file autocomplete.

use std::path::{Path, PathBuf};

use clap::Subcommand;

use crate::cli::apple_manifests::AppleManifests;
use crate::cli::output::Output;
use crate::cli::package_lsp::{self, Platform};
use crate::cli::resolve::{self, Container};
use crate::cli::swiftpm;
use crate::cli::{CliError, CommandResult, Context, ErrorKind, Render, Rendered};

#[derive(Debug, Subcommand)]
pub enum Action {
    /// Set up sourcekit-lsp autocomplete: buildServer.json for an Xcode
    /// project, or .sourcekit-lsp/config.json for a Swift package that
    /// builds for iOS, tvOS, watchOS or visionOS and not macOS.
    Init {
        /// Where to write buildServer.json (defaults next to the container —
        /// its parent directory; for a Swift package, the package directory).
        // `--output-file`, not `--output`: the global `-o/--output` selects the
        // output *mode* (json/ndjson) on every command, so it owns that flag.
        #[arg(long = "output-file")]
        output_file: Option<PathBuf>,
        /// The platform to analyze a Swift package for (defaults to the one
        /// its manifest lists, when it lists no macOS). Replaces the SDK in an
        /// existing .sourcekit-lsp/config.json.
        #[arg(long)]
        platform: Option<Platform>,
        /// The Swift package to set up, for a directory that also holds an
        /// Xcode project, which is picked first.
        #[arg(long, value_name = "DIR", conflicts_with_all = ["workspace", "project"])]
        package: Option<PathBuf>,
        /// Report what would be set up without writing anything.
        #[arg(long)]
        dry_run: bool,
    },
    /// Check the buildServer.json wiring: does it exist, is it complete, and
    /// does its argv actually start a BSP server? For a Swift package, checks
    /// that nothing overrides sourcekit-lsp's own support and that its SDK is
    /// named.
    Doctor {
        /// The Swift package to check, for a directory that also holds an
        /// Xcode project, which is picked first.
        #[arg(long, value_name = "DIR", conflicts_with_all = ["workspace", "project"])]
        package: Option<PathBuf>,
    },
    /// Run the BSP server loop over stdio — what buildServer.json's argv
    /// execs. sourcekit-lsp is the caller; humans never need this.
    #[command(hide = true)]
    Serve {
        /// Raw server flags (--project/--workspace, --xcode,
        /// --derived-data-path), parsed by the server itself.
        #[arg(allow_hyphen_values = true, trailing_var_arg = true)]
        args: Vec<String>,
    },
}

pub fn run(ctx: &mut Context, action: &Action) -> CommandResult {
    match action {
        Action::Init {
            output_file,
            platform,
            package,
            dry_run,
        } => init(
            ctx,
            output_file.as_deref(),
            *platform,
            package.as_deref(),
            *dry_run,
        ),
        Action::Doctor { package } => doctor(ctx, package.as_deref()),
        Action::Serve { args } => {
            discover_container(ctx, args);
            // The bsp resource's ContainerArgs are global, so clap parses
            // --project/--workspace out of the argv before the trailing args
            // see them — reassemble the server's flag list from the parsed
            // targeting, then append whatever else the config carried
            // (--xcode, --derived-data-path, --config).
            let mut server_args: Vec<String> = Vec::new();
            if let Some(ws) = &ctx.targeting.workspace {
                server_args.push("--workspace".into());
                server_args.push(ws.display().to_string());
            }
            if let Some(p) = &ctx.targeting.project {
                server_args.push("--project".into());
                server_args.push(p.display().to_string());
            }
            server_args.extend(args.iter().cloned());
            let command_line = serve_command_line(ctx);
            // The server owns stdio (JSON-RPC frames on stdout); no envelope.
            sweetpad_core::bsp::run_with(&server_args, command_line).map_err(CliError::new)?;
            Ok(Rendered::Streamed)
        }
    }
}

/// Names the container for a server started with nothing that names one,
/// like a `buildServer.json` committed to a repository or written by hand in
/// a folder the extension never opened: the workspace or project in the
/// working directory, which is the folder holding `buildServer.json`, as
/// other commands pick one. A `--config`, or the `bsp.json` the extension
/// registered for the folder, still names it. A Swift package has
/// sourcekit-lsp's own support and no server here.
fn discover_container(ctx: &mut Context, args: &[String]) {
    let names_config = args
        .iter()
        .any(|a| a == "--config" || a.starts_with("--config="));
    if ctx.targeting.workspace.is_some() || ctx.targeting.project.is_some() || names_config {
        return;
    }
    let Ok(cwd) = std::env::current_dir() else {
        return;
    };
    if sweetpad_core::bsp::registered_config(&cwd).is_some() {
        return;
    }
    match resolve::discover(&cwd) {
        Some(Container::Workspace(path)) => ctx.targeting.workspace = Some(path),
        Some(Container::Project(path)) => ctx.targeting.project = Some(path),
        Some(Container::SwiftPackage(_)) | None => {}
    }
}

/// The settings the server layers on every target: the `KEY=VALUE` settings
/// and `-xcconfig` in the project's `sweetpad.toml` `[xcodebuild] args`, so
/// the editor's arguments and prepare builds follow the project's builds.
/// Only a config `bsp init` wrote, or one [`discover_container`] found,
/// names the container, and the file is read for that one. A server the
/// extension's `bsp.json` configures reads that file's `xcconfig` and
/// `buildSettings` instead: the extension's builds take
/// its own `sweetpad.build.args` rather than `sweetpad.toml`, and discovery
/// from the working directory could name a container other than the one
/// `bsp.json` does. A file `build` would refuse is warned about and left out,
/// so the index keeps working.
fn serve_command_line(ctx: &Context) -> sweetpad_core::bsp::CommandLine {
    if ctx.targeting.workspace.is_none() && ctx.targeting.project.is_none() {
        return sweetpad_core::bsp::CommandLine::default();
    }
    let Some(container) = resolve::container_silently(ctx) else {
        return sweetpad_core::bsp::CommandLine::default();
    };
    // The packages the project's builds see, when it asks for its manifests
    // to be read as on a Mac.
    let manifest_env = AppleManifests::for_host(&ctx.project_file(&container).linux)
        .map(|manifests| manifests.env())
        .transpose()
        .unwrap_or_else(|e| {
            ctx.out.warn(&e.to_string());
            None
        })
        .unwrap_or_default();
    match ctx.xcodebuild_args(crate::cli::xcodebuild::Action::Build, &[]) {
        Ok(args) => {
            let settings = crate::cli::xcodebuild::command_line_settings(&args, &container);
            sweetpad_core::bsp::CommandLine {
                xcconfig: settings.xcconfig,
                overrides: settings.overrides,
                manifest_env,
            }
        }
        Err(e) => {
            ctx.out.warn(&format!(
                "{e}; the index resolves without sweetpad.toml's '[xcodebuild] args'"
            ));
            sweetpad_core::bsp::CommandLine {
                manifest_env,
                ..Default::default()
            }
        }
    }
}

/// One `bsp doctor` check line.
struct BspCheck {
    ok: bool,
    what: String,
}

/// The `bsp doctor` report: ✓/✗ per check; exits 1 when anything failed.
struct BspDoctor {
    path: String,
    checks: Vec<BspCheck>,
}

impl Render for BspDoctor {
    fn human(&self, out: &Output) {
        out.line(&format!("buildServer.json: {}", self.path));
        for c in &self.checks {
            out.line(&format!("  {} {}", if c.ok { "✓" } else { "✗" }, c.what));
        }
    }

    fn json(&self) -> serde_json::Value {
        let checks: Vec<serde_json::Value> = self
            .checks
            .iter()
            .map(|c| serde_json::json!({ "ok": c.ok, "check": c.what }))
            .collect();
        serde_json::json!({ "buildServerJson": self.path, "checks": checks })
    }
}

/// sourcekit-lsp silently skips a buildServer.json missing any of these.
const REQUIRED_FIELDS: [&str; 5] = ["name", "version", "bspVersion", "languages", "argv"];

fn doctor(ctx: &mut Context, package: Option<&Path>) -> CommandResult {
    let container = match package {
        Some(dir) => package_container(dir)?,
        None => resolve::container(ctx)?,
    };
    if matches!(container, Container::SwiftPackage(_)) {
        return doctor_swift_package(&container);
    }
    let path = buildserver_path(container.path(), None);
    let mut checks = Vec::new();

    let Ok(text) = std::fs::read_to_string(&path) else {
        checks.push(BspCheck {
            ok: false,
            what: "file exists (run 'sweetpad bsp init' to create it)".to_string(),
        });
        return Ok(Rendered::data_with_exit(
            BspDoctor {
                path: path.display().to_string(),
                checks,
            },
            1,
        ));
    };
    checks.push(BspCheck {
        ok: true,
        what: "file exists".to_string(),
    });

    match serde_json::from_str::<serde_json::Value>(&text) {
        Err(e) => checks.push(BspCheck {
            ok: false,
            what: format!("valid JSON ({e})"),
        }),
        Ok(json) => {
            for field in REQUIRED_FIELDS {
                let present = !json.get(field).is_none_or(serde_json::Value::is_null);
                checks.push(BspCheck {
                    ok: present,
                    what: format!(
                        "'{field}' present{}",
                        if present {
                            ""
                        } else {
                            " (sourcekit-lsp silently skips the file without it — rerun 'sweetpad bsp init')"
                        }
                    ),
                });
            }
            let argv: Vec<String> = json
                .get("argv")
                .and_then(serde_json::Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(serde_json::Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            if let Some(server) = argv.first() {
                let exists = std::path::Path::new(server).exists();
                checks.push(BspCheck {
                    ok: exists,
                    what: format!(
                        "server binary {server}{}",
                        if exists {
                            " exists"
                        } else {
                            " is missing — rerun 'sweetpad bsp init'"
                        }
                    ),
                });
                if exists {
                    checks.push(probe_launch(&argv));
                }
            }
        }
    }

    let failed = checks.iter().any(|c| !c.ok);
    let report = BspDoctor {
        path: path.display().to_string(),
        checks,
    };
    if failed {
        Ok(Rendered::data_with_exit(report, 1))
    } else {
        Ok(Rendered::data(report))
    }
}

/// The definitive doctor check: exec the config's argv with stdin closed. A
/// real BSP server reads EOF and exits cleanly; a wrong argv (a usage error,
/// a binary that isn't a server) exits non-zero immediately.
fn probe_launch(argv: &[String]) -> BspCheck {
    use std::process::{Command, Stdio};
    let result = Command::new(&argv[0])
        .args(&argv[1..])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    match result {
        Ok(status) if status.success() => BspCheck {
            ok: true,
            what: "argv starts a BSP server".to_string(),
        },
        Ok(status) => BspCheck {
            ok: false,
            what: format!(
                "argv starts a BSP server (exec exited with {status} — rerun 'sweetpad bsp init')"
            ),
        },
        Err(e) => BspCheck {
            ok: false,
            what: format!("argv starts a BSP server (exec failed: {e})"),
        },
    }
}

/// `bsp doctor` for a Swift package: healthy means *no* `buildServer.json`
/// (sourcekit-lsp handles SwiftPM natively; a leftover config overrides that
/// and breaks SPM semantics), and an SDK named for a package that doesn't
/// build for macOS.
#[allow(clippy::unnecessary_wraps)] // uniform CommandResult across the doctor arms
fn doctor_swift_package(container: &Container) -> CommandResult {
    let config_path = buildserver_path(container.path(), None);
    let stale = config_path.exists();
    let mut checks = vec![BspCheck {
        ok: !stale,
        what: format!(
            "no buildServer.json overriding sourcekit-lsp's native SwiftPM support{}",
            if stale {
                " — remove it (the BSP server only handles Xcode projects)"
            } else {
                ""
            }
        ),
    }];
    match manifest_platform(container) {
        Ok(Some(platform)) => checks.push(sdk_check(container, platform)),
        Ok(None) => {}
        Err(e) => checks.push(BspCheck {
            ok: false,
            what: format!("Package.swift evaluates ({e})"),
        }),
    }
    let failed = checks.iter().any(|c| !c.ok);
    let report = BspDoctor {
        path: config_path.display().to_string(),
        checks,
    };
    if failed {
        Ok(Rendered::data_with_exit(report, 1))
    } else {
        Ok(Rendered::data(report))
    }
}

/// Whether sourcekit-lsp is told what to analyze the package for, since it
/// builds for `platform` and not for macOS.
fn sdk_check(container: &Container, platform: Platform) -> BspCheck {
    use package_lsp::Target;
    let dir = swiftpm::package_dir(container).unwrap_or_else(|| PathBuf::from("."));
    let path = package_lsp::config_path(&dir);
    let path = path.display();
    let (ok, what) = match package_lsp::target(&dir) {
        Ok(Target::Set(name)) => (true, format!("{path} names an SDK: {name}")),
        Ok(Target::NeedsSwiftBuild(name)) => (
            false,
            format!(
                "{path} sets buildSystem to swiftbuild, which {name} needs — run \
                 'sweetpad bsp init'"
            ),
        ),
        Ok(Target::Unset) => (
            false,
            format!(
                "{path} names an SDK for {} (without one sourcekit-lsp analyzes the package \
                 for macOS — run 'sweetpad bsp init')",
                platform.label()
            ),
        ),
        Err(e) => (false, format!("{path} names an SDK ({e})")),
    };
    BspCheck { ok, what }
}

/// The platform the package needs sourcekit-lsp set up for, `None` when it
/// needs nothing. Only a Mac has the simulator SDKs.
fn manifest_platform(container: &Container) -> Result<Option<Platform>, CliError> {
    if !cfg!(target_os = "macos") {
        return Ok(None);
    }
    Ok(package_lsp::required_platform(&swiftpm::manifest(
        container,
    )?))
}

fn init(
    ctx: &mut Context,
    out: Option<&std::path::Path>,
    platform: Option<Platform>,
    package: Option<&Path>,
    dry_run: bool,
) -> CommandResult {
    let container = match package {
        Some(dir) => package_container(dir)?,
        None => resolve::container(ctx)?,
    };
    if platform.is_some() && !matches!(container, Container::SwiftPackage(_)) {
        return Err(CliError::new(
            "--platform is for Swift packages; an Xcode project's platform comes from its targets",
        ));
    }

    let mut args: Vec<String> = match &container {
        Container::Workspace(p) => vec!["--workspace".into(), p.display().to_string()],
        Container::Project(p) => vec!["--project".into(), p.display().to_string()],
        Container::SwiftPackage(_) => {
            return init_swift_package(ctx, &container, out, platform, dry_run).map(Rendered::data);
        }
    };
    if let Some(out) = out {
        args.push("--output".into());
        args.push(out.display().to_string());
    }

    // The written argv must exec *this* binary's server loop: `sweetpad bsp
    // serve …` (the standalone bsp-server binary spells it `bsp …`).
    let path = buildserver_path(container.path(), out);
    if dry_run {
        ctx.out.note(&format!("would write {}", path.display()));
    } else {
        sweetpad_core::bsp::write_config(&args, &["bsp", "serve"]).map_err(CliError::new)?;
    }
    Ok(Rendered::data(BspInit {
        build_server_json: path.display().to_string(),
    }))
}

/// The package `--package` names, by its directory or its manifest.
fn package_container(path: &Path) -> Result<Container, CliError> {
    let manifest = if path.ends_with("Package.swift") {
        path.to_path_buf()
    } else {
        path.join("Package.swift")
    };
    if !manifest.is_file() {
        return Err(CliError::new(format!(
            "--package {}: no Package.swift there",
            path.display()
        ))
        .kind(ErrorKind::TargetResolution));
    }
    Ok(Container::SwiftPackage(manifest))
}

/// `bsp init` for an Xcode project/workspace: the config is written for its side
/// effect, and JSON reports the `buildServer.json` path. Human mode prints
/// nothing (the file on disk is the result).
struct BspInit {
    build_server_json: String,
}

impl Render for BspInit {
    fn human(&self, _out: &Output) {}

    fn json(&self) -> serde_json::Value {
        serde_json::json!({
            "buildServerJson": self.build_server_json,
        })
    }
}

/// `bsp init` for a Swift package. No `buildServer.json` is written, since
/// sourcekit-lsp handles SwiftPM natively, but a package that doesn't build for
/// macOS gets the SDK to analyze it for in `.sourcekit-lsp/config.json`.
struct BspSwiftPackage {
    /// A pre-existing `buildServer.json` to warn about, if any.
    stale: Option<String>,
    /// What was set up, for a package that needs an SDK.
    sdk: Option<PackageSdk>,
}

struct PackageSdk {
    config: String,
    outcome: Outcome,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Written,
    /// `--dry-run`: the config would be written.
    Missing,
    /// The config named an SDK already and was left as it was.
    Kept,
}

impl Render for BspSwiftPackage {
    fn human(&self, out: &Output) {
        match self.sdk.as_ref().map(|sdk| (sdk, sdk.outcome)) {
            None => out.note(
                "Swift package detected; sourcekit-lsp supports SwiftPM natively, so no \
                 buildServer.json is written",
            ),
            Some((sdk, Outcome::Missing)) => out.note(&format!(
                "would write {}, which names the SDK sourcekit-lsp analyzes the package for",
 sdk.config
            )),
            Some((sdk, Outcome::Written)) => out.note(&format!(
                "wrote {}, which names the SDK sourcekit-lsp analyzes the package for. Restart it, and \
                 trust the folder if your editor asks: the file is ignored until you do",
                sdk.config
            )),
            Some((sdk, Outcome::Kept)) => out.note(&format!(
                "{} already names an SDK, so it is left as it is; pass --platform to replace it",
                sdk.config
            )),
        }
        if let Some(stale) = &self.stale {
            out.note(&format!(
                "a buildServer.json already exists at {stale} — remove it so sourcekit-lsp \
                 uses its native SwiftPM support instead of the BSP server (which only \
                 handles Xcode projects)"
            ));
        }
    }

    fn json(&self) -> serde_json::Value {
        let outcome = self.sdk.as_ref().map(|sdk| sdk.outcome);
        serde_json::json!({
            "buildServerJson": null,
            "native": true,
            "staleBuildServerJson": self.stale,
            "sourcekitLspConfig": self.sdk.as_ref().map(|sdk| &sdk.config),
            "written": outcome == Some(Outcome::Written),
            "missing": outcome == Some(Outcome::Missing),
        })
    }
}

/// `bsp init` for a Swift package. sourcekit-lsp supports SwiftPM natively — it
/// reads `Package.swift` and builds the index itself — so we deliberately do
/// *not* write a `buildServer.json`; one would override that native path with
/// our BSP server, which only understands Xcode projects. We don't trigger a
/// build either; sourcekit-lsp populates the index on demand.
///
/// It analyzes every package for the host, though, so one that needs another
/// platform gets that platform's SDK in the file sourcekit-lsp reads
/// ([`package_lsp`]).
///
/// The one real hazard is a pre-existing `buildServer.json`: its mere presence
/// makes sourcekit-lsp use BSP and breaks SPM semantics, so flag it loudly. We
/// warn rather than delete — removing a file the user may have authored is their
/// call (or the extension's).
fn init_swift_package(
    ctx: &Context,
    container: &Container,
    output: Option<&Path>,
    platform: Option<Platform>,
    dry_run: bool,
) -> Result<BspSwiftPackage, CliError> {
    let config_path = buildserver_path(container.path(), output);
    let stale = config_path
        .exists()
        .then(|| config_path.display().to_string());
    if platform.is_some() && !cfg!(target_os = "macos") {
        return Err(CliError::new(
            "--platform needs a Mac: the simulator SDKs come with Xcode",
        ));
    }
    // A manifest that can't be read is warned about: sourcekit-lsp can't load
    // that package either.
    let needed = || {
        manifest_platform(container).unwrap_or_else(|e| {
            ctx.out.warn(&format!(
                "{e}; can't tell which platforms the package builds for"
            ));
            None
        })
    };
    let Some(target) = platform.or_else(needed) else {
        return Ok(BspSwiftPackage { stale, sdk: None });
    };

    let (major, minor) = package_lsp::MINIMUM_SWIFT;
    if swiftpm::swift_major_minor().is_some_and(|version| version < (major, minor)) {
        let message = format!(
            "sourcekit-lsp can analyze a package for {} from Swift {major}.{minor} on; select \
             a newer Xcode and run 'sweetpad bsp init' again",
            target.label()
        );
        if platform.is_some() {
            return Err(CliError::new(message));
        }
        ctx.out.warn(&message);
        return Ok(BspSwiftPackage { stale, sdk: None });
    }

    let dir = swiftpm::package_dir(container).unwrap_or_else(|| PathBuf::from("."));
    let outcome = match package_lsp::updated(&dir, target, platform.is_some())? {
        None => Outcome::Kept,
        Some(_) if dry_run => Outcome::Missing,
        Some(text) => {
            package_lsp::write(&dir, &text)?;
            Outcome::Written
        }
    };
    Ok(BspSwiftPackage {
        stale,
        sdk: Some(PackageSdk {
            config: package_lsp::config_path(&dir).display().to_string(),
            outcome,
        }),
    })
}

/// Where sourcekit-lsp looks for a `buildServer.json`: the explicit `--output`,
/// else next to the container (its parent directory).
fn buildserver_path(container: &Path, output: Option<&Path>) -> PathBuf {
    sweetpad_core::bsp::build_server_json_path(container, output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buildserver_path_defaults_next_to_container() {
        assert_eq!(
            buildserver_path(Path::new("/pkg/Package.swift"), None),
            PathBuf::from("/pkg/buildServer.json")
        );
    }

    /// A project named through its embedded workspace gets its
    /// `buildServer.json` beside the `.xcodeproj`, where sourcekit-lsp looks,
    /// and never inside the bundle.
    #[test]
    fn buildserver_path_puts_an_embedded_workspaces_file_beside_the_project() {
        assert_eq!(
            buildserver_path(Path::new("/src/App.xcodeproj/project.xcworkspace"), None),
            PathBuf::from("/src/buildServer.json")
        );
    }

    #[test]
    fn buildserver_path_honors_explicit_output() {
        assert_eq!(
            buildserver_path(
                Path::new("/pkg/Package.swift"),
                Some(Path::new("/tmp/bs.json"))
            ),
            PathBuf::from("/tmp/bs.json")
        );
    }
}
