//! Target resolution: figuring out *what* a command acts on.
//!
//! Layered precedence, highest first:
//!
//! ```text
//! explicit flag  >  env var  >  config file  >  remembered state  >  auto-discovery
//! ```
//!
//! The configuration adds the scheme's own between remembered state and the
//! `Debug` default, and remembers picks per scheme: see
//! [`settle_configuration`].
//!
//! (Env vars are surfaced as flags by clap's `env = …`, so by the time we're
//! here they're folded into the flag layer.) When a value is still missing and
//! stdout is a TTY, commands may drop to an interactive picker; in non-TTY/CI
//! contexts that's a hard error instead. The picker itself lands with the
//! first command that needs it — this module wires the precedence.
//!
//! The *container* resolves on its own ladder, since the layers below it are
//! keyed by the container and so can't help find it:
//!
//! ```text
//! --workspace/--project  >  sweetpad.toml workspace/project  >  auto-discovery
//! ```

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use sweetpad_core::devices::simctl::version_key;
use sweetpad_lib::destination::{DestinationSpec, Platform};

use crate::cli::config::Defaults;
use crate::cli::state::{SelectedDestination, State};
use crate::cli::{CliError, Context, ErrorKind};

/// A discovered project container in the working directory.
#[derive(Debug, Clone)]
pub enum Container {
    Workspace(PathBuf),
    Project(PathBuf),
    SwiftPackage(PathBuf),
}

impl Container {
    /// Absolute path to the container, used as the config/state key.
    #[must_use]
    pub fn path(&self) -> &Path {
        match self {
            Container::Workspace(p) | Container::Project(p) | Container::SwiftPackage(p) => p,
        }
    }

    /// Stable identity used to key per-project config overrides and remembered
    /// state — the canonicalized absolute path. When canonicalization fails
    /// (e.g. the path just disappeared), fall back to a lexically absolutized
    /// form rather than the raw argument, so a relative `--project` can't mint
    /// a second, cwd-dependent state key for the same project.
    #[must_use]
    pub fn key(&self) -> String {
        std::fs::canonicalize(self.path())
            .unwrap_or_else(|_| sweetpad_lib::project::absolutize(self.path()))
            .to_string_lossy()
            .into_owned()
    }
}

/// Resolve the project container from explicit flags, else from a committed
/// `sweetpad.toml` that names one, else by auto-discovery in the current
/// directory (warning when same-kind siblings make the pick ambiguous). An
/// explicitly flagged path must exist: passing it through would mint state
/// entries for typos (silently pruned or kept as garbage) and die later inside
/// xcodebuild with a worse message.
///
/// The container's `sweetpad.toml` is loaded here too. A `developer_dir` it
/// pins only takes effect once the file is loaded, and every tool the command
/// spawns has to run under that Xcode, including the manifest reads and
/// package resolves that come before anything asks the file for a default.
pub fn container(ctx: &Context) -> Result<Container, CliError> {
    let container = locate_container(ctx)?;
    ctx.project_file(&container);
    Ok(container)
}

/// [`container`]'s search, without loading the container's `sweetpad.toml`.
fn locate_container(ctx: &Context) -> Result<Container, CliError> {
    let must_exist = |path: &Path, flag: &str| -> Result<(), CliError> {
        if path.exists() {
            Ok(())
        } else {
            Err(
                CliError::new(format!("{flag} {}: no such path", path.display()))
                    .kind(ErrorKind::TargetResolution),
            )
        }
    };
    if let Some(ws) = &ctx.targeting.workspace {
        must_exist(ws, "--workspace")?;
        return Ok(Container::Workspace(ws.clone()));
    }
    if let Some(proj) = &ctx.targeting.project {
        must_exist(proj, "--project")?;
        return Ok(Container::Project(proj.clone()));
    }
    if let Some(declared) = declared_container(ctx) {
        if !declared.path().exists() {
            return Err(declared_missing(ctx, &declared));
        }
        return Ok(declared);
    }
    let cwd =
        std::env::current_dir().map_err(|e| CliError::new(format!("cannot read cwd: {e}")))?;
    let (found, repo_root) = discover_walk_up(&cwd);
    if let Some(ambiguous) = found.ambiguity() {
        ctx.out.warn(&ambiguous);
    }
    if let Some(container) = found.best() {
        return Ok(container);
    }
    let (hits, base) = scan_below(&cwd, repo_root.as_deref());
    let [hit] = hits.as_slice() else {
        return Err(if hits.is_empty() {
            nothing_found()
        } else {
            ambiguous_below(&hits, &base, &cwd)
        });
    };
    if let Some(ambiguous) = hit.ambiguity() {
        ctx.out.warn(&ambiguous);
    }
    let container = hit.best().ok_or_else(nothing_found)?;
    // The user didn't point at this project, so say which one answered —
    // building something unnamed without a word is how the wrong app ships.
    let where_ = if base == cwd {
        "below the current directory".to_string()
    } else {
        format!("in {}", relative_to(&base, &cwd))
    };
    ctx.out.note(&format!(
        "using {} (found {where_})",
        relative_to(container.path(), &base)
    ));
    Ok(container)
}

/// The container the bare-`sweetpad` gate probes — the same resolution as
/// [`container`], minus the ambiguity warning: the status view resolves again
/// immediately after and warns exactly once.
///
/// Several projects below the working directory read as "no container" here,
/// so a bare `sweetpad` shows the help wall rather than choosing one. The
/// probe has nowhere to put a question, and `sweetpad status` reports the
/// ambiguity properly a keystroke later.
#[must_use]
pub fn container_silently(ctx: &Context) -> Option<Container> {
    if let Some(ws) = &ctx.targeting.workspace {
        return Some(Container::Workspace(ws.clone()));
    }
    if let Some(proj) = &ctx.targeting.project {
        return Some(Container::Project(proj.clone()));
    }
    // A declared container rides through even when the path is missing, so the
    // status view reports what the file promised instead of the help wall.
    if let Some(declared) = declared_container(ctx) {
        return Some(declared);
    }
    let cwd = std::env::current_dir().ok()?;
    let (found, repo_root) = discover_walk_up(&cwd);
    if let Some(container) = found.best() {
        return Some(container);
    }
    match scan_below(&cwd, repo_root.as_deref()).0.as_slice() {
        [hit] => hit.best(),
        _ => None,
    }
}

/// The container named by the nearest committed `sweetpad.toml`, if it names
/// one. Sits between the flag layer and auto-discovery: a typed
/// `--workspace`/`--project` still redirects the whole command elsewhere.
fn declared_container(ctx: &Context) -> Option<Container> {
    ctx.root_file()
        .and_then(crate::cli::config::RootFile::declared)
}

/// The error for a `sweetpad.toml` naming a container that isn't there. A
/// generated project is the common cause, and the file's own `generator` key
/// says which tool to run — a far better answer than "nothing found here".
fn declared_missing(ctx: &Context, declared: &Container) -> CliError {
    let key = match declared {
        Container::Workspace(_) => "workspace",
        _ => "project",
    };
    let hint = match ctx
        .root_file()
        .and_then(|r| r.file.generator.as_deref())
        .map(str::trim)
    {
        Some("xcodegen") => " — run 'xcodegen generate' to generate it".to_string(),
        Some("tuist") => " — run 'tuist generate' to generate it".to_string(),
        Some(tool) if !tool.is_empty() => format!(" — generated by {tool}; run it first"),
        _ => String::new(),
    };
    CliError::new(format!(
        "sweetpad.toml declares {key} {}, which does not exist{hint}",
        declared.path().display()
    ))
    .kind(ErrorKind::TargetResolution)
}

/// Walk from `start` up toward the root, returning the first directory whose
/// discovery finds a container — so `sweetpad build` works from
/// `Sources/Feature/` like git/cargo/npm would. The walk stops at the git root
/// (a repository above this one must not donate its project) and at the
/// filesystem root.
///
/// The second value is the repository root the walk stopped at, which the
/// downward scan needs as its widest search boundary. It is `None` when the
/// walk ended without meeting a `.git` — scanning down from the filesystem
/// root is never something to do — and when a container turned up first, since
/// then the walk stopped before learning where the repository begins.
fn discover_walk_up(start: &Path) -> (Discovery, Option<PathBuf>) {
    let mut dir = start.to_path_buf();
    loop {
        let found = discover_all(&dir);
        if found.best().is_some() {
            return (found, None);
        }
        if dir.join(".git").exists() {
            return (found, Some(dir));
        }
        match dir.parent() {
            Some(parent) => dir = parent.to_path_buf(),
            None => return (found, None),
        }
    }
}

/// Auto-discovery: prefer a workspace, then a project, then a Swift package.
/// Mirrors how Xcode/xcodebuild pick a container. Deterministic: same-kind
/// siblings resolve to the alphabetically first (see [`Discovery::ambiguity`]).
#[must_use]
pub fn discover(dir: &Path) -> Option<Container> {
    discover_all(dir).best()
}

/// Everything discoverable in a directory, each kind sorted by name so the
/// pick never depends on `read_dir` order ([`sweetpad_lib::discover::Found`]).
#[derive(Debug, Default)]
pub struct Discovery(sweetpad_lib::discover::Found);

impl Discovery {
    /// The winning container: workspace > project > package, alphabetically
    /// first within a kind.
    #[must_use]
    pub fn best(&self) -> Option<Container> {
        use sweetpad_lib::discover::Kind;
        self.0.containers().next().map(|(kind, path)| match kind {
            Kind::Workspace => Container::Workspace(path.to_path_buf()),
            Kind::Project => Container::Project(path.to_path_buf()),
            Kind::Package => Container::SwiftPackage(path.to_path_buf()),
        })
    }

    /// A warning when the *winning kind* has several candidates — the pick is
    /// then a policy (alphabetical), not the user's intent.
    #[must_use]
    pub fn ambiguity(&self) -> Option<String> {
        let found = &self.0;
        let (kind, flag, candidates) = if found.workspaces.len() > 1 {
            ("workspaces", "--workspace", &found.workspaces)
        } else if found.workspaces.is_empty() && found.projects.len() > 1 {
            ("projects", "--project", &found.projects)
        } else {
            return None;
        };
        let names: Vec<String> = candidates
            .iter()
            .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
            .collect();
        Some(format!(
            "multiple {kind} here ({}); using {} — pass {flag} to disambiguate",
            names.join(", "),
            names.first().map(String::as_str).unwrap_or_default(),
        ))
    }
}

/// Collect every container in `dir`, sorted by file name within each kind.
fn discover_all(dir: &Path) -> Discovery {
    Discovery(sweetpad_lib::discover::in_dir(dir))
}

/// How far below a directory the downward scan looks. One level reaches the
/// layouts that motivate it at all (`ios/App.xcodeproj`,
/// `Sources/App.xcodeproj`), two reaches `apps/ios/App.xcodeproj`; past that
/// the cost and the odds of picking the wrong project both climb, and naming
/// the container in `sweetpad.toml` is the better answer.
const MAX_SCAN_DEPTH: usize = 2;

/// Search below `root`, breadth-first, returning one [`Discovery`] per
/// directory at the shallowest level that holds anything — a project one level
/// down beats three of them two levels down, the same "nearest wins" the
/// upward walk applies. More than one entry means directories tied at that
/// depth, which is the ambiguity no policy should silently resolve.
///
/// The walk is [`sweetpad_lib::discover::below`], the one the extension's
/// project picker takes: vendored trees (`Pods`, `node_modules`, …), dotted
/// directories and bundles are never entered, and neither is a symlink.
fn scan_down(root: &Path) -> Vec<Discovery> {
    let hits = sweetpad_lib::discover::below(root, MAX_SCAN_DEPTH);
    let Some(nearest) = hits.iter().map(|h| h.depth).filter(|&d| d > 0).min() else {
        return Vec::new();
    };
    hits.into_iter()
        .filter(|h| h.depth == nearest)
        .map(|h| Discovery(h.found))
        .collect()
}

/// Look below the working directory, then below the repository root — nearest
/// first, so standing next to one project doesn't surface every project in the
/// repository. The second sweep is what makes a command work from a sibling
/// directory (`App/Scripts/`) rather than only from the root above the
/// container.
/// Returns the hits alongside the directory they were found under, which the
/// caller needs to describe them: paths read relative to that base, and the
/// wording differs between "below where you are" and "elsewhere in the repo".
fn scan_below(cwd: &Path, repo_root: Option<&Path>) -> (Vec<Discovery>, PathBuf) {
    let hits = scan_down(cwd);
    if !hits.is_empty() {
        return (hits, cwd.to_path_buf());
    }
    match repo_root {
        Some(root) if root != cwd => (scan_down(root), root.to_path_buf()),
        _ => (Vec::new(), cwd.to_path_buf()),
    }
}

/// The error when nothing was found anywhere — the plain "no project here".
fn nothing_found() -> CliError {
    CliError::new(
        "no .xcworkspace, .xcodeproj, or Package.swift found in the current \
         directory, its ancestors, or below it (pass --workspace/--project)",
    )
    .kind(ErrorKind::TargetResolution)
}

/// The error when the scan found projects in several directories at the same
/// depth. Unlike same-kind siblings in the working directory, there's no
/// standing-here signal to justify a policy pick, so this lists what it found
/// and names both ways to settle it.
fn ambiguous_below(hits: &[Discovery], base: &Path, cwd: &Path) -> CliError {
    let mut candidates: Vec<String> = hits
        .iter()
        .filter_map(Discovery::best)
        .map(|c| relative_to(c.path(), base))
        .collect();
    candidates.sort();
    let where_ = if base == cwd {
        "below the current directory".to_string()
    } else {
        format!("in {}", relative_to(base, cwd))
    };
    CliError::new(format!(
        "several projects {where_} ({}) — pass --workspace/--project, or name \
         one in sweetpad.toml with 'project = \"…\"'",
        candidates.join(", ")
    ))
    .kind(ErrorKind::TargetResolution)
}

/// A path written relative to `base` when it sits under it, else in full — the
/// short form for the common case without ever printing something misleading.
fn relative_to(path: &Path, base: &Path) -> String {
    path.strip_prefix(base)
        .unwrap_or(path)
        .display()
        .to_string()
}

/// The fully resolved targeting for a command, after layering.
#[derive(Debug, Clone)]
pub struct Resolved {
    pub container: Container,
    pub scheme: Option<String>,
    /// The configuration from the layers that don't depend on the scheme
    /// (flag/env, config, sweetpad.toml). The remembered pick and the scheme's
    /// own configuration need the settled scheme, so
    /// [`settle_configuration`] adds them.
    pub configuration: Option<String>,
    pub destination: Option<String>,
    /// Whether this resolves the test action, whose configuration comes from
    /// the testing layers and the scheme's `TestAction`.
    pub testing: bool,
    /// A configuration chosen in the picker by [`settle_configuration`], for
    /// [`remember`] to save as this scheme's pick. Every other source is
    /// re-read on each run, so nothing else is saved.
    pub picked_configuration: Option<String>,
    /// SDK override (`--sdk` / config / `context select sdk`). `None` lets the
    /// destination imply it, which is the common case.
    pub sdk: Option<String>,
}

/// Apply the layered precedence (flag > config > state) for the soft targeting
/// values. Auto-discovery / interactive selection of a *specific* scheme or
/// destination is left to the individual commands (they know the candidate
/// lists); this folds the persisted layers into a starting point.
pub fn resolve(ctx: &Context) -> Result<Resolved, CliError> {
    let container = container(ctx)?;
    ctx.warn_if_project_stale(&container);
    let key = container.key();
    let cfg: Defaults = ctx.config.for_project(&key);
    let pf = ctx.project_file(&container);
    let st = ctx.state.projects.get(&key);

    let pick = |flag: &Option<String>,
                cfg: &Option<String>,
                project: &Option<String>,
                state: Option<&String>| {
        flag.clone()
            .or_else(|| cfg.clone())
            .or_else(|| project.clone())
            .or_else(|| state.cloned())
    };

    Ok(Resolved {
        scheme: pick(
            &ctx.targeting.scheme,
            &cfg.scheme,
            &pf.scheme,
            st.and_then(|s| s.scheme.as_ref()),
        ),
        configuration: ctx
            .targeting
            .configuration
            .clone()
            .or_else(|| cfg.configuration.clone())
            .or_else(|| pf.configuration.clone()),
        destination: pick(
            &ctx.targeting.destination,
            &cfg.destination,
            &pf.destination,
            st.and_then(|s| s.destination.as_ref()),
        ),
        testing: false,
        picked_configuration: None,
        sdk: pick(
            &ctx.targeting.sdk,
            &cfg.sdk,
            &pf.sdk,
            st.and_then(|s| s.sdk.as_ref()),
        ),
        container,
    })
}

/// Like [`resolve`], but for the test action. Layers, highest first:
///
/// ```text
/// flag > testing config > testing state > build config > build state
/// ```
///
/// So a testing override (config `[….testing]` or a `context select --testing`
/// pick) wins, and `test` otherwise follows the build selection — it diverges
/// only once you pin something test-specific.
pub fn resolve_testing(ctx: &Context) -> Result<Resolved, CliError> {
    let container = container(ctx)?;
    ctx.warn_if_project_stale(&container);
    let key = container.key();
    let cfg: Defaults = ctx.config.for_project(&key);
    let pf = ctx.project_file(&container);
    let st = ctx.state.projects.get(&key);

    let pick = |flag: &Option<String>,
                test_cfg: &Option<String>,
                test_project: &Option<String>,
                test_state: Option<&String>,
                build_cfg: &Option<String>,
                build_project: &Option<String>,
                build_state: Option<&String>| {
        flag.clone()
            .or_else(|| test_cfg.clone())
            .or_else(|| test_project.clone())
            .or_else(|| test_state.cloned())
            .or_else(|| build_cfg.clone())
            .or_else(|| build_project.clone())
            .or_else(|| build_state.cloned())
    };

    Ok(Resolved {
        scheme: pick(
            &ctx.targeting.scheme,
            &cfg.testing.scheme,
            &pf.testing.scheme,
            st.and_then(|s| s.testing.scheme.as_ref()),
            &cfg.scheme,
            &pf.scheme,
            st.and_then(|s| s.scheme.as_ref()),
        ),
        // Only the layers above the remembered testing pick: that pick, and
        // everything below it, needs the settled scheme (see
        // `configuration_layer`).
        configuration: ctx
            .targeting
            .configuration
            .clone()
            .or_else(|| cfg.testing.configuration.clone())
            .or_else(|| pf.testing.configuration.clone()),
        testing: true,
        picked_configuration: None,
        destination: pick(
            &ctx.targeting.destination,
            &cfg.testing.destination,
            &pf.testing.destination,
            st.and_then(|s| s.testing.destination.as_ref()),
            &cfg.destination,
            &pf.destination,
            st.and_then(|s| s.destination.as_ref()),
        ),
        // The testing context has no sdk of its own; follow the build layers.
        sdk: ctx
            .targeting
            .sdk
            .clone()
            .or_else(|| cfg.sdk.clone())
            .or_else(|| pf.sdk.clone())
            .or_else(|| st.and_then(|s| s.sdk.clone())),
        container,
    })
}

/// A `[….testing]` setting from the config file, else the committed
/// `sweetpad.toml`.
pub fn testing_setting<T>(
    ctx: &Context,
    container: &Container,
    pick: impl Fn(&crate::cli::config::TestingDefaults) -> Option<T>,
) -> Option<T> {
    pick(&ctx.config.for_project(&container.key()).testing)
        .or_else(|| pick(&ctx.project_file(container).testing))
}

/// The pinned default test target (config `[….testing] target`, then the
/// committed `sweetpad.toml`, then `context select target --testing`) —
/// `test run` narrows to it when no explicit `--only-testing` selector is
/// given.
#[must_use]
pub fn testing_target(ctx: &Context, container: &Container) -> Option<String> {
    testing_setting(ctx, container, |testing| testing.target.clone()).or_else(|| {
        ctx.state
            .projects
            .get(&container.key())
            .and_then(|s| s.testing.target.clone())
    })
}

/// Helper for commands: a value is required but unresolved, and we cannot
/// prompt (non-interactive). Produces the standard strict error, with a hint
/// matching how *this* value can actually be supplied — not every `what` has a
/// `--{what}` flag or a config key.
#[must_use]
pub fn missing(what: &str) -> CliError {
    let hint = match what {
        "scheme" | "configuration" | "destination" => {
            format!("pass --{what} or set it in config")
        }
        "simulator" => "name one (the TARGET argument, or --simulator where offered)".to_string(),
        "device" => "pass --device-id".to_string(),
        "project" => "pass --project".to_string(),
        _ => format!("specify the {what} explicitly"),
    };
    CliError::new(format!(
        "no {what} specified and the terminal is not interactive; {hint}"
    ))
    .kind(ErrorKind::TargetResolution)
}

/// The scheme set for a container, read without xcodebuild. Workspaces merge
/// member projects' schemes; bare projects use their own (file + autocreated)
/// set, both via the in-process pbxproj reader. Swift packages have no pbxproj,
/// so their schemes — the product names xcodebuild would synthesize — are read
/// straight from the manifest (`swift package dump-package`). Shared by every
/// command that needs to enumerate or pick a scheme.
pub fn schemes(container: &Container) -> Result<Vec<String>, CliError> {
    schemes_in(container, None)
}

fn schemes_in(container: &Container, derived_data: Option<&Path>) -> Result<Vec<String>, CliError> {
    match container {
        Container::Workspace(p) => sweetpad_lib::workspace::open(p)
            .map(|w| {
                let members = sweetpad_core::package_members::resolve_workspace_in(
                    &w,
                    &crate::cli::swiftpm::manifest_toolchain(),
                    derived_data,
                );
                w.merged_schemes_with_packages(&sweetpad_core::package_members::scheme_pairs(
                    &members,
                ))
            })
            .map_err(|e| CliError::new(format!("failed to read workspace {}: {e}", p.display()))),
        Container::Project(p) => sweetpad_lib::project::open(p)
            .map(|proj| {
                let members = sweetpad_core::package_members::resolve_project_in(
                    &proj,
                    &crate::cli::swiftpm::manifest_toolchain(),
                    derived_data,
                );
                proj.schemes_with_packages(&sweetpad_core::package_members::scheme_pairs(&members))
            })
            .map_err(|e| CliError::new(format!("failed to read project {}: {e}", p.display()))),
        // Swift packages have no pbxproj; derive schemes from the manifest
        // (this drives SPM build/test/run) — no xcodebuild needed.
        Container::SwiftPackage(_) => crate::cli::swiftpm::schemes(container),
    }
}

/// Scheme candidates from the selected build's package graph, including a
/// custom DerivedData location from the command tail or project config.
pub fn schemes_for_context(ctx: &Context, container: &Container) -> Result<Vec<String>, CliError> {
    schemes_in(container, context_derived_data(ctx, container).as_deref())
}

fn context_derived_data(ctx: &Context, container: &Container) -> Option<PathBuf> {
    ctx.derived_data_path.borrow().clone().or_else(|| {
        crate::cli::xcodebuild::command_line_settings(
            &ctx.project_file(container).xcodebuild.args,
            container,
        )
        .derived_data_path
    })
}

/// The scheme candidates readable from project files alone — everything
/// [`schemes`] returns except the products of the container's local SwiftPM
/// packages, which cost a `swift package dump-package` per package.
///
/// Only safe where a *shorter* list changes nothing: validating a name the
/// caller already has. A name missing here may still be a package product, so
/// a miss must escalate to [`schemes`] before it is reported as invalid — see
/// [`build_target`].
pub fn schemes_without_packages(container: &Container) -> Result<Vec<String>, CliError> {
    match container {
        Container::Workspace(p) => sweetpad_lib::workspace::open(p)
            .map(|w| w.merged_schemes())
            .map_err(|e| CliError::new(format!("failed to read workspace {}: {e}", p.display()))),
        Container::Project(p) => sweetpad_lib::project::open(p)
            .map(|proj| proj.schemes)
            .map_err(|e| CliError::new(format!("failed to read project {}: {e}", p.display()))),
        Container::SwiftPackage(_) => schemes(container),
    }
}

/// The build configuration names for a container — the candidates for picking a
/// configuration. Workspaces merge member projects' configurations (like
/// schemes); bare projects use their own. Swift packages have no Xcode
/// configurations, so expose the Debug/Release pair SwiftPM maps to its
/// `--configuration` (see [`crate::cli::swiftpm::configuration_arg`]).
pub fn configurations(container: &Container) -> Result<Vec<String>, CliError> {
    match container {
        Container::Workspace(p) => sweetpad_lib::workspace::open(p)
            .map(|w| w.merged_configurations())
            .map_err(|e| CliError::new(format!("failed to read workspace {}: {e}", p.display()))),
        Container::Project(p) => sweetpad_lib::project::open(p)
            .map(|proj| proj.configurations)
            .map_err(|e| CliError::new(format!("failed to read project {}: {e}", p.display()))),
        Container::SwiftPackage(_) => Ok(vec!["Debug".to_string(), "Release".to_string()]),
    }
}

/// Resolve a required choice: return `current` if set, auto-pick when there's
/// exactly one candidate, prompt interactively when stdout is a TTY, else error
/// strictly. Used to settle the scheme/destination when a command needs one.
pub fn choose(
    ctx: &Context,
    what: &str,
    current: Option<String>,
    candidates: &[String],
) -> Result<String, CliError> {
    if let Some(c) = current {
        return Ok(c);
    }
    match candidates.len() {
        0 => Err(CliError::new(format!("no {what} available")).kind(ErrorKind::TargetResolution)),
        1 => Ok(candidates[0].clone()),
        _ if ctx.out.is_interactive() => {
            prompt_choice(what, candidates, ctx.out.use_color_stderr())
        }
        _ => Err(missing(what)),
    }
}

/// Pick a single simulator for the side-effecting `simulator`/`app` actions.
/// An explicit `target` (UDID or name) wins; otherwise prefer the booted one
/// when exactly one is booted, prompt among the booted set when several are,
/// and fall back to the full list (auto-pick/​prompt/​strict-error via
/// [`choose`]) when none are booted. Shared so simulator subcommands and
/// `app open-url` resolve a sim the same way.
///
/// `how` spells the way *this* command names a simulator — a positional for the
/// `simulator` verbs, `--simulator` for `app open-url` — because a failure that
/// can't be resolved interactively has to name an argument the caller actually
/// has.
pub fn select_simulator<'a>(
    ctx: &Context,
    sims: &'a [crate::cli::simctl::Simulator],
    target: Option<&str>,
    how: &str,
) -> Result<&'a crate::cli::simctl::Simulator, CliError> {
    use crate::cli::simctl::Simulator;

    if let Some(t) = target {
        return crate::cli::simctl::find(sims, t).ok_or_else(|| {
            CliError::new(format!("no simulator matching {t:?}")).kind(ErrorKind::TargetResolution)
        });
    }

    let booted: Vec<&Simulator> = sims.iter().filter(|s| s.is_booted()).collect();
    if booted.len() == 1 {
        return Ok(booted[0]);
    }

    // Prompt among the booted set when several are running, else the full list.
    let from_booted = booted.len() > 1;
    let pool: Vec<&Simulator> = if from_booted {
        booted
    } else {
        sims.iter().collect()
    };
    // Disambiguate identical labels (same name + OS clones) and map the choice
    // back by position — matching on the label string alone would silently act
    // on the *first* twin no matter which row the user picked.
    let mut labels: Vec<String> = pool.iter().map(|s| s.label()).collect();
    disambiguate_labels(&mut labels, &pool);
    if labels.len() > 1 && !ctx.out.is_interactive() {
        return Err(ambiguous_simulator(&labels, from_booted, how));
    }
    let chosen = choose(ctx, "simulator", None, &labels)?;
    labels
        .iter()
        .position(|l| *l == chosen)
        .map(|i| pool[i])
        .ok_or_else(|| CliError::new("simulator not found").kind(ErrorKind::TargetResolution))
}

/// [`select_simulator`], meaning the simulator created for this checkout where
/// there is one (§9z), as `--on` does: by the usual one's name, and as the
/// default. A UDID or a created simulator's full name is taken literally.
pub fn select_own_simulator(
    ctx: &Context,
    sims: &[crate::cli::simctl::Simulator],
    target: Option<&str>,
    how: &str,
) -> Result<crate::cli::simctl::Simulator, CliError> {
    let key = container_silently(ctx).map_or_else(
        || {
            let cwd = std::env::current_dir().unwrap_or_default();
            cwd.to_string_lossy().into_owned()
        },
        |c| c.key(),
    );
    let (mine, usual) = without_created(ctx, &key, sims);
    let named = target.and_then(|t| crate::cli::simctl::find(sims, t));
    if let Some(s) = named
        && (target.is_some_and(|t| t.eq_ignore_ascii_case(&s.udid)) || !usual.contains(s))
    {
        return Ok(s.clone());
    }
    let mut booted = mine.iter().filter(|s| s.is_booted());
    if target.is_none()
        && let (Some(own), None) = (booted.next(), booted.next())
    {
        return Ok(own.clone());
    }
    let sim = select_simulator(ctx, &usual, target, how)?;
    Ok(crate::cli::sim_hold::own_copy(ctx, &key, sims, sim).unwrap_or_else(|| sim.clone()))
}

/// The error for "several simulators fit and nobody can be asked". Naming the
/// candidates is the point: "defaults to the booted one" holds right up until
/// two are booted, and without the count that reads as the command being
/// broken rather than as the choice being genuinely ambiguous.
fn ambiguous_simulator(labels: &[String], booted: bool, how: &str) -> CliError {
    const SHOWN: usize = 4;
    let listed = labels
        .iter()
        .take(SHOWN)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    let more = labels.len().saturating_sub(SHOWN);
    let more = if more > 0 {
        format!(", and {more} more")
    } else {
        String::new()
    };
    let what = if booted {
        format!("{} simulators are booted ({listed}{more})", labels.len())
    } else {
        format!(
            "no simulator is booted, and {} are available ({listed}{more})",
            labels.len()
        )
    };
    CliError::new(format!("{what}; name one with {how}")).kind(ErrorKind::TargetResolution)
}

/// A resolved `--on` reference: the concrete run target plus its ready
/// `-destination` specifier.
#[derive(Debug, Clone)]
pub enum OnTarget {
    Mac,
    Simulator { udid: String, specifier: String },
    Device { udid: String, specifier: String },
}

impl OnTarget {
    /// The raw `-destination` specifier for this target.
    #[must_use]
    pub fn specifier(&self) -> String {
        match self {
            OnTarget::Mac => "platform=macOS".to_string(),
            OnTarget::Simulator { specifier, .. } | OnTarget::Device { specifier, .. } => {
                specifier.clone()
            }
        }
    }
}

/// Whether an `--on` reference resolves to the Mac — the one target that
/// needs no simulator list, checked *before* spawning `simctl` so
/// `--on mac` works on a CLT-only host (and costs no wasted spawn anywhere).
#[must_use]
pub fn on_is_mac(ctx: &Context, key: &str, reference: &str) -> bool {
    let alias = ctx
        .state
        .projects
        .get(key)
        .and_then(|s| s.destination_aliases.get(reference))
        .cloned();
    let lower = alias.as_deref().unwrap_or(reference).to_ascii_lowercase();
    lower == "mac" || lower == "macos"
}

/// Resolve a human `--on` reference against the live device lists —
/// xcodebuild's raw specifier grammar stays the `--destination` escape hatch.
/// Accepted forms:
///
/// - `mac`/`macos` — the local Mac
/// - `booted` — the booted simulator (most-used first when several are up)
/// - `device` — the sole connected physical device
/// - `ios`/`watchos`/`tvos`/`visionos` — the newest matching simulator,
///   most-used-first tiebreak
/// - a UDID — that simulator or device
/// - anything else — a name match over simulators and connected devices: an
///   exact (case-insensitive) name wins outright, simulators before devices;
///   otherwise a substring match over simulators (booted, then newest OS,
///   then most-used), falling back to a substring-matched device.
///
/// `sims` is the caller's `simctl list` — passed in so one listing serves
/// resolution, usage tracking, and display.
#[allow(clippy::too_many_lines)] // one linear match ladder per reference form
pub fn resolve_on(
    ctx: &Context,
    key: &str,
    reference: &str,
    sims: &[crate::cli::simctl::Simulator],
) -> Result<OnTarget, CliError> {
    // A named alias (`context alias work-phone <UDID>`) substitutes its stored
    // reference up front — resolved once, so an alias can't point at another.
    let alias = ctx
        .state
        .projects
        .get(key)
        .and_then(|s| s.destination_aliases.get(reference))
        .cloned();
    let reference = alias.as_deref().unwrap_or(reference);
    let lower = reference.to_ascii_lowercase();
    if lower == "mac" || lower == "macos" {
        return Ok(OnTarget::Mac);
    }

    let usage = ctx
        .state
        .projects
        .get(key)
        .map(|s| s.destination_usage.clone())
        .unwrap_or_default();
    let used = |udid: &str| usage.get(udid).copied().unwrap_or(0);
    let exact_sim = |s: &crate::cli::simctl::Simulator| OnTarget::Simulator {
        udid: s.udid.clone(),
        specifier: s.destination(),
    };
    // A UDID names one simulator outright, and nothing stands in for it.
    if let Some(s) = sims.iter().find(|s| s.udid.eq_ignore_ascii_case(reference)) {
        return Ok(exact_sim(s));
    }
    // Every other form means the simulator this checkout uses, which is the
    // one created for it where there is one (§9z).
    let sim_target = |s: &crate::cli::simctl::Simulator| {
        exact_sim(
            crate::cli::sim_hold::own_copy(ctx, key, sims, s)
                .as_ref()
                .unwrap_or(s),
        )
    };
    let all = sims;
    let (mine, sims) = without_created(ctx, key, sims);

    if lower == "booted" {
        let mut booted: Vec<&crate::cli::simctl::Simulator> =
            sims.iter().chain(&mine).filter(|s| s.is_booted()).collect();
        booted.sort_by_key(|s| std::cmp::Reverse(used(&s.udid)));
        return booted.first().map(|s| sim_target(s)).ok_or_else(|| {
            CliError::new("--on booted: no simulator is booted").kind(ErrorKind::TargetResolution)
        });
    }

    if lower == "device" {
        let devices = crate::cli::devicectl::list()?;
        return match devices.as_slice() {
            [] => Err(
                CliError::new("--on device: no physical device is connected")
                    .kind(ErrorKind::TargetResolution),
            ),
            [dev] => Ok(device_target(dev)),
            many => Err(CliError::new(format!(
                "--on device is ambiguous — connected: {}; name one",
                many.iter()
                    .map(crate::cli::devicectl::Device::label)
                    .collect::<Vec<_>>()
                    .join(", ")
            ))
            .kind(ErrorKind::TargetResolution)),
        };
    }

    // Platform words: the newest matching simulator, most-used first among
    // equals.
    if let Some(platform) = platform_word(&lower).and_then(Platform::simulator_for_os) {
        let mut candidates: Vec<&crate::cli::simctl::Simulator> = sims
            .iter()
            .filter(|s| {
                platform.matches_os(&s.os)
                    && (lower != "ipad" || s.name.to_ascii_lowercase().contains("ipad"))
                    && (lower != "iphone" || s.name.to_ascii_lowercase().contains("iphone"))
            })
            .collect();
        candidates.sort_by(|a, b| {
            version_key(&b.os_version)
                .cmp(&version_key(&a.os_version))
                .then_with(|| used(&b.udid).cmp(&used(&a.udid)))
        });
        return candidates.first().map(|s| sim_target(s)).ok_or_else(|| {
            CliError::new(format!("--on {reference}: no matching simulator"))
                .kind(ErrorKind::TargetResolution)
        });
    }

    // A created simulator answers to its full name.
    if let Some(s) = all
        .iter()
        .find(|s| s.name.eq_ignore_ascii_case(reference))
        .filter(|s| !sims.iter().any(|kept| kept.udid == s.udid))
    {
        return Ok(exact_sim(s));
    }
    let devices = if cfg!(target_os = "macos") {
        crate::cli::devicectl::list().unwrap_or_default()
    } else {
        crate::cli::devicectl::list()?
    };
    if let Some(d) = devices
        .iter()
        .find(|d| d.udid.eq_ignore_ascii_case(reference))
    {
        return Ok(device_target(d));
    }

    // Name match over simulators + devices. Exactness outranks the
    // sims-before-devices policy: a device the user named outright must not
    // lose to a simulator that merely contains the reference.
    let matches_name = |name: &str| name.to_ascii_lowercase().contains(&lower);
    let exact_sims: Vec<&crate::cli::simctl::Simulator> = sims
        .iter()
        .filter(|s| s.name.eq_ignore_ascii_case(reference))
        .collect();
    if exact_sims.is_empty()
        && let Some(d) = devices
            .iter()
            .find(|d| d.name.eq_ignore_ascii_case(reference))
    {
        return Ok(device_target(d));
    }
    let mut candidates: Vec<&crate::cli::simctl::Simulator> = if exact_sims.is_empty() {
        sims.iter().filter(|s| matches_name(&s.name)).collect()
    } else {
        exact_sims
    };
    // A substring-matched physical device wins only when no simulator matches
    // at all — simulators are the common daily target.
    if candidates.is_empty()
        && let Some(d) = devices.iter().find(|d| matches_name(&d.name))
    {
        return Ok(device_target(d));
    }
    candidates.sort_by(|a, b| {
        b.is_booted()
            .cmp(&a.is_booted())
            .then_with(|| version_key(&b.os_version).cmp(&version_key(&a.os_version)))
            .then_with(|| used(&b.udid).cmp(&used(&a.udid)))
    });
    match candidates.as_slice() {
        [] => {
            let known: Vec<String> = sims.iter().map(|s| s.name.clone()).collect();
            let mut names: Vec<String> = known;
            names.extend(devices.iter().map(|d| d.name.clone()));
            names.sort();
            names.dedup();
            Err(CliError::new(format!(
                "--on {reference:?} matches nothing (try one of: {})",
                names.join(", ")
            ))
            .kind(ErrorKind::TargetResolution))
        }
        [one] => Ok(sim_target(one)),
        several => {
            // Distinct names → genuinely ambiguous; same name across OS
            // versions → the sort already put the newest/booted first.
            let mut names: Vec<&str> = several.iter().map(|s| s.name.as_str()).collect();
            names.dedup();
            if names.len() > 1 {
                Err(CliError::new(format!(
                    "--on {reference:?} is ambiguous ({}) — be more specific",
                    several
                        .iter()
                        .map(|s| s.label())
                        .collect::<Vec<_>>()
                        .join(", ")
                ))
                .kind(ErrorKind::TargetResolution))
            } else {
                Ok(sim_target(several[0]))
            }
        }
    }
}

/// The simulators this checkout had created, and `sims` without any that
/// sweetpad created. Named like the simulator they stand in for, those would
/// otherwise make every short name ambiguous.
fn without_created(
    ctx: &Context,
    key: &str,
    sims: &[crate::cli::simctl::Simulator],
) -> (
    Vec<crate::cli::simctl::Simulator>,
    Vec<crate::cli::simctl::Simulator>,
) {
    let created = crate::cli::sim_hold::created();
    if created.is_empty() {
        return (Vec::new(), sims.to_vec());
    }
    let own = crate::cli::sim_hold::created_for_checkout(ctx, key);
    let mine = sims.iter().filter(|s| own.contains(&s.udid));
    let usual = sims.iter().filter(|s| !created.contains(&s.udid));
    (mine.cloned().collect(), usual.cloned().collect())
}

/// `destination` pointed at the simulator created for this checkout in place
/// of the one it names, when there is one and the destination wasn't typed
/// with a UDID (§9z).
pub(crate) fn own_destination(ctx: &Context, key: &str, destination: String) -> String {
    if !cfg!(target_os = "macos") || crate::cli::sim_hold::created_for_checkout(ctx, key).is_empty()
    {
        return destination;
    }
    let spec = DestinationSpec::parse(&destination);
    let typed_udid = spec
        .id
        .as_deref()
        .is_some_and(|id| crate::cli::sim_hold::named_exactly(ctx, key, id));
    if typed_udid || spec.is_macos() || spec.is_device() {
        return destination;
    }
    let Ok(sims) = crate::cli::simctl::list() else {
        return destination;
    };
    simulator_named(&sims, &spec)
        .and_then(|base| crate::cli::sim_hold::own_copy(ctx, key, &sims, base))
        .map_or(destination, |own| own.destination())
}

/// The simulator a destination specifier names, by `id=` or by `name=`.
pub(crate) fn simulator_named<'a>(
    sims: &'a [crate::cli::simctl::Simulator],
    spec: &DestinationSpec,
) -> Option<&'a crate::cli::simctl::Simulator> {
    match &spec.id {
        Some(id) => sims.iter().find(|s| s.udid.eq_ignore_ascii_case(id)),
        None => sweetpad_core::devices::simctl::find_named(sims, spec),
    }
}

/// The OS family a platform word names, ignoring case: `mac`/`macos`,
/// `ios`/`iphone`/`ipad`, `watchos`, `tvos`, `visionos`/`xros`. `--on` reads
/// it as the newest simulator of the family, `archive --on` as the family's
/// generic device platform.
pub(crate) fn platform_word(word: &str) -> Option<&'static str> {
    Some(match word.to_ascii_lowercase().as_str() {
        "mac" | "macos" => "macOS",
        "ios" | "iphone" | "ipad" => "iOS",
        "watchos" => "watchOS",
        "tvos" => "tvOS",
        "visionos" | "xros" => "visionOS",
        _ => return None,
    })
}

fn device_target(dev: &crate::cli::devicectl::Device) -> OnTarget {
    OnTarget::Device {
        udid: dev.udid.clone(),
        specifier: dev.destination(),
    }
}

/// A fully-settled build target: the three things `xcodebuild` always needs.
#[derive(Debug, Clone)]
pub struct BuildTarget {
    pub scheme: String,
    pub configuration: String,
    /// Raw `-destination` specifier (e.g. `platform=iOS Simulator,id=<udid>`).
    pub destination: String,
}

/// Settle the scheme and configuration a build needs, the first two parts of
/// [`build_target`].
fn settle_scheme_and_configuration(
    ctx: &mut Context,
    resolved: &mut Resolved,
    track: bool,
) -> Result<(String, String), CliError> {
    // Enumerating a workspace's local packages means evaluating each
    // `Package.swift`, which is far slower than reading project files. A
    // scheme already settled by flag/config/memory usually appears in the
    // cheap list, so check that first and pay for the manifests only when the
    // answer could still change: an unrecognized name (it may be a package
    // product) or no name at all (the picker — and `choose`'s single-candidate
    // auto-pick — need the complete list).
    let mut candidates = schemes_without_packages(&resolved.container)?;
    let settled_and_known = resolved
        .scheme
        .as_ref()
        .is_some_and(|s| candidates.iter().any(|c| c == s));
    if !settled_and_known {
        candidates = schemes_for_context(ctx, &resolved.container)?;
    }
    let scheme = settle_scheme(ctx, resolved, &candidates, track)?;
    let configuration = settle_configuration(ctx, resolved, Some(&scheme), track)?;
    Ok((scheme, configuration))
}

/// [`build_target`] for a build that looks up no simulator or device: Swift
/// Build takes the destination as a platform, and off macOS there is nothing
/// to look up. The destination is the one settled by flag, config or memory,
/// and otherwise a generic one for the scheme's platform.
pub fn build_target_without_devices(
    ctx: &mut Context,
    resolved: &mut Resolved,
    track: bool,
) -> Result<BuildTarget, CliError> {
    let (scheme, configuration) = settle_scheme_and_configuration(ctx, resolved, track)?;
    reject_on_destination_conflict(ctx)?;
    let destination = if let Some(reference) = ctx.targeting.on.clone() {
        resolve_on(ctx, &resolved.container.key(), &reference, &[])?.specifier()
    } else if let Some(destination) = resolved.destination.clone() {
        destination
    } else {
        SupportedPlatforms::resolve(resolved.container.path(), &scheme, &configuration)
            .and_then(|p| p.generic_destination())
            .unwrap_or("generic/platform=iOS")
            .to_string()
    };
    Ok(BuildTarget {
        scheme,
        configuration,
        destination,
    })
}

/// Settle a complete build target from the layered resolution, falling back to
/// interactive pickers (scheme from the project, destination from `simctl`)
/// when a TTY is available. An explicitly-requested scheme or configuration is
/// validated against the project's candidates with a did-you-mean hint, so a
/// typo dies here instead of deep inside xcodebuild; a *remembered* value that
/// no longer exists is cleared and re-resolved instead of failing forever.
/// `track` gates every state write on this path — the stale-value clears and
/// the picker's usage/recents bookkeeping — so a dry run (`--show-command`)
/// never mutates state. Recovery clears the stale field on `resolved` too, so
/// the caller's `remember` treats the fresh pick as picker-sourced and
/// persists it.
pub fn build_target(
    ctx: &mut Context,
    resolved: &mut Resolved,
    track: bool,
) -> Result<BuildTarget, CliError> {
    let (scheme, configuration) = settle_scheme_and_configuration(ctx, resolved, track)?;

    let key = resolved.container.key();
    // An explicit `--on` reference outranks every persisted destination layer
    // (it's a flag); the resolved simulator's usage is bumped so it floats in
    // future pickers, but — per the picker-sourced-only rule — it is never
    // written as the remembered destination itself (callers gate `remember`'s
    // destination on `--on` being absent).
    reject_on_destination_conflict(ctx)?;
    let destination = if let Some(reference) = ctx.targeting.on.clone() {
        if on_is_mac(ctx, &key, &reference) {
            // No simulator involved — don't require a working simctl.
            OnTarget::Mac.specifier()
        } else {
            let sims = crate::cli::simctl::list()?;
            let target = resolve_on(ctx, &key, &reference, &sims)?;
            if track
                && let OnTarget::Simulator { udid, .. } = &target
                && let Some(sim) = sims.iter().find(|s| &s.udid == udid)
            {
                track_destination(&mut ctx.state, &key, sim);
                let _ = ctx.state.save();
            }
            target.specifier()
        }
    } else if let Some(d) = resolved.destination.clone() {
        // A remembered simulator can be deleted under its pin (Xcode/runtime
        // updates do this routinely) — recover like a stale scheme instead of
        // failing every plain build on xcodebuild's cryptic no-match error.
        match refresh_stale_destination(ctx, resolved, &key, &d, &scheme, &configuration, track)? {
            Some(fresh) => fresh,
            None => with_platform(d),
        }
    } else {
        pick_destination_for(ctx, resolved, &scheme, &configuration, track)?
    };

    Ok(BuildTarget {
        scheme,
        configuration,
        destination,
    })
}

/// Settle the scheme: validate an explicit/remembered value against the
/// project's schemes, recovering from a stale *remembered* one (see
/// [`recover_stale_scheme`]), then auto-pick/prompt via [`choose`]. Every command
/// that settles a scheme goes through here so the recovery can't be missing
/// on one of them.
pub(crate) fn settle_scheme(
    ctx: &mut Context,
    resolved: &mut Resolved,
    candidates: &[String],
    track: bool,
) -> Result<String, CliError> {
    if let Some(s) = resolved.scheme.clone()
        && let Err(err) = validate_choice("scheme", &s, candidates)
    {
        // The recovered layer replaces the stale value on `resolved` itself:
        // `None` drops to the picker below *and* marks the field
        // picker-sourced for `remember`.
        resolved.scheme = recover_stale_scheme(ctx, &resolved.container, &s, err, track)?;
        if let Some(higher) = &resolved.scheme {
            validate_choice("scheme", higher, candidates)?;
        }
    }
    if resolved.scheme.is_none() && candidates.len() > 1 && !ctx.out.is_interactive() {
        let last = crate::cli::xcodebuild::last_build_scheme(&resolved.container);
        return Err(missing_scheme(last.as_deref(), candidates));
    }
    choose(ctx, "scheme", resolved.scheme.clone(), candidates)
}

/// The strict error for a scheme nobody named when several fit. A typed
/// `--scheme` is not remembered (§5), so the command after a `build --scheme X`
/// is where this bites: when the last build's scheme is one of `candidates`,
/// the error names it; otherwise it lists them. Either way it names the two
/// ways to supply one.
fn missing_scheme(last_build: Option<&str>, candidates: &[String]) -> CliError {
    const SHOWN: usize = 5;
    let quote = |s: &str| {
        if s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.+".contains(c))
        {
            s.to_string()
        } else {
            format!("\"{}\"", s.replace('"', "\\\""))
        }
    };
    let hint = if let Some(scheme) = last_build.filter(|s| candidates.iter().any(|c| c == s)) {
        let scheme = quote(scheme);
        format!(
            "the last build used '--scheme {scheme}': pass it again, or run \
             'sweetpad context set scheme {scheme}' to remember it"
        )
    } else {
        let listed: Vec<String> = candidates.iter().take(SHOWN).map(|s| quote(s)).collect();
        let more = match candidates.len().saturating_sub(SHOWN) {
            0 => String::new(),
            n => format!(" and {n} more"),
        };
        format!(
            "pass --scheme with one of {}{more}, or run 'sweetpad context set scheme <name>' \
             to remember one",
            listed.join(", ")
        )
    };
    CliError::new(format!(
        "no scheme specified and the terminal is not interactive; {hint}"
    ))
    .kind(ErrorKind::TargetResolution)
}

/// Where a configuration from the layers comes from, as `status` and
/// `context show` label it.
pub type ConfigurationSource = &'static str;

/// Every configuration the layers name for `scheme`, highest first:
///
/// ```text
/// build:   flag > config > sweetpad.toml > remembered for the scheme
/// testing: flag > testing config > testing sweetpad.toml > testing remembered
///          > build config > build sweetpad.toml > build remembered
/// ```
///
/// The scheme's own configuration comes after all of these
/// ([`scheme_configuration`]). Remembered picks are kept per scheme, so with no
/// scheme there is none to read.
#[must_use]
pub fn configuration_layers(
    ctx: &Context,
    container: &Container,
    scheme: Option<&str>,
    testing: bool,
) -> Vec<(String, ConfigurationSource)> {
    let key = container.key();
    let cfg = ctx.config.for_project(&key);
    let pf = ctx.project_file(container);
    let st = ctx.state.projects.get(&key);
    let remembered = |picks: Option<&BTreeMap<String, String>>| {
        scheme.and_then(|s| picks.and_then(|p| p.get(s)).cloned())
    };
    let mut layers = vec![(ctx.targeting.configuration.clone(), "flag/env")];
    if testing {
        layers.push((cfg.testing.configuration.clone(), "config"));
        layers.push((pf.testing.configuration.clone(), "sweetpad.toml"));
        layers.push((
            remembered(st.map(|s| &s.testing.configurations)),
            "remembered",
        ));
        layers.push((cfg.configuration.clone(), "build config"));
        layers.push((pf.configuration.clone(), "build sweetpad.toml"));
        layers.push((
            remembered(st.map(|s| &s.configurations)),
            "build remembered",
        ));
    } else {
        layers.push((cfg.configuration.clone(), "config"));
        layers.push((pf.configuration.clone(), "sweetpad.toml"));
        layers.push((remembered(st.map(|s| &s.configurations)), "remembered"));
    }
    layers
        .into_iter()
        .filter_map(|(value, source)| value.map(|v| (v, source)))
        .collect()
}

/// The highest of [`configuration_layers`], the one a build uses when it is
/// valid.
#[must_use]
pub fn configuration_layer(
    ctx: &Context,
    container: &Container,
    scheme: Option<&str>,
    testing: bool,
) -> Option<(String, ConfigurationSource)> {
    configuration_layers(ctx, container, scheme, testing)
        .into_iter()
        .next()
}

pub use sweetpad_core::app_locator::SchemeAction;

fn scheme_action(testing: bool) -> SchemeAction {
    if testing {
        SchemeAction::Test
    } else {
        SchemeAction::Launch
    }
}

/// Read action defaults from the same package graph used for scheme validation.
pub fn scheme_configuration(
    ctx: &Context,
    container: &Container,
    scheme: &str,
    action: SchemeAction,
) -> Option<String> {
    sweetpad_core::app_locator::scheme_configuration_in(
        container.path(),
        scheme,
        action,
        context_derived_data(ctx, container).as_deref(),
    )
}

/// The configuration a build of `scheme` would use without prompting, and its
/// source: [`configuration_layer`], then the scheme's own (`scheme`), then
/// `Debug` when the project has one (`default`). `(None, "")` means the
/// picker would ask. For `status` and `context show`; it doesn't validate the
/// layers the way [`settle_configuration`] does.
#[must_use]
pub fn effective_configuration(
    ctx: &Context,
    container: &Container,
    scheme: Option<&str>,
    testing: bool,
) -> (Option<String>, ConfigurationSource) {
    if let Some((c, source)) = configuration_layer(ctx, container, scheme, testing) {
        return (Some(c), source);
    }
    if !matches!(container, Container::SwiftPackage(_))
        && let Some(c) =
            scheme.and_then(|s| scheme_configuration(ctx, container, s, scheme_action(testing)))
    {
        return (Some(c), "scheme");
    }
    let has_debug = configurations(container)
        .map(|c| c.is_empty() || c.iter().any(|x| x == "Debug"))
        .unwrap_or(true);
    if has_debug {
        (Some("Debug".to_string()), "default")
    } else {
        (None, "")
    }
}

/// The project's `defaultConfigurationName` (Xcode's "Use … for command-line
/// builds"), which the configuration picker lists first. Only a hint: Xcode's
/// templates set it to Release, and xcodebuild ignores it whenever a scheme is
/// given.
fn project_default_configuration(container: &Container) -> Option<String> {
    match container {
        Container::Workspace(p) => sweetpad_lib::workspace::open(p)
            .ok()?
            .default_configuration(),
        Container::Project(p) => sweetpad_lib::project::open(p).ok()?.default_configuration,
        Container::SwiftPackage(_) => None,
    }
}

/// Settle the build configuration for `scheme`: the layers of
/// [`configuration_layer`], then the scheme's own ([`scheme_configuration`]),
/// then `Debug` when the project has one, else the picker — whose answer
/// `remember` saves for this scheme. Values are validated against the
/// project's configurations: a stale *remembered* pick is cleared (under
/// `track`) and the next layer used; a stale flag or config value is the
/// user's to fix and fails. Swift packages skip validation (SwiftPM maps any
/// name onto debug/release itself) and have no scheme layers.
pub fn settle_configuration(
    ctx: &mut Context,
    resolved: &mut Resolved,
    scheme: Option<&str>,
    track: bool,
) -> Result<String, CliError> {
    if matches!(resolved.container, Container::SwiftPackage(_)) {
        let c = configuration_layer(ctx, &resolved.container, None, resolved.testing)
            .map_or_else(|| "Debug".to_string(), |(c, _)| c);
        // SwiftPM knows debug and release; any other name silently maps to
        // debug in `configuration_arg` — say so instead of quietly building
        // something the user didn't ask for.
        if !c.eq_ignore_ascii_case("debug") && !c.eq_ignore_ascii_case("release") {
            ctx.out.warn(&format!(
                "Swift packages build debug or release; {c:?} maps to debug"
            ));
        }
        return Ok(c);
    }
    // Candidate enumeration is advisory: if the project can't be read here the
    // build command itself will surface that, so fall back to the old behavior.
    let candidates = configurations(&resolved.container).unwrap_or_default();
    for (c, source) in configuration_layers(ctx, &resolved.container, scheme, resolved.testing) {
        let Err(err) = validate_choice("configuration", &c, &candidates) else {
            return Ok(c);
        };
        // Remembered picks are the only layer the project can change under:
        // flags and config are the user's to fix.
        let Some(scheme) = scheme.filter(|_| source.ends_with("remembered")) else {
            return Err(err);
        };
        let testing_pick = resolved.testing && source == "remembered";
        forget_stale_configuration(ctx, &resolved.container, scheme, &c, testing_pick, track);
    }
    if let Some(c) = scheme.and_then(|s| {
        scheme_configuration(ctx, &resolved.container, s, scheme_action(resolved.testing))
    }) {
        return Ok(c);
    }
    if candidates.is_empty() || candidates.iter().any(|c| c == "Debug") {
        return Ok("Debug".to_string());
    }
    // The project's command-line default goes first, so it is the picker's
    // highlighted row.
    let mut ordered = candidates;
    if let Some(default) = project_default_configuration(&resolved.container)
        && let Some(at) = ordered.iter().position(|c| *c == default)
    {
        let first = ordered.remove(at);
        ordered.insert(0, first);
    }
    let picked = choose(ctx, "configuration", None, &ordered)?;
    resolved.picked_configuration = Some(picked.clone());
    Ok(picked)
}

/// Clear a remembered configuration pick the project no longer has, from the
/// testing picks or the build ones, and warn. A preview (`track: false`) only
/// warns.
fn forget_stale_configuration(
    ctx: &mut Context,
    container: &Container,
    scheme: &str,
    value: &str,
    testing: bool,
    track: bool,
) {
    if !track {
        ctx.out.warn(&format!(
            "the remembered configuration {value:?} for scheme {scheme:?} no longer exists in \
             the project — ignoring it for this preview (a real run clears it)"
        ));
        return;
    }
    let entry = ctx.state.project_mut(&container.key());
    if testing {
        entry.testing.configurations.remove(scheme);
    } else {
        entry.configurations.remove(scheme);
    }
    let _ = ctx.state.save();
    let testing_flag = if testing { " --testing" } else { "" };
    ctx.out.warn(&format!(
        "the remembered configuration {value:?} for scheme {scheme:?} no longer exists in the \
         project — cleared it ('sweetpad context remove configuration{testing_flag}' does this \
         by hand)"
    ));
}

/// Recovery for a scheme that failed validation: when it came from *remembered
/// state* (the project changed under a stale pick), clear it, warn with the
/// provenance, and hand back the layer above it (flag/config/sweetpad.toml) —
/// `None` drops the caller to its auto-pick/prompt path. A failing value from
/// any other layer re-raises `err` untouched: flags and config are the user's
/// to fix. `track: false` (a dry run) recovers without persisting the clear.
/// Configurations recover in [`settle_configuration`], since their picks are
/// kept per scheme.
fn recover_stale_scheme(
    ctx: &mut Context,
    container: &Container,
    value: &str,
    err: CliError,
    track: bool,
) -> Result<Option<String>, CliError> {
    let key = container.key();
    // The stale value may live in the build state, the testing state
    // (`context select … --testing`), or both — `resolve_testing` reads both
    // layers, so recovery must clear whichever one(s) hold it, or a stale
    // testing pick fails every `sweetpad test` forever.
    let st = ctx.state.projects.get(&key);
    let build_match = st.and_then(|p| p.scheme.as_deref()) == Some(value);
    let testing_match = st.and_then(|p| p.testing.scheme.as_deref()) == Some(value);
    if !build_match && !testing_match {
        return Err(err);
    }
    let flag = ctx.targeting.scheme.clone();
    if flag.as_deref() == Some(value) {
        // The flag independently names the same bad value — blame the flag.
        return Err(err);
    }
    // A preview (`--show-command`) must not mutate the remembered state, so the
    // clear is gated on `track`; the warning still fires either way.
    if track {
        let entry = ctx.state.project_mut(&key);
        if build_match {
            entry.scheme = None;
        }
        if testing_match {
            entry.testing.scheme = None;
        }
        let _ = ctx.state.save();
        let hint = if testing_match {
            "'sweetpad context remove scheme --testing' does this by hand"
        } else {
            "'sweetpad context remove scheme' does this by hand"
        };
        ctx.out.warn(&format!(
            "the remembered scheme {value:?} no longer exists in the project — cleared it ({hint})"
        ));
    } else {
        ctx.out.warn(&format!(
            "the remembered scheme {value:?} no longer exists in the project — ignoring it \
             for this preview (a real run clears it)"
        ));
    }
    let cfg = ctx.config.for_project(&key);
    let pf = ctx.project_file(container);
    let higher = flag
        .or_else(|| testing_match.then(|| cfg.testing.scheme.clone()).flatten())
        .or_else(|| testing_match.then(|| pf.testing.scheme.clone()).flatten())
        .or_else(|| cfg.scheme.clone())
        .or_else(|| pf.scheme.clone());
    Ok(higher)
}

/// Recovery for a *remembered* simulator destination whose device no longer
/// exists: clear it (under `track`), warn, and re-pick — the destination
/// sibling of [`recover_stale_scheme`]. Returns `None` when the spec should be used
/// verbatim: not id-pinned, not state-sourced (flags/config are the user's to
/// fix), or the device is still present.
/// Whether a `-destination` specifier names physical hardware rather than a
/// simulator. Simulator specifiers carry a ` Simulator` platform (`platform=iOS
/// Simulator,id=…`); a bare platform (`platform=iOS,id=…`) is a device.
///
/// Used to decide staleness conservatively: when `devicectl` can't answer (not
/// installed, no Developer Mode, device asleep), a device pin must survive
/// rather than be cleared as if it were a deleted simulator. Also picks the
/// destination errors that end on a `device info` tip
/// ([`xcodebuild::device_tip`](crate::cli::xcodebuild::device_tip)).
pub(crate) fn is_device_destination(spec: &str) -> bool {
    DestinationSpec::parse(spec).is_device()
}

/// `destination` with the platform of the simulator or device its `id=`
/// names, when it names one by `id=` alone: xcodebuild finds the device from
/// the UDID, and every later step needs the platform too, for the SDK the app
/// is built under and for simctl versus devicectl. A UDID that names nothing
/// attached stays as written, for xcodebuild to report.
pub(crate) fn with_platform(destination: String) -> String {
    let spec = DestinationSpec::parse(&destination);
    if spec.platform_label.is_some() || spec.id.is_none() {
        return destination;
    }
    let sims = crate::cli::simctl::list().unwrap_or_default();
    platform_named(&destination, &sims, || {
        crate::cli::devicectl::list().unwrap_or_default()
    })
}

/// [`with_platform`] against the given simulators, listing devices only when
/// no simulator has the UDID.
fn platform_named(
    destination: &str,
    sims: &[crate::cli::simctl::Simulator],
    devices: impl FnOnce() -> Vec<crate::cli::devicectl::Device>,
) -> String {
    let Some(udid) = DestinationSpec::parse(destination).id else {
        return destination.to_string();
    };
    let label = match sims.iter().find(|s| s.udid.eq_ignore_ascii_case(&udid)) {
        Some(sim) => Some(sim.platform_label()),
        None => devices()
            .iter()
            .find(|d| d.udid.eq_ignore_ascii_case(&udid))
            .map(|d| d.platform_label().to_string()),
    };
    label.map_or_else(
        || destination.to_string(),
        |label| format!("platform={label},{destination}"),
    )
}

pub(crate) fn refresh_stale_destination(
    ctx: &mut Context,
    resolved: &mut Resolved,
    key: &str,
    spec: &str,
    scheme: &str,
    configuration: &str,
    track: bool,
) -> Result<Option<String>, CliError> {
    let Some(udid) = DestinationSpec::parse(spec).id else {
        return Ok(None);
    };
    let state_sourced = ctx.state.projects.get(key).is_some_and(|p| {
        p.destination.as_deref() == Some(spec) || p.testing.destination.as_deref() == Some(spec)
    });
    let higher_layer = ctx.targeting.destination.as_deref() == Some(spec)
        || ctx.config.for_project(key).destination.as_deref() == Some(spec)
        || ctx.project_file(&resolved.container).destination.as_deref() == Some(spec);
    if !state_sourced || higher_layer {
        return Ok(None);
    }
    let sims = crate::cli::simctl::list()?;
    if sims.iter().any(|s| s.udid == udid) {
        return Ok(None);
    }
    // A remembered destination may name a physical device, which no simulator
    // UDID can ever match — checking only `simctl` would clear every device
    // pin on sight. `context set destination` deliberately accepts hardware
    // that isn't attached, so an unreachable device is "not here right now",
    // never "gone": leave the pin alone and let xcodebuild report it.
    if crate::cli::devicectl::list().is_ok_and(|ds| ds.iter().any(|d| d.udid == udid)) {
        return Ok(None);
    }
    if is_device_destination(spec) {
        return Ok(None);
    }
    if track {
        let entry = ctx.state.project_mut(key);
        if entry.destination.as_deref() == Some(spec) {
            entry.destination = None;
        }
        if entry.testing.destination.as_deref() == Some(spec) {
            entry.testing.destination = None;
        }
        let _ = ctx.state.save();
        ctx.out.warn(&format!(
            "the remembered destination {spec:?} names a simulator that no longer exists — \
             cleared it"
        ));
    } else {
        ctx.out.warn(&format!(
            "the remembered destination {spec:?} names a simulator that no longer exists — \
             ignoring it for this preview (a real run clears it)"
        ));
    }
    // The fresh pick is picker-sourced: `remember` should persist it — and
    // platform-filtered like any other pick.
    resolved.destination = None;
    let platforms = SupportedPlatforms::resolve(resolved.container.path(), scheme, configuration);
    Ok(Some(pick_destination(
        ctx,
        key,
        &sims,
        track,
        platforms.as_ref(),
    )?))
}

/// The one rule for `--on` plus `--destination` arriving together, shared by
/// every destination-settling command (build/test, archive, settings) so they
/// can't drift: by the time targeting reaches a command, the env-vs-flag and
/// env-vs-env cases are already resolved post-parse — both still set means
/// both were *typed*, and the CLI refuses to guess which one wins.
///
/// # Errors
/// Returns a `Usage` error when both are set.
pub fn reject_on_destination_conflict(ctx: &Context) -> Result<(), CliError> {
    if ctx.targeting.on.is_some() && ctx.targeting.destination.is_some() {
        return Err(
            CliError::new("--on and --destination are mutually exclusive; pass one")
                .kind(ErrorKind::Usage),
        );
    }
    Ok(())
}

/// Reject an explicitly-requested value that isn't in the candidate list, with
/// a did-you-mean hint and the full list — instead of handing xcodebuild a
/// scheme/configuration it will die on with a cryptic error. An empty candidate
/// list (enumeration failed) validates nothing.
///
/// # Errors
/// Returns a `TargetResolution` error when `value` matches no candidate.
pub(crate) fn validate_choice(
    what: &str,
    value: &str,
    candidates: &[String],
) -> Result<(), CliError> {
    if candidates.is_empty() || candidates.iter().any(|c| c == value) {
        return Ok(());
    }
    let suggestion = candidates
        .iter()
        .map(|c| {
            (
                crate::cli::config::edit_distance(&c.to_lowercase(), &value.to_lowercase()),
                c,
            )
        })
        .filter(|(d, _)| *d <= 2)
        .min_by_key(|(d, _)| *d)
        .map(|(_, c)| format!(" — did you mean {c:?}?"))
        .unwrap_or_default();
    Err(CliError::new(format!(
        "unknown {what} {value:?}{suggestion} ({what}s: {})",
        candidates.join(", ")
    ))
    .kind(ErrorKind::TargetResolution))
}

/// Persist the just-settled picks to the state file so later commands don't
/// re-prompt. Only values that were *unresolved* before the pickers ran are
/// written — a value that arrived via flag/env/config (or is already
/// remembered) never overwrites the stored context. State stays "the last
/// interactive picks": a one-off `--configuration Release` or `--destination …`
/// can't poison the next plain `build`. `destination: false` skips the
/// destination entirely — the `--mac`/`--device`/`--on` runs, whose
/// synthesized specifier must never become the remembered simulator context.
/// Best-effort: failures to write state never fail a command.
pub fn remember(ctx: &mut Context, resolved: &Resolved, target: &BuildTarget, destination: bool) {
    let key = resolved.container.key();
    let st = ctx.state.project_mut(&key);
    let mut dirty = false;
    if resolved.scheme.is_none() {
        st.scheme = Some(target.scheme.clone());
        dirty = true;
    }
    if let Some(c) = &resolved.picked_configuration {
        st.configurations.insert(target.scheme.clone(), c.clone());
        dirty = true;
    }
    if destination && resolved.destination.is_none() {
        st.destination = Some(target.destination.clone());
        dirty = true;
    }
    if dirty {
        let _ = ctx.state.save();
    }
}

/// Persist a test run's picks, mirroring [`remember`]'s picker-sourced-only
/// rule (including its `destination` gate — a `--on`-sourced specifier is a
/// one-off, never the remembered context). A field is unresolved here only
/// when neither a flag, config, testing pin, nor build context supplied it —
/// so writing the pick into the *build* context keeps `test` and `build`
/// sharing one selection, and a pinned testing override (owned by
/// `context … --testing`) is never touched. Best-effort.
pub fn remember_testing(
    ctx: &mut Context,
    resolved: &Resolved,
    target: &BuildTarget,
    destination: bool,
) {
    let key = resolved.container.key();
    let st = ctx.state.project_mut(&key);
    let mut dirty = false;
    if resolved.scheme.is_none() {
        st.scheme = Some(target.scheme.clone());
        dirty = true;
    }
    if let Some(c) = &resolved.picked_configuration {
        st.configurations.insert(target.scheme.clone(), c.clone());
        dirty = true;
    }
    if destination && resolved.destination.is_none() {
        st.destination = Some(target.destination.clone());
        dirty = true;
    }
    if dirty {
        let _ = ctx.state.save();
    }
}

/// The platforms a scheme builds for, the destination picker's filter.
pub use sweetpad_core::supported_platforms::SupportedPlatforms;

/// The parsed file behind `scheme`, or `None` when there is none to read: an
/// autocreated scheme Xcode never materialized, or a name that doesn't
/// resolve.
#[must_use]
pub fn parse_scheme(container: &Container, scheme: &str) -> Option<sweetpad_lib::scheme::Scheme> {
    sweetpad_core::app_locator::find_scheme(container.path(), scheme)
}

/// The platform-aware picker entry used by the build/run paths: resolve the
/// container's supported platforms, short-circuit a Mac-only project straight
/// to the Mac (no `simctl` spawn — it also works on CLT-only hosts), and
/// otherwise run the picker filtered to what the targets can run on.
pub fn pick_destination_for(
    ctx: &mut Context,
    resolved: &Resolved,
    scheme: &str,
    configuration: &str,
    track: bool,
) -> Result<String, CliError> {
    let key = resolved.container.key();
    let platforms = SupportedPlatforms::resolve(resolved.container.path(), scheme, configuration);
    if !cfg!(target_os = "macos") {
        return pick_linux_destination(ctx, platforms.as_ref());
    }
    if platforms
        .as_ref()
        .is_some_and(SupportedPlatforms::is_mac_only)
    {
        ctx.out.note(
            "targeting My Mac (macOS) — the only destination this scheme supports \
             ('context set destination' overrides)",
        );
        return Ok("platform=macOS".to_string());
    }
    pick_destination(
        ctx,
        &key,
        &crate::cli::simctl::list()?,
        track,
        platforms.as_ref(),
    )
}

/// Prompt for a destination from the simulator list and return the chosen
/// simulator's `-destination` specifier. The list is ordered most-used first
/// (from the project's usage stats), then booted, then the resolver's order, so
/// your habitual target sits at the top; under `track` the chosen simulator is
/// recorded into the project's recents and usage stats (dry runs pass `false`
/// so a preview's pick leaves no trace). `platforms` filters the choices to
/// what the scheme can run on (`None` = everything — `context select` passes
/// that deliberately, as the browse-it-all escape hatch); a filter that would
/// leave nothing falls back to the full list rather than blocking. Shared by
/// `build_target` and `context select`.
pub fn pick_destination(
    ctx: &mut Context,
    key: &str,
    sims: &[crate::cli::simctl::Simulator],
    track: bool,
    platforms: Option<&SupportedPlatforms>,
) -> Result<String, CliError> {
    if !cfg!(target_os = "macos") {
        return pick_linux_destination(ctx, platforms);
    }
    let (_, usual) = without_created(ctx, key, sims);
    let sims = &usual;
    let filtered: Vec<&crate::cli::simctl::Simulator> = sims
        .iter()
        .filter(|s| platforms.is_none_or(|p| p.allows_simulator(&s.os)))
        .collect();
    let include_mac = platforms.is_none_or(SupportedPlatforms::allows_mac);
    let (view, include_mac) = if filtered.is_empty() && !include_mac {
        (sims.iter().collect(), true)
    } else {
        (filtered, include_mac)
    };
    let usage = ctx.state.projects.get(key).map(|s| &s.destination_usage);
    let (ordered, mut labels) = destination_choices(&view, usage);
    // The local Mac is addressable (`platform=macOS`) whenever the scheme
    // supports it; listed last so the simulator daily loop stays on top.
    let mac_label = "My Mac (macOS)".to_string();
    if include_mac {
        labels.push(mac_label.clone());
    }
    if labels.len() == 1 {
        ctx.out.note(&format!(
            "targeting {} — the only destination this scheme supports \
             ('context set destination' overrides)",
            labels[0].trim()
        ));
    }
    let chosen = choose(ctx, "destination", None, &labels)?;
    if chosen == mac_label {
        return Ok("platform=macOS".to_string());
    }
    // Match by label position, not `Simulator::label`, since the displayed
    // labels carry the booted marker.
    let idx = labels
        .iter()
        .position(|l| *l == chosen)
        .ok_or_else(|| CliError::new("destination not found").kind(ErrorKind::TargetResolution))?;
    let sim = ordered[idx];
    if track {
        track_destination(&mut ctx.state, key, sim);
        let _ = ctx.state.save();
    }
    Ok(sim.destination())
}

fn pick_linux_destination(
    ctx: &Context,
    platforms: Option<&SupportedPlatforms>,
) -> Result<String, CliError> {
    let devices: Vec<_> = crate::cli::devicectl::list()?
        .into_iter()
        .filter(|d| platforms.is_none_or(|p| p.allows_device(d.platform_label())))
        .collect();
    if devices.is_empty() {
        return Err(CliError::new("No matching physical device is available on Linux. Connect and pair an iPhone, or use 'sweetpad build' for a generic destination. Apple simulator and macOS runtimes require a Mac.").kind(ErrorKind::TargetResolution));
    }
    let labels: Vec<_> = devices
        .iter()
        .map(|d| format!("{} ({}, {})", d.name, d.platform_label(), d.udid))
        .collect();
    let chosen = choose(ctx, "destination", None, &labels)?;
    let index = labels
        .iter()
        .position(|l| l == &chosen)
        .ok_or_else(|| CliError::new("device destination not found"))?;
    Ok(devices[index].destination())
}

/// Record a freshly-picked simulator into the project's recents (unique by
/// id, least-recently-picked first) and bump its usage count — the inputs to
/// most-used-first ordering. A re-pick moves the entry to the back, so the
/// recents cap ([`crate::cli::state`]'s prune) evicts genuinely stale
/// destinations rather than the daily driver that happened to be picked
/// first. Mirrors the extension's `trackSelectedDestination`.
fn track_destination(state: &mut State, key: &str, sim: &crate::cli::simctl::Simulator) {
    let st = state.project_mut(key);
    *st.destination_usage.entry(sim.udid.clone()).or_insert(0) += 1;
    if let Some(pos) = st.destination_recents.iter().position(|d| d.id == sim.udid) {
        let entry = st.destination_recents.remove(pos);
        st.destination_recents.push(entry);
    } else {
        st.destination_recents.push(SelectedDestination {
            id: sim.udid.clone(),
            kind: sim.kind(),
            name: sim.name.clone(),
        });
    }
}

/// Adaptive ordering and display labels for the destination picker: most-used
/// first (by the project's usage stats), then booted, then the resolver's order
/// preserved by the stable sort. Booted simulators get a dot, with an aligning
/// gutter on the others — added only when some simulator is booted, so the
/// common all-shutdown list stays plain. Pure, so it's unit-testable.
fn destination_choices<'a>(
    sims: &[&'a crate::cli::simctl::Simulator],
    usage: Option<&std::collections::BTreeMap<String, u32>>,
) -> (Vec<&'a crate::cli::simctl::Simulator>, Vec<String>) {
    let count = |s: &crate::cli::simctl::Simulator| {
        usage.and_then(|u| u.get(&s.udid)).copied().unwrap_or(0)
    };
    let mut ordered: Vec<&crate::cli::simctl::Simulator> = sims.to_vec();
    // Stable: the input is already in the resolver's order, so equal keys keep
    // it. Float most-used, then booted, above that baseline.
    ordered.sort_by(|a, b| {
        count(b)
            .cmp(&count(a))
            .then_with(|| b.is_booted().cmp(&a.is_booted()))
    });
    let any_booted = sims.iter().any(|s| s.is_booted());
    let mut labels: Vec<String> = ordered
        .iter()
        .map(|s| match (any_booted, s.is_booted()) {
            (false, _) => s.label(),
            (true, true) => format!("● {}", s.label()),
            (true, false) => format!("  {}", s.label()),
        })
        .collect();
    disambiguate_labels(&mut labels, &ordered);
    (ordered, labels)
}

/// Append a short udid suffix to any labels that would otherwise be identical
/// (same name, OS version, and boot marker), so the picker shows distinct rows
/// and the chosen label maps back to exactly one simulator in [`pick_destination`].
pub(crate) fn disambiguate_labels(
    labels: &mut [String],
    ordered: &[&crate::cli::simctl::Simulator],
) {
    use std::fmt::Write as _;
    let mut counts: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    for label in labels.iter() {
        *counts.entry(label.as_str()).or_insert(0) += 1;
    }
    let collisions: std::collections::HashSet<String> = counts
        .into_iter()
        .filter(|&(_, n)| n > 1)
        .map(|(label, _)| label.to_string())
        .collect();
    for (label, sim) in labels.iter_mut().zip(ordered) {
        if collisions.contains(label.as_str()) {
            let short = sim.udid.get(..8).unwrap_or(sim.udid.as_str());
            let _ = write!(label, " [{short}]");
        }
    }
}

/// Interactive fuzzy picker (the design's TTY fallback): type to filter, arrows
/// to move, Enter to select. Only reached when stdout is a TTY.
fn prompt_choice(what: &str, candidates: &[String], color: bool) -> Result<String, CliError> {
    use dialoguer::theme::{ColorfulTheme, SimpleTheme, Theme};
    // Honor `--no-color`/`NO_COLOR` for the prompt itself, not just the output.
    let colorful = ColorfulTheme::default();
    let simple = SimpleTheme;
    let theme: &dyn Theme = if color { &colorful } else { &simple };
    let idx = dialoguer::FuzzySelect::with_theme(theme)
        .with_prompt(format!("Select a {what}"))
        .items(candidates)
        .default(0)
        .interact()
        .map_err(|e| {
            CliError::new(format!("selection cancelled: {e}")).kind(ErrorKind::UserCancel)
        })?;
    Ok(candidates[idx].clone())
}

#[cfg(test)]
mod tests {
    use super::is_device_destination;

    #[test]
    fn device_specs_are_distinguished_from_simulator_specs() {
        // A pinned device must never be mistaken for a deleted simulator.
        assert!(is_device_destination(
            "platform=iOS,id=00008030-001C2D3E1234567A"
        ));
        assert!(is_device_destination("platform=watchOS,id=ABC"));
        assert!(!is_device_destination("platform=iOS Simulator,id=ABC"));
        assert!(!is_device_destination("platform=watchOS Simulator,id=ABC"));
        assert!(!is_device_destination("platform=macOS"));
        // No platform key at all: not provably hardware, so not a device.
        assert!(!is_device_destination("id=ABC"));
    }

    use super::*;
    use crate::cli::testdir::TempDir;
    use crate::cli::{
        Context, GlobalArgs, Targeting, config::Config, output::Output, state::State,
    };

    fn temp_dir(tag: &str) -> TempDir {
        TempDir::new(&format!("sweetpad-test-{tag}"))
    }

    fn ctx() -> Context {
        let global = GlobalArgs {
            chdir: None,
            developer_dir: None,
            output: None,
            json: false,
            non_interactive: false,
            no_color: true,
            verbose: false,
            quiet: false,
            gh_annotations: false,
        };
        let out = Output::new(&global);
        Context {
            global,
            targeting: Targeting::default(),
            config: Config::default(),
            state: State::default(),
            out,
            project_toml: std::cell::OnceCell::new(),
            root_toml: std::cell::OnceCell::new(),
            stale_checked: std::cell::OnceCell::new(),
            derived_data_path: std::cell::RefCell::new(None),
        }
    }

    #[test]
    fn track_destination_moves_a_repick_to_the_back() {
        let sim = |udid: &str| crate::cli::simctl::Simulator {
            udid: udid.into(),
            name: format!("Sim {udid}"),
            state: "Shutdown".into(),
            available: true,
            os: "iOS".into(),
            os_version: "17.0".into(),
            ..Default::default()
        };
        let mut state = State::default();
        track_destination(&mut state, "/p", &sim("A"));
        track_destination(&mut state, "/p", &sim("B"));
        track_destination(&mut state, "/p", &sim("A"));
        let entry = &state.projects["/p"];
        // Front = least recently picked, so the recents cap evicts B before
        // the re-picked A (true LRU, not first-seen).
        let order: Vec<&str> = entry
            .destination_recents
            .iter()
            .map(|d| d.id.as_str())
            .collect();
        assert_eq!(order, vec!["B", "A"]);
        assert_eq!(entry.destination_usage["A"], 2);
    }

    #[test]
    fn discover_prefers_workspace_then_project_then_package() {
        let dir = temp_dir("disc");
        std::fs::create_dir(dir.join("App.xcodeproj")).unwrap();
        std::fs::write(dir.join("Package.swift"), "// pkg").unwrap();
        // Project beats a bare package.
        assert!(matches!(discover(&dir), Some(Container::Project(_))));

        std::fs::create_dir(dir.join("App.xcworkspace")).unwrap();
        // Workspace beats project.
        assert!(matches!(discover(&dir), Some(Container::Workspace(_))));
    }

    /// The container's scheme file is the one read, and a scheme without a
    /// file reads as none.
    #[test]
    fn parse_scheme_reads_the_containers_scheme_file() {
        let dir = temp_dir("launch-args");
        let project = dir.join("App.xcodeproj");
        let schemes = project.join("xcshareddata/xcschemes");
        std::fs::create_dir_all(&schemes).unwrap();
        std::fs::write(
            schemes.join("App.xcscheme"),
            r#"<?xml version="1.0" encoding="UTF-8"?>
<Scheme LastUpgradeVersion="1600" version="1.7">
   <BuildAction/>
   <LaunchAction buildConfiguration="Debug">
      <CommandLineArguments>
         <CommandLineArgument argument="-ApplePersistenceIgnoreState NO" isEnabled="YES"/>
         <CommandLineArgument argument="-Disabled YES" isEnabled="NO"/>
         <CommandLineArgument argument="-Plain"/>
      </CommandLineArguments>
   </LaunchAction>
</Scheme>
"#,
        )
        .unwrap();
        let container = Container::Project(project);
        let launch = parse_scheme(&container, "App")
            .unwrap()
            .launch_settings(&std::collections::BTreeMap::new(), || None);
        assert_eq!(
            launch.args,
            ["-ApplePersistenceIgnoreState", "NO", "-Plain"]
        );
        assert!(parse_scheme(&container, "Missing").is_none());
    }

    #[test]
    fn discover_finds_swift_package_alone() {
        let dir = temp_dir("pkg");
        std::fs::write(dir.join("Package.swift"), "// pkg").unwrap();
        assert!(matches!(discover(&dir), Some(Container::SwiftPackage(_))));
    }

    #[test]
    fn discover_none_in_empty_dir() {
        let dir = temp_dir("empty");
        assert!(discover(&dir).is_none());
    }

    /// The single container a scan settled on, or `None` when it found nothing
    /// or couldn't choose.
    fn scanned(root: &std::path::Path) -> Option<Container> {
        match scan_down(root).as_slice() {
            [hit] => hit.best(),
            _ => None,
        }
    }

    #[test]
    fn scan_down_finds_a_project_below_the_search_root() {
        let root = temp_dir("below");
        std::fs::create_dir_all(root.join("Scripts")).unwrap();
        std::fs::create_dir_all(root.join("Sources/App.xcodeproj")).unwrap();

        assert_eq!(
            scanned(&root).map(|c| c.path().to_path_buf()),
            Some(root.join("Sources/App.xcodeproj"))
        );
    }

    #[test]
    fn scan_down_stops_at_the_shallowest_level_that_has_anything() {
        let root = temp_dir("shallow");
        std::fs::create_dir_all(root.join("ios/App.xcodeproj")).unwrap();
        // Two candidates a level deeper would be ambiguous on their own; the
        // nearer one settles it before they are ever considered.
        std::fs::create_dir_all(root.join("nested/one/One.xcodeproj")).unwrap();
        std::fs::create_dir_all(root.join("nested/two/Two.xcodeproj")).unwrap();

        assert_eq!(
            scanned(&root).map(|c| c.path().to_path_buf()),
            Some(root.join("ios/App.xcodeproj"))
        );
    }

    #[test]
    fn scan_down_prefers_a_workspace_within_one_directory() {
        let root = temp_dir("wsdir");
        std::fs::create_dir_all(root.join("ios/App.xcodeproj")).unwrap();
        std::fs::create_dir_all(root.join("ios/App.xcworkspace")).unwrap();

        // The CocoaPods/React Native layout: one directory, both kinds, and no
        // ambiguity to report — the workspace wins as it does anywhere else.
        assert!(matches!(scanned(&root), Some(Container::Workspace(_))));
    }

    #[test]
    fn scan_down_refuses_to_choose_between_directories_at_one_depth() {
        let root = temp_dir("tied");
        std::fs::create_dir_all(root.join("ios/Runner.xcodeproj")).unwrap();
        std::fs::create_dir_all(root.join("macos/Runner.xcodeproj")).unwrap();

        assert_eq!(scan_down(&root).len(), 2);
        assert!(scanned(&root).is_none());
    }

    #[test]
    fn scan_down_skips_vendored_and_hidden_directories() {
        let root = temp_dir("vendored");
        for junk in [
            "Pods/Pods.xcodeproj",
            "node_modules/pkg/Pkg.xcodeproj",
            "build/Stale.xcodeproj",
            ".hidden/Hidden.xcodeproj",
            "Carthage/Checkouts/Dep.xcodeproj",
        ] {
            std::fs::create_dir_all(root.join(junk)).unwrap();
        }
        assert!(scanned(&root).is_none());

        // The real project is found through the same noise.
        std::fs::create_dir_all(root.join("Sources/App.xcodeproj")).unwrap();
        assert_eq!(
            scanned(&root).map(|c| c.path().to_path_buf()),
            Some(root.join("Sources/App.xcodeproj"))
        );
    }

    #[test]
    fn scan_down_does_not_reach_past_its_depth_limit() {
        let root = temp_dir("deep");
        std::fs::create_dir_all(root.join("a/b/c/Deep.xcodeproj")).unwrap();
        assert!(scanned(&root).is_none());

        // One level shallower is within reach.
        std::fs::create_dir_all(root.join("x/y/Reachable.xcodeproj")).unwrap();
        assert_eq!(
            scanned(&root).map(|c| c.path().to_path_buf()),
            Some(root.join("x/y/Reachable.xcodeproj"))
        );
    }

    #[test]
    fn scan_below_widens_to_the_repository_root() {
        let root = temp_dir("widen");
        std::fs::create_dir_all(root.join("Scripts")).unwrap();
        std::fs::create_dir_all(root.join("Sources/App.xcodeproj")).unwrap();

        // Nothing below the sibling directory the command ran from, so the
        // sweep widens to the repository root and finds the project there.
        let from = root.join("Scripts");
        assert!(scan_down(&from).is_empty());
        let (hits, base) = scan_below(&from, Some(&root));
        assert_eq!(
            hits.first()
                .and_then(Discovery::best)
                .map(|c| c.path().to_path_buf()),
            Some(root.join("Sources/App.xcodeproj"))
        );
        // The base rides back so the caller can say where it looked.
        assert_eq!(base, *root);

        // Without a repository root there is nothing to widen to — scanning
        // down from the filesystem root is never the answer.
        assert!(scan_below(&from, None).0.is_empty());
    }

    #[test]
    fn walk_up_reports_the_repository_root_it_stopped_at() {
        let root = temp_dir("repo");
        std::fs::create_dir_all(root.join(".git")).unwrap();
        std::fs::create_dir_all(root.join("Scripts")).unwrap();

        let (found, repo_root) = discover_walk_up(&root.join("Scripts"));
        assert!(found.best().is_none());
        assert_eq!(repo_root.as_deref(), Some(&*root));

        // A container found on the way up ends the walk before the repository
        // root is known, and none is reported.
        std::fs::create_dir_all(root.join("Scripts/App.xcodeproj")).unwrap();
        let (found, repo_root) = discover_walk_up(&root.join("Scripts"));
        assert!(found.best().is_some());
        assert!(repo_root.is_none());
    }

    #[test]
    fn container_key_is_canonical_path() {
        let dir = temp_dir("key");
        let proj = dir.join("App.xcodeproj");
        std::fs::create_dir(&proj).unwrap();
        let key = Container::Project(proj.clone()).key();
        assert_eq!(key, std::fs::canonicalize(&proj).unwrap().to_string_lossy());
    }

    #[test]
    fn choose_returns_current_when_set() {
        let c = ctx();
        assert_eq!(choose(&c, "scheme", Some("X".into()), &[]).unwrap(), "X");
    }

    #[test]
    fn choose_auto_picks_single_candidate() {
        let c = ctx();
        assert_eq!(
            choose(&c, "scheme", None, &["only".into()]).unwrap(),
            "only"
        );
    }

    #[test]
    fn choose_errors_when_empty() {
        let c = ctx();
        assert!(choose(&c, "scheme", None, &[]).is_err());
    }

    #[test]
    fn a_missing_scheme_names_the_last_builds_or_the_candidates() {
        let schemes: Vec<String> = ["SweetpadCIApp", "SweetpadCIMac"]
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        assert_eq!(
            missing_scheme(Some("SweetpadCIApp"), &schemes).message,
            "no scheme specified and the terminal is not interactive; the last build used \
             '--scheme SweetpadCIApp': pass it again, or run 'sweetpad context set scheme \
             SweetpadCIApp' to remember it"
        );
        // A last build of a scheme this project no longer has names nothing.
        for last in [None, Some("Gone")] {
            assert_eq!(
                missing_scheme(last, &schemes).message,
                "no scheme specified and the terminal is not interactive; pass --scheme with \
                 one of SweetpadCIApp, SweetpadCIMac, or run 'sweetpad context set scheme \
                 <name>' to remember one"
            );
        }
        let many: Vec<String> = ["A", "B", "C", "D", "My App", "F", "G"]
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        let err = missing_scheme(None, &many);
        assert!(
            err.message
                .contains("one of A, B, C, D, \"My App\" and 2 more,"),
            "{}",
            err.message
        );
        assert!(matches!(err.kind, ErrorKind::TargetResolution));
    }

    #[test]
    fn choose_is_strict_when_ambiguous_and_non_interactive() {
        // Tests don't run under a TTY, so multiple candidates must error.
        let c = ctx();
        assert!(choose(&c, "scheme", None, &["a".into(), "b".into()]).is_err());
    }

    /// A destination that names a simulator or device by `id=` alone gets
    /// its platform, so the app is located and installed for it.
    #[test]
    fn an_id_alone_gets_the_platform_of_what_it_names() {
        let mut watch = sim("WWWW", "Apple Watch", false);
        watch.os = "watchOS".into();
        let sims = vec![sim("AAAA", "iPhone 17", false), watch];
        let phone = || {
            vec![crate::cli::devicectl::Device {
                udid: "DDDD".into(),
                platform: "iOS".into(),
                ..Default::default()
            }]
        };
        let unlisted = || -> Vec<crate::cli::devicectl::Device> { panic!("listed devices") };

        assert_eq!(
            platform_named("id=aaaa", &sims, unlisted),
            "platform=iOS Simulator,id=aaaa"
        );
        assert_eq!(
            platform_named("id=WWWW,arch=arm64", &sims, unlisted),
            "platform=watchOS Simulator,id=WWWW,arch=arm64"
        );
        assert_eq!(
            platform_named("id=DDDD", &sims, phone),
            "platform=iOS,id=DDDD"
        );
        assert_eq!(platform_named("id=GONE", &sims, phone), "id=GONE");
        assert_eq!(
            with_platform("platform=iOS Simulator,id=AAAA".into()),
            "platform=iOS Simulator,id=AAAA"
        );
    }

    fn sim(udid: &str, name: &str, booted: bool) -> crate::cli::simctl::Simulator {
        crate::cli::simctl::Simulator {
            udid: udid.into(),
            name: name.into(),
            state: if booted { "Booted" } else { "Shutdown" }.into(),
            available: true,
            os: "iOS".into(),
            os_version: "17.0".into(),
            ..Default::default()
        }
    }

    /// simctl names visionOS's runtime `xrOS`, so the platform word has to
    /// reach it through the platform table, in either spelling.
    #[test]
    fn on_visionos_finds_the_xros_simulator() {
        let c = ctx();
        let mut vision = sim("VVVV", "Apple Vision Pro", false);
        vision.os = "xrOS".into();
        let sims = vec![sim("AAAA", "iPhone 17", true), vision];
        for word in ["visionos", "xros", "visionOS"] {
            let target = resolve_on(&c, "k", word, &sims).unwrap();
            assert!(
                matches!(&target, OnTarget::Simulator { udid, .. } if udid == "VVVV"),
                "{word}"
            );
            assert_eq!(target.specifier(), "platform=visionOS Simulator,id=VVVV");
        }
        let target = resolve_on(&c, "k", "ios", &sims).unwrap();
        assert_eq!(target.specifier(), "platform=iOS Simulator,id=AAAA");
    }

    #[test]
    fn select_simulator_honors_explicit_target() {
        let c = ctx();
        let sims = vec![
            sim("AAAA", "iPhone 15", false),
            sim("BBBB", "iPhone 14", true),
        ];
        assert_eq!(
            select_simulator(&c, &sims, Some("AAAA"), "the TARGET argument")
                .unwrap()
                .udid,
            "AAAA"
        );
        assert_eq!(
            select_simulator(&c, &sims, Some("iPhone 14"), "the TARGET argument")
                .unwrap()
                .udid,
            "BBBB"
        );
        assert!(select_simulator(&c, &sims, Some("nope"), "the TARGET argument").is_err());
    }

    #[test]
    fn select_simulator_prefers_the_single_booted_one() {
        let c = ctx();
        let sims = vec![
            sim("AAAA", "iPhone 15", false),
            sim("BBBB", "iPhone 14", true),
        ];
        // No target, exactly one booted → that one, no prompt needed.
        assert_eq!(
            select_simulator(&c, &sims, None, "the TARGET argument")
                .unwrap()
                .udid,
            "BBBB"
        );
    }

    #[test]
    fn select_simulator_auto_picks_lone_shutdown_sim() {
        let c = ctx();
        let sims = vec![sim("AAAA", "iPhone 15", false)];
        // None booted, only one candidate → auto-picked (no TTY needed).
        assert_eq!(
            select_simulator(&c, &sims, None, "the TARGET argument")
                .unwrap()
                .udid,
            "AAAA"
        );
    }

    #[test]
    fn select_simulator_is_strict_when_ambiguous_and_non_interactive() {
        let c = ctx();
        // None booted, several candidates, no TTY → strict error.
        let sims = vec![
            sim("AAAA", "iPhone 15", false),
            sim("BBBB", "iPhone 14", false),
        ];
        assert!(select_simulator(&c, &sims, None, "the TARGET argument").is_err());
        // Several booted, no TTY → also strict.
        let booted = vec![
            sim("AAAA", "iPhone 15", true),
            sim("BBBB", "iPhone 14", true),
        ];
        assert!(select_simulator(&c, &booted, None, "the TARGET argument").is_err());
    }

    #[test]
    fn an_ambiguous_simulator_names_the_candidates_and_a_real_argument() {
        let c = ctx();
        let booted = vec![
            sim("AAAA", "iPhone 17", true),
            sim("BBBB", "iPhone SE (3rd generation)", true),
        ];
        // "defaults to the booted one" holds until two are booted, so the
        // count and the names are what turn "broken" into "ambiguous".
        let err = select_simulator(&c, &booted, None, "--simulator <name|udid>")
            .unwrap_err()
            .to_string();
        assert!(err.contains("2 simulators are booted"), "{err}");
        assert!(err.contains("iPhone 17"), "{err}");
        assert!(err.contains("iPhone SE (3rd generation)"), "{err}");
        // Each command names a simulator its own way; `app open-url` has no
        // positional to point at, and pointing at one sent a reader hunting
        // for an argument that does not exist.
        assert!(err.contains("--simulator <name|udid>"), "{err}");
        assert!(!err.contains("TARGET"), "{err}");

        let shutdown = vec![
            sim("AAAA", "iPhone 17", false),
            sim("BBBB", "iPhone 16", false),
        ];
        let err = select_simulator(&c, &shutdown, None, "the TARGET argument")
            .unwrap_err()
            .to_string();
        assert!(err.contains("no simulator is booted"), "{err}");
        assert!(err.contains("the TARGET argument"), "{err}");
    }

    #[test]
    fn a_long_candidate_list_is_summarized_rather_than_dumped() {
        // The unbooted pool is every installed simulator, which can run to
        // dozens — a full dump would bury the fix in the noise.
        let labels: Vec<String> = (0..12).map(|i| format!("iPhone {i}")).collect();
        let err = ambiguous_simulator(&labels, false, "the TARGET argument").to_string();
        assert!(err.contains("12 are available"), "{err}");
        assert!(err.contains("and 8 more"), "{err}");
        assert!(!err.contains("iPhone 11"), "{err}");
    }

    #[test]
    fn destination_choices_float_and_mark_booted() {
        let sims = [
            sim("A", "iPhone 15", false),
            sim("B", "iPhone 14", true),
            sim("C", "iPad Air", false),
        ];
        let (ordered, labels) = destination_choices(&sims.iter().collect::<Vec<_>>(), None);
        // Booted "B" floats to the top and is marked; the rest keep order,
        // aligned under the marker's gutter.
        assert_eq!(
            ordered.iter().map(|s| s.udid.as_str()).collect::<Vec<_>>(),
            vec!["B", "A", "C"]
        );
        assert_eq!(labels[0], "● iPhone 14 (17.0)");
        assert_eq!(labels[1], "  iPhone 15 (17.0)");
    }

    #[test]
    fn destination_choices_unmarked_when_none_booted() {
        let sims = [sim("A", "iPhone 15", false), sim("B", "iPhone 14", false)];
        let (_, labels) = destination_choices(&sims.iter().collect::<Vec<_>>(), None);
        // No booted simulator → no marker, no gutter.
        assert_eq!(labels, vec!["iPhone 15 (17.0)", "iPhone 14 (17.0)"]);
    }

    #[test]
    fn destination_choices_disambiguate_identical_labels() {
        // Two simulators with the same name + OS version would collide; each row
        // must stay distinct so a pick maps back to exactly one simulator.
        let sims = [
            sim("AAAA1111BBBB", "iPhone 15", false),
            sim("CCCC2222DDDD", "iPhone 15", false),
            sim("EEEE", "iPad Air", false),
        ];
        let (_, labels) = destination_choices(&sims.iter().collect::<Vec<_>>(), None);
        assert_eq!(labels[0], "iPhone 15 (17.0) [AAAA1111]");
        assert_eq!(labels[1], "iPhone 15 (17.0) [CCCC2222]");
        // A unique label is left untouched.
        assert_eq!(labels[2], "iPad Air (17.0)");
        let unique: std::collections::HashSet<&String> = labels.iter().collect();
        assert_eq!(unique.len(), labels.len());
    }

    #[test]
    fn destination_choices_float_most_used_first() {
        let sims = [
            sim("A", "iPhone 15", false),
            sim("B", "iPhone 14", false),
            sim("C", "iPad Air", false),
        ];
        // C used most, B once, A never → C, B, A regardless of the base order.
        let usage = std::collections::BTreeMap::from([("C".to_string(), 5), ("B".to_string(), 1)]);
        let (ordered, _) = destination_choices(&sims.iter().collect::<Vec<_>>(), Some(&usage));
        assert_eq!(
            ordered.iter().map(|s| s.udid.as_str()).collect::<Vec<_>>(),
            vec!["C", "B", "A"]
        );
    }
}
