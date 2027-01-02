//! `sweetpad app …` — the built app's lifecycle: build+install+launch, and the
//! running session, on a simulator or a physical device. The app is the noun;
//! these are its actions.

use std::path::Path;
use std::process::Child;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};
use std::time::{Duration, Instant};

use clap::Subcommand;
use sweetpad_core::xcodebuild_args;
use sweetpad_lib::destination::DestinationSpec;

pub(crate) mod adapter;
mod ax;
mod macwin;
mod private_logs;
mod sample;

use crate::cli::inject::recompiler::{Mode, Recompiler};
use crate::cli::inject::server::{InjectServer, Logger};
use crate::cli::inject::{self, HotSession};
use crate::cli::output::Output;
use crate::cli::resolve::{self, Resolved};
use crate::cli::state::LastLaunchedApp;
use crate::cli::xcodebuild::{self, AppBundle};
use crate::cli::{
    CliError, CliResult, CommandResult, Context, ErrorContext, ErrorKind, Render, Rendered,
    buildlog, devicectl, exits, oslog, process, pymobiledevice3, rawmode, sim_hold, simctl,
};

/// The `app run` flags — also the top-level `sweetpad run`'s, so the flagship
/// spelling and the resource-first one stay a single definition.
#[derive(Debug, Clone, Default, clap::Args)]
#[allow(clippy::struct_excessive_bools)] // independent CLI toggles, not a state machine
pub struct RunArgs {
    #[command(flatten)]
    pub target: crate::cli::BuildTargetArgs,

    /// Target a connected physical device instead of a simulator
    /// ('--on device' is the same thing). Conflicts with a *typed* '--on'
    /// post-parse — a clap-level conflict would also fire on an env-sourced
    /// SWEETPAD_ON, breaking flag-beats-env.
    #[arg(long, help_heading = crate::cli::TARGET_SELECTION)]
    pub device: bool,

    /// Specific device UDID/name to target (implies --device).
    #[arg(long = "device-id", help_heading = crate::cli::TARGET_SELECTION)]
    pub device_id: Option<String>,

    /// Build and run as a native macOS app ('--on mac' is the same thing).
    #[arg(
        long,
        conflicts_with_all = ["device", "device_id"],
        help_heading = crate::cli::TARGET_SELECTION
    )]
    pub mac: bool,

    /// Don't stream the app's logs after launching (logs follow by default
    /// on simulators).
    #[arg(long = "no-logs")]
    pub no_logs: bool,

    /// Build, launch, and return, leaving the app running after the CLI
    /// exits. On macOS the app is spawned in its own session with its output
    /// redirected to a log file, so '--env' is honored and a later print
    /// can't kill it; on a simulator or device the app already outlives the
    /// CLI, so this behaves like '--no-logs'.
    #[arg(long)]
    pub detach: bool,

    /// Enable hot reload (iOS Simulator and native macOS apps): on each Swift
    /// save the file is recompiled and injected into the running app — no
    /// relaunch, state preserved. Release builds of sweetpad include the
    /// injection client; a build from source needs
    /// 'sweetpad-cli/vendor/injection-client/build.sh' run first ('sweetpad
    /// help hot-reload'). A project can default this on via '[run] hot =
    /// true' in sweetpad.toml.
    // How the client ships and injects: CLI_DESIGN §9d.
    #[arg(long)]
    pub hot: bool,

    /// Disable hot reload for this run (overrides a '[run] hot = true'
    /// project default).
    #[arg(long = "no-hot", conflicts_with = "hot")]
    pub no_hot: bool,

    /// Hot-reload recompiler.
    #[arg(long = "hot-recompiler", value_name = "MODE", value_enum)]
    pub hot_recompiler: Option<HotRecompiler>,

    /// Keep the App Sandbox for a '--hot' macOS run instead of the automatic
    /// ephemeral un-sandboxing; a sandboxed product then fails the injection
    /// preflight with the manual fix.
    #[arg(long = "keep-sandbox")]
    pub keep_sandbox: bool,

    /// Sign the '--hot' macOS build with this entitlements file instead of
    /// auto-deriving a sandbox-stripped one.
    #[arg(
        long = "hot-entitlements",
        value_name = "FILE",
        conflicts_with = "keep_sandbox"
    )]
    pub hot_entitlements: Option<std::path::PathBuf>,

    /// CI self-check (hidden): with '--hot', after launch edit FILE once, wait
    /// for '.injected', and exit 0/1 instead of entering the session. Drives
    /// the end-to-end hot-reload/injection test.
    #[arg(
        long = "hot-selfcheck",
        value_name = "FILE",
        hide = true,
        requires = "hot"
    )]
    pub hot_selfcheck: Option<std::path::PathBuf>,

    #[command(flatten)]
    pub if_busy: sim_hold::IfBusyArgs,

    #[command(flatten)]
    pub launch: LaunchArgs,

    #[command(flatten)]
    pub xcodebuild: XcodebuildArgs,
}

/// The `--` tail the `app` verbs that build accept, so the escape hatch is one
/// definition and one spelling across `run`, `install`, `debug`, and
/// `diagnose`. The verbs that only act on an installed app don't carry it:
/// they spawn no xcodebuild, so the args would go nowhere.
#[derive(Debug, Clone, Default, clap::Args)]
pub struct XcodebuildArgs {
    /// Extra arguments passed to xcodebuild verbatim (after '--'), e.g.
    /// 'sweetpad app install -- -allowProvisioningUpdates KEY=VALUE'.
    #[arg(last = true, value_name = "XCODEBUILD_ARGS")]
    pub passthrough: Vec<String>,
}

/// Launch inputs shared by `run` and `launch`: process arguments,
/// environment, and wait-for-debugger. The arguments and environment go after
/// the scheme's own ([`add_scheme_launch`]). `--restore-state` is macOS-only.
#[derive(Debug, Clone, Default, clap::Args)]
pub struct LaunchArgs {
    /// Argument passed to the app process (repeatable). A value may start with
    /// '-', as user-defaults arguments do: '--arg -MyFlag --arg YES'.
    // Hyphen values: without them clap reads `--arg -MyFlag` as a flag cluster
    // and points at the xcodebuild `--` tail, the wrong escape. Each `--arg`
    // still takes exactly one value, so the flag after it parses as a flag;
    // only a bare `--` is refused, so it keeps starting the tail.
    #[arg(
        long = "arg",
        value_name = "ARG",
        allow_hyphen_values = true,
        value_parser = parse_launch_arg
    )]
    pub args: Vec<String>,

    /// Environment variable for the app process, KEY=VALUE (repeatable).
    #[arg(long = "env", value_name = "KEY=VALUE")]
    pub env: Vec<String>,

    /// Launch suspended, waiting for a debugger to attach ('lldb -p <pid>').
    #[arg(long = "wait-for-debugger")]
    pub wait_for_debugger: bool,

    /// Let the app restore its previous windows and state on launch (sweetpad
    /// launches macOS apps with '-ApplePersistenceIgnoreState YES' otherwise).
    #[arg(long = "restore-state")]
    pub restore_state: bool,
}

/// The user-defaults argument that stops a macOS app from restoring its
/// previous windows. After a crash AppKit asks whether to reopen them, in a
/// modal alert that holds the main queue, so a relaunch from the terminal
/// comes up idle behind a dialog nobody asked for.
const IGNORE_PERSISTENCE: [&str; 2] = ["-ApplePersistenceIgnoreState", "YES"];

/// The process arguments for a macOS app sweetpad launches: the
/// [`IGNORE_PERSISTENCE`] pair ahead of `args` (the scheme's and the caller's),
/// unless `--restore-state` asked for the app's own behavior or `args` already
/// set the key.
fn mac_launch_args(args: &[String], restore_state: bool) -> Vec<String> {
    if restore_state || args.iter().any(|a| a == IGNORE_PERSISTENCE[0]) {
        return args.to_vec();
    }
    IGNORE_PERSISTENCE
        .iter()
        .map(|a| (*a).to_string())
        .chain(args.iter().cloned())
        .collect()
}

/// An `--arg` value: anything but a bare `--`, which `--arg` would otherwise
/// swallow when it is typed without a value right before the xcodebuild tail.
fn parse_launch_arg(value: &str) -> Result<String, String> {
    if value == "--" {
        return Err(
            "'--arg' needs a value before '--', which starts the xcodebuild arguments".into(),
        );
    }
    Ok(value.to_string())
}

impl LaunchArgs {
    /// Parse the `KEY=VALUE` pairs, `prefix`ed per key (simctl forwards only
    /// `SIMCTL_CHILD_*`; the macOS direct spawn takes them raw).
    fn env_pairs(&self, prefix: &str) -> Result<Vec<(String, String)>, CliError> {
        self.env
            .iter()
            .map(|pair| {
                pair.split_once('=')
                    .map(|(k, v)| (format!("{prefix}{k}"), v.to_string()))
                    .ok_or_else(|| {
                        CliError::new(format!("--env takes KEY=VALUE (got {pair:?})"))
                            .kind(ErrorKind::Usage)
                    })
            })
            .collect()
    }
}

/// `app debug --batch` — non-interactive lldb for scripts and agents. Without
/// '--batch', `app debug` still drops you at an interactive lldb prompt.
#[derive(Debug, Clone, Default, clap::Args)]
pub struct DebugBatchArgs {
    /// Run lldb non-interactively: execute the '--cmd' commands, then let the
    /// session end, instead of handing over an interactive prompt. The exit
    /// code says whether the session ran, not what lldb found: it is 0 even
    /// when lldb stops at a failed command (such as 'bt' after the app has
    /// exited), and non-zero when the build or launch fails or '--timeout'
    /// ends the session. Parse the streamed output for the result, or use
    /// 'app diagnose' for a report.
    #[arg(long)]
    pub batch: bool,

    /// An lldb command to run in '--batch' mode (repeatable, in order) —
    /// lldb's own '-o/--one-line' (sweetpad's '-o' already selects the output
    /// format). Commands are forwarded verbatim, so include your own
    /// 'run'/'continue' and 'quit'.
    #[arg(long = "cmd", value_name = "LLDB_CMD", requires = "batch")]
    pub cmd: Vec<String>,

    /// An lldb command to run only if the target crashes in '--batch' mode
    /// (repeatable) — lldb's '-k/--one-line-on-crash'.
    #[arg(long = "on-crash", value_name = "LLDB_CMD", requires = "batch")]
    pub on_crash: Vec<String>,

    /// Kill the '--batch' session after this many seconds (0 disables) so an
    /// unattended run can't block forever on an app that stays up. Default 300.
    #[arg(long, value_name = "SECS", default_value_t = 300)]
    pub timeout: u64,
}

/// Which output channels `app logs` follows on macOS. A Mac app can log through
/// the unified log (`os_log`/`Logger`) or plain stdout/stderr (`print`), and the
/// two never overlap — following only one would silently miss the other.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, clap::ValueEnum)]
pub enum LogChannel {
    /// The app's unified log ('os_log'/'Logger'), via 'log stream'/'log show'.
    Oslog,
    /// The stdout/stderr a detached launch captured to a file under sweetpad's
    /// state directory: 'print', NSLog's stderr leg, C 'printf'.
    // The file is the one `detached_log_path` names.
    Stdout,
    /// Both, interleaved by arrival (the default).
    #[default]
    Both,
}

/// `app logs` stream shaping: narrow the predicate, change the level, pick the
/// macOS channel, or ask for recent history. Subsystem/category/predicate/level
/// shape the os_log stream (`log stream` natively); physical-device logs
/// (pymobiledevice3) keep their fixed process filter.
#[derive(Debug, Clone, Default, clap::Args)]
pub struct LogFilterArgs {
    /// Only entries from this subsystem (e.g. com.example.app.networking).
    #[arg(long)]
    pub subsystem: Option<String>,

    /// Only entries from this category.
    #[arg(long)]
    pub category: Option<String>,

    /// A raw 'log stream' predicate, replacing the default process match
    /// entirely (the escape hatch).
    #[arg(long, conflicts_with_all = ["subsystem", "category"])]
    pub predicate: Option<String>,

    /// Minimum level to stream: default, info, or debug. Streams at 'info'
    /// unless '-v', so an app's own debug entries stay hidden until you pass
    /// '--level debug'. The system does not persist debug entries (nor, usually,
    /// info), so those exist only while following live — '--last' cannot show
    /// them however low this is set.
    #[arg(long, value_parser = ["default", "info", "debug"])]
    pub level: Option<String>,

    /// On macOS, which output to follow: the app's os_log ('oslog'), the
    /// stdout/stderr a detached launch captured ('stdout'), or 'both' (the
    /// default). Simulator and device logs are os_log only.
    #[arg(long, value_enum, default_value_t = LogChannel::Both)]
    pub source: LogChannel,

    /// Print the last DUR of history and exit instead of following — e.g.
    /// '2m', '90s', '1h'. Post-mortem for an app that has gone quiet or exited:
    /// os_log via 'log show' (which retains history 'log stream' can't), plus
    /// the captured stdout/stderr on macOS. Reaches only what the system
    /// persisted, so an app's debug entries are never here — follow with
    /// '--level debug' to see those. Not available for physical devices.
    #[arg(long, value_name = "DUR")]
    pub last: Option<String>,

    /// Stop following as soon as a line contains TEXT, and exit 0 — 'run this,
    /// wait for that' as one call, instead of a background stream and a guessed
    /// sleep. Plain substring (not a pattern), matched against the rendered
    /// line, so it reads the same as what prints.
    #[arg(long, value_name = "TEXT", conflicts_with = "last")]
    pub until: Option<String>,

    /// Give up following after DUR — e.g. '30s', '2m', '1h'. On its own it
    /// bounds the follow and exits 0; with '--until' it is the deadline for the
    /// match, and missing it exits non-zero.
    #[arg(long, value_name = "DUR", conflicts_with = "last", value_parser = parse_duration)]
    pub timeout: Option<Duration>,

    /// List the app's recent terminations instead of its logs: when each
    /// process ended and why, read from launchd's exit records and the
    /// system's crash reports, and on macOS from sweetpad's own record of the
    /// apps it ran attached. A crash shows its signal, a watchdog or host kill
    /// its reason code and explanation, an exit its status. Covers the last 10m
    /// unless '--last' says otherwise. Simulator and macOS only. On macOS, a
    /// detached launch that exits cleanly or is killed from outside leaves no
    /// record.
    #[arg(
        long,
        conflicts_with_all = ["until", "timeout", "subsystem", "category", "predicate", "level", "source"]
    )]
    pub exits: bool,
}

/// Parse a `30s` / `2m` / `1h` duration; a bare number is seconds.
fn parse_duration(spec: &str) -> Result<Duration, CliError> {
    let bad = || {
        CliError::new(format!(
            "invalid duration {spec:?} — use a count with a unit, e.g. '30s', '2m', '1h'"
        ))
    };
    let spec = spec.trim();
    let (digits, scale) = match spec.strip_suffix(['s', 'm', 'h']) {
        Some(head) => (
            head,
            match spec.as_bytes().last() {
                Some(b'm') => 60,
                Some(b'h') => 3600,
                _ => 1,
            },
        ),
        None => (spec, 1),
    };
    let count: u64 = digits.parse().map_err(|_| bad())?;
    if count == 0 {
        return Err(bad());
    }
    Ok(Duration::from_secs(count * scale))
}

/// The `--until` stop condition, shared by the os_log stream and (on macOS) the
/// captured stdout tail so a match on either ends the follow. Sighting is
/// recorded in `hit`; ending the follow means SIGTERM-ing the `log stream`
/// child, whose EOF unblocks the reader.
struct UntilWatch {
    text: String,
    hit: Arc<AtomicBool>,
    /// The `log stream` child to end on a match. `None` under '--source stdout',
    /// where the tail owns the thread and returns on its own.
    stream_pid: Option<u32>,
}

impl UntilWatch {
    /// Record a sighting when `rendered` contains the watched text, and end the
    /// follow. Returns whether this line matched.
    fn sees(&self, rendered: &str) -> bool {
        if self.hit.load(Ordering::Relaxed) || !rendered.contains(&self.text) {
            return false;
        }
        self.hit.store(true, Ordering::Relaxed);
        if let Some(pid) = self.stream_pid {
            process::terminate(pid);
        }
        true
    }
}

/// Where a lifecycle stage acts: the default simulator flow, or a
/// connected physical device.
#[derive(Debug, Clone, Default, clap::Args)]
pub struct StageTargetArgs {
    /// Act on a connected physical device instead of a simulator.
    #[arg(long, help_heading = crate::cli::TARGET_SELECTION)]
    pub device: bool,

    /// Specific device UDID/name (implies --device).
    #[arg(long = "device-id", help_heading = crate::cli::TARGET_SELECTION)]
    pub device_id: Option<String>,

    /// Act on the native macOS app ('--on mac' is the same thing).
    #[arg(
        long,
        conflicts_with_all = ["device", "device_id"],
        help_heading = crate::cli::TARGET_SELECTION
    )]
    pub mac: bool,
}

/// Which of the app's containers `app container` prints.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, clap::ValueEnum)]
pub enum ContainerKind {
    /// The app's data container, holding Documents, Library, and tmp (the
    /// default).
    #[default]
    Data,
    /// The installed '.app' bundle.
    App,
    /// Every App Group container the app is entitled to.
    Groups,
}

impl ContainerKind {
    /// The name `simctl get_app_container` and the JSON payload both use.
    fn as_str(self) -> &'static str {
        match self {
            ContainerKind::Data => "data",
            ContainerKind::App => "app",
            ContainerKind::Groups => "groups",
        }
    }
}

#[derive(Debug, Subcommand)]
pub enum Action {
    /// Build, install, launch, and follow logs; at an interactive terminal,
    /// press 'r' to rebuild on demand.
    Run(RunArgs),
    /// Build and install, without launching.
    Install {
        #[command(flatten)]
        target: crate::cli::BuildTargetArgs,
        #[command(flatten)]
        stage: StageTargetArgs,
        #[command(flatten)]
        if_busy: sim_hold::IfBusyArgs,
        #[command(flatten)]
        xcodebuild: XcodebuildArgs,
    },
    /// Launch an already-installed app.
    Launch {
        #[command(flatten)]
        target: crate::cli::BuildTargetArgs,
        #[command(flatten)]
        stage: StageTargetArgs,
        #[command(flatten)]
        if_busy: sim_hold::IfBusyArgs,
        #[command(flatten)]
        launch: LaunchArgs,
        /// Where the build put its products, for a build that ran with
        /// '-- -derivedDataPath DIR'. A relative DIR resolves the way the
        /// build's did, against the directory holding the project.
        #[arg(long = "derived-data-path", value_name = "DIR")]
        derived_data_path: Option<std::path::PathBuf>,
    },
    /// Debug under lldb: on a simulator, launch suspended and attach; on
    /// macOS, hand the executable to lldb and 'run' it. '--batch' drives lldb
    /// non-interactively from '--cmd' commands, for scripts and agents.
    Debug {
        #[command(flatten)]
        target: crate::cli::BuildTargetArgs,
        #[command(flatten)]
        stage: StageTargetArgs,
        #[command(flatten)]
        if_busy: sim_hold::IfBusyArgs,
        #[command(flatten)]
        launch: LaunchArgs,
        #[command(flatten)]
        batch: DebugBatchArgs,
        #[command(flatten)]
        xcodebuild: XcodebuildArgs,
    },
    /// Run the app under lldb, catch the first Objective-C exception or crash,
    /// print a structured report, and quit. Built for unattended/agent use:
    /// bounded by '--timeout', and the result is the report ('-o json' for the
    /// machine-readable form), not the exit code, which is 0 for any report,
    /// a crash as much as a clean exit. Simulator and macOS only.
    Diagnose {
        #[command(flatten)]
        target: crate::cli::BuildTargetArgs,
        #[command(flatten)]
        stage: StageTargetArgs,
        #[command(flatten)]
        if_busy: sim_hold::IfBusyArgs,
        #[command(flatten)]
        launch: LaunchArgs,
        /// Give up after this many seconds if the app neither crashes nor
        /// exits, killing it and reporting a timeout (0 disables). Default 30.
        #[arg(long, value_name = "SECS", default_value_t = 30)]
        timeout: u64,
        #[command(flatten)]
        xcodebuild: XcodebuildArgs,
    },
    /// Remove the app from a simulator or device.
    Uninstall {
        #[command(flatten)]
        target: crate::cli::BuildTargetArgs,
        #[command(flatten)]
        stage: StageTargetArgs,
    },
    /// Stream the running app's logs — simulator, device, or macOS. Uses the
    /// last-launched app when one is recorded; otherwise resolves the build
    /// target. On macOS it follows both the app's os_log and the stdout/stderr a
    /// detached launch captured ('--source' narrows this); '--last <dur>' prints
    /// recent history and exits instead of following, and '--exits' lists when
    /// the app's processes ended and why. With --json, emits one JSON object
    /// per line instead of the rendered text ('--exits' emits one report).
    Logs {
        #[command(flatten)]
        target: crate::cli::BuildTargetArgs,
        #[command(flatten)]
        stage: StageTargetArgs,
        #[command(flatten)]
        filters: LogFilterArgs,
    },
    /// Terminate the running app (the last-launched one when recorded).
    Stop {
        #[command(flatten)]
        target: crate::cli::BuildTargetArgs,
        #[command(flatten)]
        stage: StageTargetArgs,
    },
    /// Open a URL on a simulator (deep links / universal links).
    OpenUrl {
        /// The URL to open (e.g. 'myapp://path' or 'https://example.com/x').
        url: String,
        /// Simulator name or UDID to open it on (defaults to the booted one).
        #[arg(long)]
        simulator: Option<String>,
    },
    /// Print the path of the app's data container, its installed '.app', or
    /// its App Group containers, on a simulator or for a sandboxed macOS app.
    /// Only the path goes to stdout, so 'cd "$(sweetpad app container)"'
    /// works. Uses the last-launched app when one is recorded; otherwise
    /// resolves the build target.
    Container {
        #[command(flatten)]
        target: crate::cli::BuildTargetArgs,
        #[command(flatten)]
        stage: StageTargetArgs,
        /// Which container to print. 'groups' prints one 'id  path' line per
        /// App Group.
        #[arg(long, value_enum, default_value_t = ContainerKind::Data)]
        kind: ContainerKind,
    },
    /// Save a PNG screenshot of the running app: a macOS app's window, or
    /// the simulator it launched on.
    Screenshot(ScreenshotArgs),
    /// Sample the running app for a few seconds and say what its main thread
    /// was doing: idle in its run loop, blocked on a lock or queue, or busy
    /// running code. The full 'sample' report is saved too. macOS and
    /// simulator apps.
    Sample(SampleArgs),
    /// Inspect or drive a running macOS app's UI through accessibility
    /// ('ui' alone runs 'ui tree').
    Ui {
        #[command(subcommand)]
        action: Option<UiAction>,
    },
}

/// The `app ui` verbs (CLI_DESIGN §9i).
#[derive(Debug, Subcommand)]
pub enum UiAction {
    /// Print the app's accessibility tree — every element it exposes, with
    /// the labels and roles the other verbs match on.
    Tree(UiTreeArgs),
    /// Press a control (the 'AXPress' action a button or menu item offers).
    Click(UiSelectArgs),
    /// Replace a text field's contents (sets 'AXValue'; this is not
    /// keystroke synthesis, so an app watching for individual key events may
    /// not react).
    Type(UiTypeArgs),
}

/// How every `app ui` verb finds the running macOS app.
#[derive(Debug, clap::Args)]
pub struct UiAppArgs {
    #[command(flatten)]
    pub target: crate::cli::BuildTargetArgs,

    /// Drive this process directly, skipping app resolution (for macOS
    /// processes sweetpad didn't launch).
    #[arg(long, value_name = "PID")]
    pub pid: Option<i32>,
}

/// Flags for `app ui tree`.
#[derive(Debug, clap::Args)]
pub struct UiTreeArgs {
    #[command(flatten)]
    pub app: UiAppArgs,

    /// How many levels below the application element to descend.
    #[arg(long, value_name = "N", default_value_t = 20)]
    pub depth: usize,
}

/// Which element a verb acts on. Matching nothing, or several without
/// '--nth', is an error rather than a guess.
#[derive(Debug, clap::Args)]
pub struct UiQueryArgs {
    /// The element's identifier or visible label. Exact matches win over
    /// substring ones, and case is ignored.
    #[arg(long, value_name = "TEXT")]
    pub label: Option<String>,

    /// Restrict to one role, e.g. 'button', 'textfield', 'menuitem' (the
    /// 'AX' prefix is optional).
    #[arg(long, value_name = "ROLE")]
    pub role: Option<String>,

    /// Which match to take when several tie: 1-based, front-to-back.
    #[arg(long, value_name = "N")]
    pub nth: Option<usize>,
}

/// Flags for `app ui click`.
#[derive(Debug, clap::Args)]
pub struct UiSelectArgs {
    #[command(flatten)]
    pub app: UiAppArgs,
    #[command(flatten)]
    pub query: UiQueryArgs,
}

/// Flags for `app ui type`.
#[derive(Debug, clap::Args)]
pub struct UiTypeArgs {
    /// The text to put in the field.
    pub text: String,
    #[command(flatten)]
    pub app: UiAppArgs,
    #[command(flatten)]
    pub query: UiQueryArgs,
}

/// Flags for `app screenshot` (CLI_DESIGN §9h).
#[derive(Debug, clap::Args)]
pub struct ScreenshotArgs {
    #[command(flatten)]
    pub target: crate::cli::BuildTargetArgs,

    /// File to write the screenshot to (default:
    /// ./sweetpad-shots/<app>-<time>.png).
    // `--output-file`, not `--output`: the global `-o/--output` selects the
    // output *mode* (json/ndjson) on every command, so it owns that flag.
    #[arg(long = "output-file")]
    pub output_file: Option<std::path::PathBuf>,

    /// Which window to capture when the app has several: 1-based,
    /// front-to-back (default: the frontmost).
    #[arg(long, value_name = "N")]
    pub window: Option<usize>,

    /// Capture this process's window directly, skipping app resolution
    /// (for macOS processes sweetpad didn't launch).
    #[arg(long, value_name = "PID")]
    pub pid: Option<i32>,

    /// Also copy the screenshot to the clipboard.
    #[arg(long)]
    pub clipboard: bool,
}

/// Flags for `app sample` (CLI_DESIGN §9r).
#[derive(Debug, clap::Args)]
pub struct SampleArgs {
    #[command(flatten)]
    pub target: crate::cli::BuildTargetArgs,

    /// How long to sample for, in seconds (1 to 60).
    #[arg(
        long,
        value_name = "SECS",
        default_value_t = 3,
        value_parser = clap::value_parser!(u64).range(1..=60)
    )]
    pub seconds: u64,

    /// File to write the full 'sample' report to (default: a timestamped file
    /// under sweetpad's state directory).
    #[arg(long = "output-file")]
    pub output_file: Option<std::path::PathBuf>,

    /// Sample this process directly, skipping app resolution (for processes
    /// sweetpad didn't launch).
    #[arg(long, value_name = "PID")]
    pub pid: Option<i32>,
}

impl Action {
    /// The default action for a bare `sweetpad app`: `app run` with no flags.
    /// clap never parses `RunArgs` on this path, so its `env = …` attrs never
    /// run — the `SWEETPAD_*` layer is folded in by hand, or a bare
    /// `sweetpad app` would silently ignore an env context that
    /// `sweetpad app run` honors.
    #[must_use]
    pub fn default_run() -> Self {
        let env = crate::cli::Targeting::from_env();
        Action::Run(RunArgs {
            target: crate::cli::BuildTargetArgs {
                scheme: crate::cli::SchemeArgs {
                    container: crate::cli::ContainerArgs {
                        workspace: env.workspace,
                        project: env.project,
                    },
                    scheme: env.scheme,
                },
                configuration: env.configuration,
                destination: env.destination,
                on: env.on,
                sdk: env.sdk,
            },
            ..RunArgs::default()
        })
    }
}

/// Settle hot reload for a run: the `--hot` flag, else the project's
/// `[run] hot` default (opted out per run with `--no-hot`); the recompiler
/// from `--hot-recompiler`, else `[run] hot_recompiler`. Target enforcement
/// (simulator or mac) stays in [`run_hot_session`]; here a `[run] hot = true`
/// project default is simply ignored for `--device` runs rather than erroring
/// on a committed file.
fn hot_settings(ctx: &Context, args: &RunArgs) -> (bool, Mode) {
    // Silent, like every other pre-flight peek at the project file: `plan`
    // resolves for real a moment later, and `container` narrates its discovery
    // — twice would be this lookup's only visible effect.
    let run_defaults = resolve::container_silently(ctx)
        .map(|c| ctx.project_file(&c).run.clone())
        .unwrap_or_default();
    let default_hot = run_defaults.hot.unwrap_or(false) && !args.device && args.device_id.is_none();
    let hot = !args.no_hot && (args.hot || default_hot);
    let config_mode = run_defaults.hot_recompiler.as_deref().and_then(|s| {
        let mode = Mode::parse(s);
        if mode.is_none() {
            ctx.out.warn(&format!(
                "sweetpad.toml: unknown [run] hot_recompiler {s:?} (use resolver|buildlog)"
            ));
        }
        mode
    });
    let hot_mode = args
        .hot_recompiler
        .map(HotRecompiler::mode)
        .or(config_mode)
        .unwrap_or(Mode::Resolver);
    (hot, hot_mode)
}

/// The two hot-reload recompilers (see CLI_DESIGN §9d).
#[derive(Debug, Clone, Copy, clap::ValueEnum)]
pub enum HotRecompiler {
    /// Robust whole-module recompiles via the build-settings resolver (default).
    Resolver,
    /// Fast single-file recompiles recovered from the build transcript.
    Buildlog,
}

impl HotRecompiler {
    fn mode(self) -> Mode {
        match self {
            HotRecompiler::Resolver => Mode::Resolver,
            HotRecompiler::Buildlog => Mode::BuildLog,
        }
    }
}

#[allow(clippy::too_many_lines)] // one arm per verb, each a flat hand-off
pub fn run(ctx: &mut Context, action: &Action) -> CommandResult {
    match action {
        Action::Run(args) => {
            ctx.targeting = args.target.clone().into();
            ctx.targeting.if_busy = args.if_busy.if_busy;
            settle_mode(ctx, args.mac, args.device, args.device_id.as_deref())?;
            let (hot, hot_mode) = hot_settings(ctx, args);
            let passthrough =
                ctx.xcodebuild_args(xcodebuild::Action::Build, &args.xcodebuild.passthrough)?;
            // The live build-and-run session streams its own output until you quit.
            run_app(
                ctx,
                &RunOpts {
                    device: args.device || args.device_id.is_some(),
                    device_id: args.device_id.as_deref(),
                    mac: args.mac,
                    no_logs: args.no_logs,
                    detach: args.detach,
                    hot,
                    hot_explicit: args.hot,
                    hot_mode,
                    hot_selfcheck: args.hot_selfcheck.as_deref(),
                    keep_sandbox: args.keep_sandbox,
                    hot_entitlements: args.hot_entitlements.as_deref(),
                    launch: &args.launch,
                    passthrough: &passthrough,
                    uses: Uses::App("sweetpad run"),
                },
            )
        }
        Action::Install {
            target,
            stage,
            if_busy,
            xcodebuild,
        } => {
            ctx.targeting = target.clone().into();
            ctx.targeting.if_busy = if_busy.if_busy;
            settle_stage_mode(ctx, stage)?;
            simple(
                ctx,
                Stage::Install,
                &LaunchArgs::default(),
                stage,
                &xcodebuild.passthrough,
            )
        }
        Action::Launch {
            target,
            stage,
            if_busy,
            launch,
            derived_data_path,
        } => {
            ctx.targeting = target.clone().into();
            ctx.targeting.if_busy = if_busy.if_busy;
            settle_stage_mode(ctx, stage)?;
            // Planned with, never passed on: `launch` spawns no xcodebuild.
            let located: Vec<String> = derived_data_path
                .iter()
                .flat_map(|dir| ["-derivedDataPath".to_string(), dir.display().to_string()])
                .collect();
            simple(ctx, Stage::Launch, launch, stage, &located)
        }
        Action::Debug {
            target,
            stage,
            if_busy,
            launch,
            batch,
            xcodebuild,
        } => {
            ctx.targeting = target.clone().into();
            ctx.targeting.if_busy = if_busy.if_busy;
            settle_stage_mode(ctx, stage)?;
            let passthrough =
                ctx.xcodebuild_args(xcodebuild::Action::Build, &xcodebuild.passthrough)?;
            debug(ctx, stage, launch, batch, &passthrough)
        }
        Action::Diagnose {
            target,
            stage,
            if_busy,
            launch,
            timeout,
            xcodebuild,
        } => {
            ctx.targeting = target.clone().into();
            ctx.targeting.if_busy = if_busy.if_busy;
            settle_stage_mode(ctx, stage)?;
            let passthrough =
                ctx.xcodebuild_args(xcodebuild::Action::Build, &xcodebuild.passthrough)?;
            diagnose(ctx, stage, launch, *timeout, &passthrough)
        }
        Action::Uninstall { target, stage } => {
            ctx.targeting = target.clone().into();
            settle_stage_mode(ctx, stage)?;
            simple(ctx, Stage::Uninstall, &LaunchArgs::default(), stage, &[])
        }
        Action::Logs {
            target,
            stage,
            filters,
        } => {
            ctx.targeting = target.clone().into();
            settle_stage_mode(ctx, stage)?;
            simple_logs(ctx, stage, filters)
        }
        Action::Stop { target, stage } => {
            ctx.targeting = target.clone().into();
            settle_stage_mode(ctx, stage)?;
            simple(ctx, Stage::Stop, &LaunchArgs::default(), stage, &[])
        }
        Action::OpenUrl { url, simulator } => open_url(ctx, url, simulator.as_deref()),
        Action::Container {
            target,
            stage,
            kind,
        } => {
            ctx.targeting = target.clone().into();
            settle_stage_mode(ctx, stage)?;
            container(ctx, stage, *kind)
        }
        Action::Screenshot(args) => {
            ctx.targeting = args.target.clone().into();
            screenshot(ctx, args)
        }
        Action::Sample(args) => {
            ctx.targeting = args.target.clone().into();
            sample(ctx, args)
        }
        Action::Ui { action } => ui(ctx, action.as_ref()),
    }
}

/// One mode-flag policy for every `app` verb that takes the mode flags, `run`
/// and the lifecycle stages alike: a typed `--mac`, `--device` or
/// `--device-id` beats an env-sourced `SWEETPAD_ON` or `SWEETPAD_DESTINATION`
/// (instead of silently losing to it), and a typed `--on` or `--destination`
/// alongside one is rejected before any project is looked for.
fn settle_mode(
    ctx: &mut Context,
    mac: bool,
    device: bool,
    device_id: Option<&str>,
) -> Result<(), CliError> {
    let mode = if mac {
        Some("--mac")
    } else if device_id.is_some() {
        Some("--device-id")
    } else if device {
        Some("--device")
    } else {
        None
    };
    crate::cli::settle_mode_flag(&mut ctx.targeting, mode)
}

/// [`settle_mode`] for the verbs that take [`StageTargetArgs`].
fn settle_stage_mode(ctx: &mut Context, stage: &StageTargetArgs) -> Result<(), CliError> {
    settle_mode(ctx, stage.mac, stage.device, stage.device_id.as_deref())
}

/// Open a URL on a simulator. Unlike the install/launch lifecycle, this needs
/// no scheme or build — just a target simulator — so it resolves one directly
/// rather than going through the build plan.
fn open_url(ctx: &mut Context, url: &str, simulator: Option<&str>) -> CommandResult {
    let sims = simctl::list()?;
    let sim = resolve::select_own_simulator(ctx, &sims, simulator, "--simulator <name|udid>")?;
    if !sim.is_booted() {
        ctx.out
            .step("Booting simulator", || simctl::boot(&sim.udid))?;
    }
    simctl::open_url(&sim.udid, url)?;
    Ok(Rendered::data(OpenUrlReport {
        udid: sim.udid.clone(),
        url: url.to_string(),
        label: sim.label(),
    }))
}

/// The result of `app open-url`: a confirmation note in human mode, or
/// `{ udid, url }` in the JSON envelope.
struct OpenUrlReport {
    udid: String,
    url: String,
    label: String,
}

impl Render for OpenUrlReport {
    fn human(&self, out: &Output) {
        out.note(&format!("Opened {} on {}", self.url, self.label));
    }

    fn json(&self) -> serde_json::Value {
        serde_json::json!({ "udid": self.udid, "url": self.url })
    }
}

/// Options for `app run`, gathered from the flags.
#[allow(clippy::struct_excessive_bools)] // independent CLI toggles, not a state machine
struct RunOpts<'a> {
    device: bool,
    device_id: Option<&'a str>,
    mac: bool,
    no_logs: bool,
    /// `--detach`: launch and return, leaving the app running.
    detach: bool,
    hot: bool,
    /// Whether `--hot` was typed (vs. the `[run] hot` config default) — a
    /// config default is silently ignored for non-simulator targets, and
    /// yields to the flags a hot session refuses, instead of erroring on a
    /// committed file.
    hot_explicit: bool,
    hot_mode: Mode,
    hot_selfcheck: Option<&'a Path>,
    /// `--keep-sandbox`: don't auto-strip a hot macOS build's App Sandbox.
    keep_sandbox: bool,
    /// `--hot-entitlements`: sign the hot macOS build with this file.
    hot_entitlements: Option<&'a Path>,
    /// Launch args/env/wait-for-debugger for the app process.
    launch: &'a LaunchArgs,
    /// Extra xcodebuild arguments (after `--`), passed through verbatim.
    passthrough: &'a [String],
    /// What the verb does to a simulator.
    uses: Uses,
}

/// What a verb does to the simulator it resolves, which decides whether it may
/// land on one another checkout is using ([`sim_hold`]). Each carries the name
/// the other checkout's messages call it by.
#[derive(Clone, Copy)]
enum Uses {
    /// Opens an app, which holds the simulator for as long as it stays open.
    App(&'static str),
    /// Changes what is installed, and is done with it.
    Briefly(&'static str),
    /// Looks at, stops or removes what is there, which disturbs no one else
    /// enough to ask.
    Nothing,
}

/// Where the app runs.
enum Target {
    Simulator(String),
    Device(String),
    Mac,
    /// A Swift package executable, run on the host via `swift run <product>`.
    SpmRun(String),
}

/// A fully-resolved run: container/scheme/configuration/destination plus the
/// concrete target to deploy onto.
struct RunPlan {
    resolved: Resolved,
    scheme: String,
    configuration: String,
    destination: String,
    target: Target,
    /// Build with the hot-reload flags (`-interposable` + frontend command lines).
    hot: bool,
    /// The entitlements file a hot macOS build signs with — the ephemeral
    /// sandbox-stripped copy or a `--hot-entitlements` file (§9d zero-config
    /// sandbox stripping). Settled once in [`plan`], so session rebuilds
    /// (`r`) keep the same signing posture.
    hot_entitlements: Option<std::path::PathBuf>,
    /// Launch args/env/wait-for-debugger for the app process.
    launch: LaunchArgs,
    /// Whether sweetpad put [`IGNORE_PERSISTENCE`] into `launch.args`
    /// itself, rather than the caller or the scheme. AppKit's note that the
    /// key took effect is then about sweetpad's launch, not the app, and the
    /// session leaves it out of the app's output ([`is_persistence_note`]).
    /// A detached launch records it in its captured file's header, so `app
    /// logs` leaves it out there too ([`CapturedLog`]).
    added_ignore_persistence: bool,
    /// Whether a build of this macOS app opts its own log subsystems into the
    /// unified log's private data before it launches ([`private_logs`]). Off
    /// for any other target, an iOS app on the Mac, `app debug` and `app
    /// diagnose`, and `[run] private_logs = false`.
    private_logs: bool,
    /// Extra xcodebuild arguments (after `--`), passed through verbatim.
    passthrough: Vec<String>,
    /// The simulator this run holds for its checkout, when sweetpad keeps
    /// track of it.
    held: Option<simctl::Simulator>,
    /// The project's `[linux]` table (see [`xcodebuild::BuildPlan::linux`]).
    linux: crate::cli::config::LinuxDefaults,
}

impl RunPlan {
    /// The simctl launch options for this plan (env `SIMCTL_CHILD_`-prefixed).
    fn simctl_launch<'a>(
        &'a self,
        env: &'a [(String, String)],
    ) -> crate::cli::simctl::LaunchOptions<'a> {
        crate::cli::simctl::LaunchOptions {
            args: &self.launch.args,
            env,
            wait_for_debugger: self.launch.wait_for_debugger,
        }
    }
}

impl RunPlan {
    fn build_plan(&self) -> xcodebuild::BuildPlan<'_> {
        xcodebuild::BuildPlan {
            action: xcodebuild::BuildAction::Build,
            container: &self.resolved.container,
            scheme: &self.scheme,
            configuration: &self.configuration,
            destination: Some(&self.destination),
            sdk: self.resolved.sdk.as_deref(),
            clean: false,
            hot: self.hot,
            hot_entitlements: self.hot_entitlements.as_deref(),
            result_bundle: Some(xcodebuild::build_result_bundle(&self.resolved.container)),
            passthrough: &self.passthrough,
            linux: Some(&self.linux),
        }
    }

    fn run_build(
        &self,
        out: &Output,
    ) -> Result<Option<crate::cli::buildlog::BuildStats>, CliError> {
        let build = self.build_plan();
        match crate::cli::swbuild::Engine::selected()? {
            crate::cli::swbuild::Engine::SwiftBuild => crate::cli::swbuild::run(&build, out),
            crate::cli::swbuild::Engine::Xcodebuild => build.run(out),
        }
    }

    /// Locate the app this plan builds: the same [`xcodebuild::located`] the
    /// build side reports its product from, so the two can't disagree about
    /// where the `.app` landed. The scheme's Run action and the destination
    /// narrow multi-app schemes (iOS + watch companion, a helper app) to the
    /// app that actually runs there. Swift packages never reach here: they run
    /// via `swift run`, not a build/install/launch.
    fn located(&self) -> Result<xcodebuild::Located, CliError> {
        xcodebuild::located(&self.build_plan())
    }

    /// The built `.app`: [`located`](Self::located)'s bundle.
    fn app_bundle(&self) -> Result<AppBundle, CliError> {
        Ok(self.located()?.app)
    }
}

/// Whether this run drives a hot-reload session. A typed `--hot` holds for any
/// target — [`run_hot_session`] is what refuses devices and SPM executables —
/// while the `[run] hot = true` config default auto-applies to simulators
/// only: on macOS you type `--hot`, so a committed file can't break `--on mac`,
/// device, or SPM runs. The flag-gated variants are pre-filtered in
/// `hot_settings`, but only the resolved plan knows about `--on` and remembered
/// macOS destinations, so the decision lands here.
fn session_hot(hot: bool, explicit: bool, target: &Target) -> bool {
    hot && (explicit || matches!(target, Target::Simulator(_)))
}

/// Refuse `flag`, which a typed `--hot` session can't honor, with `why`: the
/// reason or the fix. The `[run] hot = true` default never gets here; it
/// yields to these flags instead ([`hot_default_yields_to`]).
fn refuse_under_hot(flag: &str, why: &str) -> CliError {
    CliError::new(format!("{flag} isn't supported with --hot; {why}")).kind(ErrorKind::Usage)
}

/// The note for a `[run] hot = true` default that yields to the run's own
/// flags, or `None` when none of them asks for a run a hot session can't be:
/// `--no-logs` and `--detach` launch and return, and `--wait-for-debugger`
/// starts the app suspended. The flags were typed for this run and the
/// default was not, so the run they ask for wins, as it does over a busy
/// port or a missing injection client.
fn hot_default_yields_to(no_logs: bool, detach: bool, wait_for_debugger: bool) -> Option<String> {
    let flags: Vec<&str> = [
        (no_logs, "'--no-logs'"),
        (detach, "'--detach'"),
        (wait_for_debugger, "'--wait-for-debugger'"),
    ]
    .into_iter()
    .filter_map(|(set, flag)| set.then_some(flag))
    .collect();
    (!flags.is_empty()).then(|| {
        format!(
            "hot reload off for this run: the '[run] hot = true' default yields to {}",
            flags.join(" and ")
        )
    })
}

/// Why a hot session of `plan` would have no injection client, found without
/// building. `None` when there is one, or when the destination isn't one hot
/// reload injects into ([`run_hot_session`] refuses those itself).
fn missing_hot_client(plan: &RunPlan) -> Option<String> {
    let sdk = inject::sdk_for_destination(&plan.destination)?;
    inject::client::check_available(sdk, hot_dylib_override().as_deref()).err()
}

/// `SWEETPAD_HOTRELOAD_DYLIB`: the injection client to use in place of the
/// bundled one.
fn hot_dylib_override() -> Option<std::path::PathBuf> {
    std::env::var_os("SWEETPAD_HOTRELOAD_DYLIB").map(std::path::PathBuf::from)
}

/// Whether machine-readable output was asked for, and this invocation streams —
/// so there is no coherent one-shot payload to emit. `--no-logs` and `--detach`
/// deploy and return, so they *do* have one; the session forms print logs until
/// you quit, and a `--json` run of those would emit a silent build followed by
/// human-formatted logs.
fn streaming_under_machine_output(out: &Output, streams: bool) -> Option<CliError> {
    (streams && (out.is_json() || out.is_ndjson())).then(|| {
        CliError::new(
            "this 'app run' streams a live session and has no machine-readable form; add \
             '--no-logs' (build, install, launch, and exit) or '--detach', or use \
             'build start -o ndjson', 'app install'/'app launch --json', and \
             'app logs -o ndjson' as separate steps",
        )
        .kind(ErrorKind::Usage)
    })
}

fn run_app(ctx: &mut Context, opts: &RunOpts) -> CommandResult {
    // Refuse before resolving anything when the flags alone settle it: without
    // `--no-logs`/`--detach` every path streams, whatever the target turns out
    // to be.
    if let Some(e) = streaming_under_machine_output(&ctx.out, !(opts.no_logs || opts.detach)) {
        return Err(e);
    }

    let mut plan = plan(ctx, opts)?;

    // This narrowed value drives the session dispatch below; clearing
    // `plan.hot` also drops the hot-only build flags and the summary's "hot
    // reload on" tag.
    let mut hot = session_hot(opts.hot, opts.hot_explicit, &plan.target);

    // A committed default yields to the flags that ask for a run a hot
    // session can't be, so the agent-facing `--no-logs` works in any
    // project. Only a typed `--hot` refuses them, below.
    if hot
        && !opts.hot_explicit
        && let Some(note) =
            hot_default_yields_to(opts.no_logs, opts.detach, plan.launch.wait_for_debugger)
    {
        ctx.out.note(&note);
        hot = false;
    }

    // The same rule applied to a busy injection port: one `--hot` session owns
    // `:8887`, and a committed default must not turn "another session is
    // already running" into a failed run. A typed `--hot` still fails loudly
    // inside `run_hot_session`.
    if hot && !opts.hot_explicit && !inject::server::port_available() {
        let who = inject::server::port_holder()
            .map_or_else(|| "another session".to_string(), |pid| format!("pid {pid}"));
        ctx.out.warn(&format!(
            "hot reload off for this run: {who} holds 127.0.0.1:8887. The \
             '[run] hot = true' default yields; type '--hot' to fail instead"
        ));
        hot = false;
    }
    // And to a sweetpad with no injection client, such as a build from source
    // that never ran the client's build script.
    if hot
        && !opts.hot_explicit
        && let Some(why) = missing_hot_client(&plan)
    {
        ctx.out.warn(&format!(
            "hot reload off for this run: {why}. The '[run] hot = true' default yields; \
             type '--hot' to fail instead"
        ));
        hot = false;
    }
    plan.hot = hot;
    let plan = plan;

    // The hot session launches without debugger suspension and owns the log
    // stream as part of its UI. A typed `--hot` is refused the flags it can't
    // honor instead of silently dropping them; the default yielded above.
    if hot && plan.launch.wait_for_debugger {
        return Err(refuse_under_hot(
            "--wait-for-debugger",
            "run without --hot to attach a debugger at launch",
        ));
    }
    if hot && opts.no_logs {
        return Err(refuse_under_hot(
            "--no-logs",
            "the hot session streams logs as part of its UI",
        ));
    }
    if (opts.keep_sandbox || opts.hot_entitlements.is_some()) && !matches!(plan.target, Target::Mac)
    {
        return Err(CliError::new(
            "--keep-sandbox and --hot-entitlements apply to a hot macOS build (only a macOS \
             product carries the App Sandbox entitlement this strips)",
        ));
    }
    if hot && opts.detach {
        return Err(refuse_under_hot(
            "--detach",
            "hot reload has to stay attached to recompile and inject (press 'd' in the \
             session to detach and leave it running)",
        ));
    }

    // The rest is settled by the resolved plan: a hot session streams by
    // definition, and an SPM executable builds *and* runs in one `swift run`,
    // so its output is the program's own.
    if let Some(e) =
        streaming_under_machine_output(&ctx.out, hot || matches!(plan.target, Target::SpmRun(_)))
    {
        return Err(e);
    }

    // A typed `--hot` with no client to inject fails here, before a build
    // is spent on an app the session couldn't hot reload.
    if hot && let Some(why) = missing_hot_client(&plan) {
        return Err(CliError::new(why).kind(ErrorKind::ToolMissing));
    }

    print_summary(ctx, &plan);

    // Bring the Simulator window up so the running app is visible. Best-effort and
    // once per run — rebuilds reuse the same window, and only a simulator has a UI
    // to reveal (devices and macOS don't).
    if matches!(plan.target, Target::Simulator(_)) {
        let _ = simctl::open_app();
    }

    let result = if hot {
        // Hot reload owns its own build + launch + watch session (simulator or mac).
        run_hot_session(ctx, &plan, opts.hot_mode, opts.hot_selfcheck).map(|()| Rendered::Streamed)
    } else if matches!(plan.target, Target::SpmRun(_)) {
        // A Swift package executable builds, runs, and streams in one `swift run`;
        // there's no separate log stream to background, so it stays a one-shot.
        deploy(ctx, &plan).map(|_| Rendered::Streamed)
    } else if opts.detach {
        // --detach: deploy and return, leaving the app running.
        deploy_detached(ctx, &plan).map(Rendered::data)
    } else if opts.no_logs {
        // --no-logs: deploy and return, no session.
        deploy(ctx, &plan).map(Rendered::data)
    } else if ctx.out.is_interactive() {
        // The interactive rebuild session: output streams in the background and
        // `r` rebuilds+relaunches on demand.
        run_session(ctx, &plan).map(|()| Rendered::Streamed)
    } else {
        // Non-interactive (CI/piped): one-shot launch + inline follow until Ctrl-C.
        follow_once(ctx, &plan).map(|()| Rendered::Streamed)
    };

    // Record the launch only once it actually happened: an `Ok` result means the
    // app built and launched, so the state never advertises a `last launched`
    // bundle that a failed/aborted build never produced. Best-effort.
    if result.is_ok() {
        record_last_launched(ctx, &plan);
    }
    result
}

/// Resolve a full run plan, choosing a simulator (default), a device, or macOS.
#[allow(clippy::too_many_lines)] // one linear ladder per target mode
fn plan(ctx: &mut Context, opts: &RunOpts) -> Result<RunPlan, CliError> {
    let mut resolved = resolve::resolve(ctx)?;
    let schemes = resolve::schemes_for_context(ctx, &resolved.container)?;
    let scheme = resolve::settle_scheme(ctx, &mut resolved, &schemes, true)?;
    let configuration = resolve::settle_configuration(ctx, &mut resolved, Some(&scheme), true)?;

    let (destination, target) = if matches!(resolved.container, resolve::Container::SwiftPackage(_))
    {
        if opts.device || opts.mac || ctx.targeting.on.is_some() {
            return Err(CliError::new(
                "a Swift package executable runs on the host; --device/--mac/--on don't apply",
            ));
        }
        // No xcodebuild destination — `swift run` builds and runs the product.
        (String::new(), Target::SpmRun(scheme.clone()))
    } else if let Some(reference) = ctx.targeting.on.clone() {
        // `--on` picks the concrete target — simulator, device, or Mac — from
        // one human reference; it replaces the --mac/--device mode flags. The
        // Mac fast path skips the simctl spawn it never needs.
        let key = resolved.container.key();
        if resolve::on_is_mac(ctx, &key, &reference) {
            ("platform=macOS".to_string(), Target::Mac)
        } else {
            let sims = simctl::list()?;
            match resolve::resolve_on(ctx, &key, &reference, &sims)? {
                resolve::OnTarget::Mac => ("platform=macOS".to_string(), Target::Mac),
                resolve::OnTarget::Simulator { udid, specifier } => {
                    (specifier, Target::Simulator(udid))
                }
                resolve::OnTarget::Device { udid, specifier } => (specifier, Target::Device(udid)),
            }
        }
    } else if opts.mac {
        ("platform=macOS".to_string(), Target::Mac)
    } else if opts.device {
        let devices = devicectl::list()?;
        let dev = if let Some(id) = opts.device_id {
            devicectl::find(&devices, id).ok_or_else(|| {
                CliError::new(format!("no device matching {id:?}"))
                    .kind(ErrorKind::TargetResolution)
            })?
        } else {
            let labels: Vec<String> = devices.iter().map(devicectl::Device::label).collect();
            let chosen = resolve::choose(ctx, "device", None, &labels)?;
            devices
                .iter()
                .find(|d| d.label() == chosen)
                .ok_or_else(|| {
                    CliError::new("device not found").kind(ErrorKind::TargetResolution)
                })?
        };
        (dev.destination(), Target::Device(dev.udid.clone()))
    } else {
        // Scheme and configuration are already settled above; resolve only the
        // destination here so the scheme picker doesn't run a second time. A
        // remembered simulator deleted under its pin (an Xcode update)
        // recovers to the picker instead of failing the install. Picks are
        // platform-filtered — a macOS-only scheme goes straight to the Mac.
        let key = resolved.container.key();
        let destination = match resolved.destination.clone() {
            Some(d) => resolve::refresh_stale_destination(
                ctx,
                &mut resolved,
                &key,
                &d,
                &scheme,
                &configuration,
                true,
            )?
            .unwrap_or_else(|| resolve::with_platform(d)),
            None => resolve::pick_destination_for(ctx, &resolved, &scheme, &configuration, true)?,
        };
        let spec = DestinationSpec::parse(&destination);
        if spec.is_macos() {
            // The picker's "My Mac" row (or a config/remembered macOS
            // destination, with or without extra keys like arch=) runs the
            // native-app flow, not a simulator.
            (destination, Target::Mac)
        } else if spec.is_device() {
            // A physical-device destination (platform=iOS,id=…) routes to
            // devicectl — handing its udid to simctl would fail with an
            // unrelated "Invalid device" much later.
            let udid = udid(&destination).map_err(|_| {
                CliError::new(format!(
                    "physical-device destinations need an id= (got {destination:?})"
                ))
                .kind(ErrorKind::TargetResolution)
            })?;
            (destination, Target::Device(udid))
        } else {
            let udid = destination_udid(&destination)?;
            (destination, Target::Simulator(udid))
        }
    };

    let linux = ctx.project_file(&resolved.container).linux.clone();
    let mut plan = RunPlan {
        resolved,
        scheme,
        configuration,
        destination,
        target,
        hot: opts.hot,
        hot_entitlements: None,
        launch: opts.launch.clone(),
        added_ignore_persistence: false,
        private_logs: false,
        passthrough: opts.passthrough.to_vec(),
        held: None,
        linux,
    };
    plan.private_logs = matches!(plan.target, Target::Mac)
        && !designed_for_ipad(&plan.destination)
        && ctx
            .project_file(&plan.resolved.container)
            .run
            .private_logs
            .unwrap_or(true);
    // Settled on the plan, like the macOS pair below, so every launch it
    // drives carries them: a session's relaunches, a detached launch, and
    // lldb's. `swift run` has no scheme to read them from.
    if !matches!(plan.target, Target::SpmRun(_)) {
        add_scheme_launch(&mut plan)?;
        add_xcode_launch_env(&mut plan.launch);
    }
    if matches!(plan.target, Target::Mac) {
        let args = mac_launch_args(&plan.launch.args, plan.launch.restore_state);
        // `mac_launch_args` only ever prepends the pair, so a longer list
        // means sweetpad added it.
        plan.added_ignore_persistence = args.len() > plan.launch.args.len();
        plan.launch.args = args;
    }
    // A hot macOS build may need to sign with an ephemeral sandbox-stripped
    // entitlements file (§9d zero-config sandbox stripping) — settled here so
    // every session build (including `r` rebuilds) carries the override.
    if plan.hot && matches!(plan.target, Target::Mac) {
        plan.hot_entitlements = hot_sandbox_override(ctx, &plan, opts)?;
    }
    let bt = resolve::BuildTarget {
        scheme: plan.scheme.clone(),
        configuration: plan.configuration.clone(),
        destination: plan.destination.clone(),
    };
    // Remember the picks — but a `--mac`/`--device`/`--on`/SPM destination is
    // a one-off mode, never the remembered context (persisting it would
    // silently retarget the next plain `build start`). A *picker* choice —
    // simulator or the "My Mac" row — is exactly what state is for.
    let picker_sourced = ctx.targeting.on.is_none()
        && !opts.mac
        && !opts.device
        && opts.device_id.is_none()
        && !matches!(plan.target, Target::SpmRun(_));
    resolve::remember(ctx, &plan.resolved, &bt, picker_sourced);
    settle_simulator(ctx, &mut plan, opts.uses)?;
    Ok(plan)
}

/// Point the plan at the simulator its checkout uses in place of the resolved
/// one, and claim it when the verb puts something there. Runs after
/// [`resolve::remember`], so the remembered destination stays the simulator
/// that was picked.
fn settle_simulator(ctx: &Context, plan: &mut RunPlan, uses: Uses) -> Result<(), CliError> {
    let Target::Simulator(udid) = &plan.target else {
        return Ok(());
    };
    let (what, app) = match uses {
        Uses::App(what) => (what, true),
        Uses::Briefly(what) => (what, false),
        Uses::Nothing => {
            plan.destination = resolve::own_destination(
                ctx,
                &plan.resolved.container.key(),
                std::mem::take(&mut plan.destination),
            );
            if let Some(own) = DestinationSpec::parse(&plan.destination).id {
                plan.target = Target::Simulator(own);
            }
            return Ok(());
        }
    };
    let claimed = sim_hold::claim(
        ctx,
        &sim_hold::Request {
            container: &plan.resolved.container,
            udid,
            what,
            app,
        },
    )?;
    if let Some(sim) = claimed {
        if !sim.udid.eq_ignore_ascii_case(udid) {
            plan.destination = sim.destination();
            plan.target = Target::Simulator(sim.udid.clone());
        }
        plan.held = Some(sim);
    }
    Ok(())
}

impl RunPlan {
    /// What a launch that returns with its app open says about the simulator
    /// it keeps.
    fn left_open(&self) -> Option<sim_hold::LeftOpen> {
        self.held
            .as_ref()
            .map(|sim| sim_hold::LeftOpen::new(&self.resolved.container.key(), sim))
    }
}

/// Add what the plan's scheme launches the app with, as Xcode's Run applies
/// it ([`sweetpad_lib::scheme::Scheme::launch_settings`]): arguments,
/// environment, and the App Language and App Region flags. Build settings are
/// resolved only when a row refers to one. A scheme with no file adds nothing.
fn add_scheme_launch(plan: &mut RunPlan) -> Result<(), CliError> {
    let Some(scheme) = resolve::parse_scheme(&plan.resolved.container, &plan.scheme) else {
        return Ok(());
    };
    let settings = if scheme.launch_references_settings() {
        expansion_settings(plan, &scheme)?
    } else {
        std::collections::BTreeMap::new()
    };
    let launch = scheme.launch_settings(&settings, sweetpad_lib::scheme::host_language);
    merge_scheme_launch(&mut plan.launch, launch);
    Ok(())
}

/// The build settings `$(VAR)` in the scheme's launch rows expands against:
/// those of the app the plan launches, which the locator picks from the same
/// Run action, unless the Run action's `MacroExpansion` names another target
/// the build resolves.
fn expansion_settings(
    plan: &RunPlan,
    scheme: &sweetpad_lib::scheme::Scheme,
) -> Result<std::collections::BTreeMap<String, String>, CliError> {
    let located = plan.located()?.settings;
    if let Some(other) = scheme
        .launch_macro_expansion
        .as_ref()
        .filter(|m| m.blueprint_name != located.target)
        && let Some(settings) =
            xcodebuild::target_settings(&plan.build_plan(), &other.blueprint_name)?
    {
        return Ok(settings);
    }
    Ok(located.settings)
}

/// The environment Xcode launches every app with, whatever the scheme says:
/// `NSUnbufferedIO=YES` has Foundation leave stdout unbuffered, so a `print`
/// reaches a pipe or a file as it happens. Buffered, it waits for 4 KB to pile
/// up, and a macOS app's output goes through a pipe or file on every launch
/// but a terminal session's.
const XCODE_LAUNCH_ENV: [(&str, &str); 1] = [("NSUnbufferedIO", "YES")];

/// Put [`XCODE_LAUNCH_ENV`] ahead of the scheme's variables and the `--env`s,
/// so either can still set it.
fn add_xcode_launch_env(launch: &mut LaunchArgs) {
    launch.env.splice(
        0..0,
        XCODE_LAUNCH_ENV
            .iter()
            .map(|(key, value)| format!("{key}={value}")),
    );
}

/// Put the scheme's arguments ahead of the `--arg`s and its environment ahead
/// of the `--env`s, so a value typed for this run wins a clash with the
/// scheme's.
fn merge_scheme_launch(launch: &mut LaunchArgs, scheme: sweetpad_lib::scheme::LaunchSettings) {
    launch.args.splice(0..0, scheme.args);
    launch.env.splice(
        0..0,
        scheme
            .env
            .into_iter()
            .map(|(key, value)| format!("{key}={value}")),
    );
}

/// Settle the entitlements story for a hot macOS build (§9d zero-config
/// sandbox stripping): resolve the app target's effective
/// `CODE_SIGN_ENTITLEMENTS`, and when it asserts the App Sandbox, derive the
/// ephemeral stripped copy the build will sign with. `--keep-sandbox` /
/// `[run] auto_unsandbox = false` opt out; `--hot-entitlements FILE`
/// substitutes a caller-supplied plist (a missing FILE is a hard error — an
/// explicit flag must not degrade silently). Every *other* failure
/// (resolver, unreadable plist, strip) warns and falls back to no override,
/// leaving the built-product preflight to explain a still-sandboxed app.
fn hot_sandbox_override(
    ctx: &Context,
    plan: &RunPlan,
    opts: &RunOpts,
) -> Result<Option<std::path::PathBuf>, CliError> {
    use crate::cli::inject::sandbox::{self, SandboxPlan};

    let auto = ctx
        .project_file(&plan.resolved.container)
        .run
        .auto_unsandbox
        .unwrap_or(true);
    let keep = opts.keep_sandbox || !auto;

    // The effective entitlements file: resolved per app target and
    // configuration by the in-process engine, so `$(SRCROOT)` interpolation
    // and conditional `CODE_SIGN_ENTITLEMENTS[sdk=macosx*]` spellings are
    // already applied. A relative value is SRCROOT-relative (how the signer
    // reads it).
    let effective = || -> Result<Option<std::path::PathBuf>, CliError> {
        let target = plan.located()?.settings;
        let Some(value) = target
            .settings
            .get("CODE_SIGN_ENTITLEMENTS")
            .filter(|v| !v.is_empty())
        else {
            return Ok(None);
        };
        let path = std::path::PathBuf::from(value);
        if path.is_absolute() {
            return Ok(Some(path));
        }
        let srcroot = target
            .settings
            .get("SRCROOT")
            .map(std::path::PathBuf::from)
            .ok_or_else(|| CliError::new("resolved settings carry no SRCROOT"))?;
        Ok(Some(srcroot.join(path)))
    };
    // Only resolve when the answer can matter: a user-supplied file skips
    // resolution entirely, and an opted-out run never strips.
    let entitlements = if opts.hot_entitlements.is_some() || keep {
        None
    } else {
        match effective() {
            Ok(e) => e,
            Err(e) => {
                ctx.out.warn(&format!(
                    "hot reload: could not resolve the effective entitlements ({e}); \
                     building without the sandbox strip"
                ));
                return Ok(None);
            }
        }
    };

    match sandbox::plan(
        entitlements.as_deref(),
        opts.hot_entitlements,
        keep,
        &plan.resolved.container.path().display().to_string(),
        &plan.configuration,
    ) {
        Ok(SandboxPlan::Override(file)) => {
            if opts.hot_entitlements.is_some() {
                ctx.out.note(&format!(
                    "hot reload: signing with {} (--hot-entitlements)",
                    file.display()
                ));
            } else {
                ctx.out.note(&format!(
                    "hot reload: running un-sandboxed for injection ({} only, ephemeral) — \
                     app data lives in ~/Library, not the sandbox container",
                    plan.configuration
                ));
            }
            Ok(Some(file))
        }
        Ok(SandboxPlan::Unneeded | SandboxPlan::KeptSandbox) => Ok(None),
        // An explicit --hot-entitlements that can't be used is the user's to
        // fix, not something to quietly build past.
        Err(e) if opts.hot_entitlements.is_some() => Err(CliError::new(e)),
        Err(e) => {
            ctx.out.warn(&format!(
                "hot reload: {e}; building without the sandbox strip"
            ));
            Ok(None)
        }
    }
}

/// A simulator boot kicked off on a background thread so it comes up *while* the
/// project builds, rather than serializing boot-after-build. [`wait`](BgBoot::wait)
/// joins it at the point install/launch needs the device — so the device is up by
/// then, but the boot's seconds overlapped the build instead of adding to it. Every
/// caller must `wait` before any further `simctl boot` on the same device, so the two
/// never run concurrently. A no-op for device/macOS targets (nothing to boot).
struct BgBoot {
    handle: Option<std::thread::JoinHandle<Result<(), CliError>>>,
}

impl BgBoot {
    /// Spawn the boot for a simulator target; do nothing for any other target.
    fn start(target: &Target) -> Self {
        let handle = if let Target::Simulator(udid) = target {
            let udid = udid.clone();
            Some(std::thread::spawn(move || simctl::boot(&udid)))
        } else {
            None
        };
        BgBoot { handle }
    }

    /// Join the background boot, surfacing its result (`Ok` if there was none, e.g. a
    /// non-simulator target or an already-joined handle).
    fn wait(&mut self) -> Result<(), CliError> {
        match self.handle.take() {
            Some(h) => h
                .join()
                .unwrap_or_else(|_| Err(CliError::new("simulator boot thread panicked"))),
            None => Ok(()),
        }
    }
}

/// Build and install onto the target, returning the launchable app. Shared by
/// every flow; the launch step is chosen by the caller.
fn build_and_install(plan: &RunPlan, out: &Output) -> Result<AppBundle, CliError> {
    install_built(plan, out, || plan.run_build(out).map(|_| ()))
}

/// [`build_and_install`] with the build step given, for the debug adapter,
/// which streams the build to the editor and can cancel it.
fn install_built(
    plan: &RunPlan,
    out: &Output,
    build: impl FnOnce() -> CliResult,
) -> Result<AppBundle, CliError> {
    // Boot the simulator while the build runs; joined at the boot step below so it's
    // ready for install without the boot serializing after the build.
    let mut boot = BgBoot::start(&plan.target);
    build()?;
    let app = plan.app_bundle()?;
    let app_path = app.path.display().to_string();
    match &plan.target {
        Target::Simulator(udid) => {
            out.step("Booting simulator", || boot.wait())?;
            out.step("Installing app", || simctl::install(udid, &app_path))?;
        }
        Target::Device(id) => {
            out.step("Installing app on device", || {
                devicectl::install(id, &app_path)
            })?;
        }
        // A macOS app is built in place; there's no install step.
        Target::Mac => opt_into_private_logs(out, plan),
        // SPM executables never reach here (run_app routes them to `swift run`).
        Target::SpmRun(_) => unreachable!("SPM run does not build/install via xcodebuild"),
    }
    Ok(app)
}

/// Opt a macOS build into recording its own logs' private values
/// ([`private_logs`]), when the plan does. Each build that launches the app
/// runs it, [`install_built`] and the session's [`build`]: the edit makes
/// Xcode's next build process the Info.plist and sign the app again, which
/// undoes it. A failure leaves the build's logs redacted, which costs a
/// warning rather than the launch.
fn opt_into_private_logs(out: &Output, plan: &RunPlan) {
    if !plan.private_logs {
        return;
    }
    let Ok(app) = plan.app_bundle() else {
        return;
    };
    match private_logs::opt_in(&app) {
        Ok(added) if !added.is_empty() => out.debug(&format!(
            "re-signed {} to record private log values from {}",
            app.bundle_id,
            added.join(", ")
        )),
        Ok(_) => {}
        Err(e) => out.warn(&format!(
            "{}'s logs keep showing <private> values: {e}",
            app.bundle_id
        )),
    }
}

/// Whether `destination` runs an iOS app on the Mac ("Designed for iPad"),
/// which only LaunchServices can start.
fn designed_for_ipad(destination: &str) -> bool {
    DestinationSpec::parse(destination)
        .variant
        .is_some_and(|variant| variant.starts_with("Designed for"))
}

/// Record the app being launched into the project's state — for re-launch and
/// `context show`, mirroring the extension's `lastLaunchedApp`. Best-effort: a
/// missing bundle or write failure never derails a run. SPM executables have no
/// `.app`, so they're skipped. Captures the intended launch (the bundle the
/// resolver says the build produces), so it reflects `app run`, not `install`.
fn record_last_launched(ctx: &mut Context, plan: &RunPlan) {
    let (kind, simulator_udid, destination_id, destination_type) = match &plan.target {
        Target::Simulator(udid) => ("simulator", Some(udid.clone()), None, None),
        Target::Device(id) => (
            "device",
            None,
            Some(id.clone()),
            DestinationSpec::parse(&plan.destination).platform_label,
        ),
        Target::Mac => ("macos", None, None, None),
        Target::SpmRun(_) => return,
    };
    let Ok(app) = plan.app_bundle() else {
        return;
    };
    let file_name = |p: &Path| p.file_name().map(|n| n.to_string_lossy().into_owned());
    let last = LastLaunchedApp {
        kind: kind.to_string(),
        app_path: app.path.display().to_string(),
        bundle_identifier: app.bundle_id,
        app_name: file_name(&app.path),
        executable_name: file_name(&app.executable),
        simulator_udid,
        destination_id,
        destination_type,
        scheme: Some(plan.scheme.clone()),
        configuration: Some(plan.configuration.clone()),
        destination: Some(plan.destination.clone()),
    };
    let key = plan.resolved.container.key();
    ctx.state.project_mut(&key).last_launched_app = Some(last);
    let _ = ctx.state.save();
}

/// Escape a value for embedding inside a double-quoted NSPredicate string
/// literal: a raw `"` or `\` would otherwise terminate the literal and make
/// `log stream` reject the whole predicate.
fn predicate_escape(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

/// `swift run <product>` in the package directory: builds and runs the
/// executable, streaming its output until it exits. `--arg` rides after the
/// product name (SwiftPM passes everything there to the program) and `--env`
/// lands in the child's environment; `--wait-for-debugger` has no `swift run`
/// equivalent, so it errors instead of being silently dropped.
fn spm_run(ctx: &Context, plan: &RunPlan, product: &str) -> CliResult {
    if plan.launch.wait_for_debugger {
        return Err(CliError::new(
            "--wait-for-debugger isn't supported for a Swift package executable; \
             use 'swift build' and attach lldb to the binary directly",
        ));
    }
    if !plan.passthrough.is_empty() {
        return Err(CliError::new(
            "'--' passthrough args are xcodebuild flags; a Swift package runs via \
             'swift run' (use --arg for program arguments)",
        ));
    }
    let cwd = plan
        .resolved
        .container
        .path()
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(Path::to_path_buf);
    let env = plan.launch.env_pairs("")?;
    let mut args: Vec<&str> = vec!["run", product];
    args.extend(plan.launch.args.iter().map(String::as_str));
    ctx.out.note(&format!("Running {product} (swift run)"));
    crate::cli::process::stream_env("swift", &args, cwd.as_deref(), &env)
        .context("running the package executable")
}

/// What a finite `app run` produced. `--no-logs` and `--detach` build, install,
/// launch and exit, so unlike the session forms they have a result worth
/// reporting: the launched bundle and — where the launcher tells us — its pid,
/// so a caller doesn't have to scrape them out of the human notes.
struct RunReport {
    bundle_id: String,
    /// The `-destination` specifier this ran on.
    destination: String,
    /// Present when the launcher reports one: simctl prints `<bundle>: <pid>`
    /// and a directly spawned macOS app is our own child. `devicectl` reports
    /// no pid we can rely on, so a device launch leaves this `null`.
    pid: Option<u32>,
    /// Whether the app was left running (`--detach`).
    detached: bool,
    /// The human lines, mirroring what each launcher reported, in the order
    /// they read. They travel with the report rather than being printed as
    /// they are produced, so a follow-up hint cannot land above the launch it
    /// refers to.
    notes: Vec<String>,
    /// The simulator the open app keeps for this checkout.
    left_open: Option<sim_hold::LeftOpen>,
}

/// Say how to give back the simulator an open app keeps. Only without a
/// terminal: a person sees their app, and an agent forgets it.
fn note_left_open(out: &Output, left_open: Option<&sim_hold::LeftOpen>) {
    if let Some(left) = left_open.filter(|_| !out.is_interactive()) {
        for line in left.lines() {
            out.note(&line);
        }
    }
}

/// `report` with what [`note_left_open`] says, for a caller reading JSON.
fn with_left_open(
    mut report: serde_json::Value,
    left_open: Option<&sim_hold::LeftOpen>,
) -> serde_json::Value {
    if let Some(left) = left_open {
        report["simulatorHold"] = left.json();
    }
    report
}

impl Render for RunReport {
    fn human(&self, out: &Output) {
        for note in &self.notes {
            out.note(note);
        }
        note_left_open(out, self.left_open.as_ref());
    }

    fn json(&self) -> serde_json::Value {
        with_left_open(
            serde_json::json!({
                "built": true,
                "bundleId": self.bundle_id,
                "destination": self.destination,
                "pid": self.pid,
                "detached": self.detached,
            }),
            self.left_open.as_ref(),
        )
    }
}

/// The pid `simctl launch` reports, from its `<bundle>: <pid>` line. `None`
/// when the output doesn't parse — a missing pid is worth reporting as `null`,
/// never worth failing a launch that already succeeded.
fn launched_pid(output: &str) -> Option<u32> {
    output.trim().rsplit(':').next()?.trim().parse().ok()
}

/// Build, install, and launch (no log following) — used by `--no-logs` and SPM.
/// `--detach`: build, launch, and return with the app still running.
///
/// Only macOS needs its own path — a simulator or device app already runs
/// outside this process, so [`deploy`] leaves it alive on its own.
fn deploy_detached(ctx: &Context, plan: &RunPlan) -> Result<RunReport, CliError> {
    if !matches!(plan.target, Target::Mac) {
        return deploy(ctx, plan).map(|r| RunReport {
            detached: true,
            ..r
        });
    }
    let app = build_and_install(plan, &ctx.out)?;
    let (pid, log) = spawn_detached_mac(ctx, plan, &app)?;
    Ok(RunReport {
        notes: detached_mac_notes(&app.bundle_id, pid, log.as_deref()),
        destination: plan.destination.clone(),
        bundle_id: app.bundle_id,
        pid: Some(pid),
        detached: true,
        left_open: None,
    })
}

/// What a detached macOS launch reports, in reading order: what was launched,
/// where its output went, and what ends it. Built as one list rather than
/// printed as each fact arrives, so the hint cannot precede the launch it
/// refers to.
fn detached_mac_notes(bundle_id: &str, pid: u32, log: Option<&Path>) -> Vec<String> {
    let mut notes = vec![format!("Launched {bundle_id} (pid {pid}) — detached")];
    notes.extend(log.map(|log| format!("output → {}", log.display())));
    notes.push(format!("'sweetpad app stop' terminates {bundle_id}"));
    notes
}

fn deploy(ctx: &Context, plan: &RunPlan) -> Result<RunReport, CliError> {
    // SPM executables build+run in one `swift run` step, not build+install+launch.
    if let Target::SpmRun(product) = &plan.target {
        spm_run(ctx, plan, product)?;
        // `swift run` already streamed the program's own output and the program
        // has since exited; there is no launch left to narrate.
        return Ok(RunReport {
            notes: Vec::new(),
            destination: plan.destination.clone(),
            bundle_id: product.clone(),
            pid: None,
            detached: false,
            left_open: None,
        });
    }

    let app = build_and_install(plan, &ctx.out)?;
    let (notes, pid) = match &plan.target {
        Target::Simulator(udid) => {
            let env = plan.launch.env_pairs("SIMCTL_CHILD_")?;
            let opts = plan.simctl_launch(&env);
            let out = ctx.out.step("Launching app", || {
                simctl::launch_opts(udid, &app.bundle_id, &opts)
            })?;
            (
                vec![format!("Launched {} → {}", app.bundle_id, out.trim())],
                launched_pid(&out),
            )
        }
        Target::Device(id) => {
            let out = ctx.out.step("Launching app on device", || {
                devicectl::launch(
                    id,
                    &app.bundle_id,
                    &plan.launch.args,
                    &plan.launch.env_pairs("DEVICECTL_CHILD_")?,
                    plan.launch.wait_for_debugger,
                )
            })?;
            (
                vec![format!(
                    "Launched {} on device → {}",
                    app.bundle_id,
                    out.trim()
                )],
                None,
            )
        }
        Target::Mac => {
            // One macOS launch mechanism for every non-session path: spawning
            // the executable directly is what lets `--env` and
            // `--wait-for-debugger` work at all (`open` forwards arguments but
            // neither of those), and it keeps `--no-logs`, `--detach` and
            // `app launch` behaving identically.
            let (pid, log) = spawn_detached_mac(ctx, plan, &app)?;
            let mut notes = vec![format!("Launched {} (pid {pid})", app.bundle_id)];
            notes.extend(log.map(|log| format!("output → {}", log.display())));
            (notes, Some(pid))
        }
        // Handled by the early return above.
        Target::SpmRun(_) => unreachable!("handled by the early return"),
    };
    Ok(RunReport {
        notes,
        destination: plan.destination.clone(),
        bundle_id: app.bundle_id,
        pid,
        detached: false,
        left_open: plan.left_open(),
    })
}

/// Interactive rebuild session: build + launch + stream the app's output, then
/// rebuild + relaunch on demand. `r` rebuilds; `q`, Ctrl-C, or Ctrl-D quit. Raw
/// mode flips only stdin's line discipline (see [`rawmode`]) so output keeps
/// streaming. Ctrl-C while a build is running cancels the build *and* the session;
/// a failed build keeps the session open to retry. The running app is terminated
/// before each relaunch and on quit.
fn run_session(ctx: &Context, plan: &RunPlan) -> CliResult {
    // Raw mode needs a terminal on stdin; without one (piped input) fall back to
    // a one-shot launch + inline follow.
    let Ok(_raw) = rawmode::RawMode::enable() else {
        return follow_once(ctx, plan);
    };

    // Live log filter: the stream carries every level; show those at or above this
    // threshold, set live by the 1/2/3 keys.
    let filter = Arc::new(AtomicU8::new(default_filter(&ctx.out).threshold()));
    // Boot the simulator on a background thread so it comes up while the project
    // builds. Joined below before install, or on a failed build right away, so
    // the next `r` finds it booted. A no-op for device/macOS targets.
    let mut boot = BgBoot::start(&plan.target);
    // Build + launch. A failure keeps the session (nothing running) so you can fix
    // the error and press `r`, instead of being dropped back to the shell.
    let started = Instant::now();
    let mut ever_launched = false;
    let mut last_build;
    let mut logs = SessionLogs::default();
    let mut running = match build(plan, &ctx.out, None) {
        BuildOutcome::Ok => {
            last_build = LastBuild::Succeeded;
            // Finish the background boot before installing; start_app's own boot then
            // confirms it (a fast no-op now the device is already up).
            let _ = boot.wait();
            match start_app(ctx, plan, &filter) {
                Ok(r) => {
                    note_launch(ctx, "Launched", started);
                    ever_launched = true;
                    logs.launched(ctx, plan, &filter);
                    Some(r)
                }
                Err(e) => {
                    ctx.out.error(&e);
                    None
                }
            }
        }
        BuildOutcome::Failed(e) => {
            last_build = LastBuild::Failed;
            ctx.out.error(&e);
            // Nothing launched, but the session stays open to fix and rebuild. Finish
            // the boot so the simulator is ready for the next `r`. Best-effort.
            let _ = boot.wait();
            None
        }
        // Ctrl-C during the initial build cancels the whole run (see
        // [`session_result`]). The background `simctl boot` is joined first,
        // or its child outlives the CLI and boots the simulator the user just
        // cancelled.
        BuildOutcome::Aborted => {
            let _ = boot.wait();
            return session_result(false, LastBuild::Cancelled);
        }
    };
    session_hint(ctx, logs.filterable());

    let mut detach = false;
    loop {
        match rawmode::poll_key() {
            rawmode::Input::Key(ch) => match classify_key(ch) {
                SessionKey::Rebuild => {
                    match do_rebuild(ctx, plan, &mut running, &mut logs, &filter) {
                        RebuildOutcome::Continue { build, launched } => {
                            last_build = build;
                            ever_launched |= launched;
                            session_hint(ctx, logs.filterable());
                        }
                        // Ctrl-C during the rebuild cancels the whole run, whether
                        // or not the app ran before it; fall through to the shared
                        // teardown.
                        RebuildOutcome::Cancelled => {
                            last_build = LastBuild::Cancelled;
                            break;
                        }
                    }
                }
                SessionKey::Quit => break,
                // `d`: stop watching but leave the app running.
                SessionKey::Detach => {
                    detach = true;
                    break;
                }
                SessionKey::Screenshot => session_screenshot(ctx, plan),
                SessionKey::Foreground => session_foreground(ctx, plan, running.as_mut()),
                SessionKey::Clear => ctx.out.line("\x1b[2J\x1b[H"),
                SessionKey::Help => session_keys_help(ctx, &plan.target, logs.filterable()),
                // Inert unless an os_log stream is actually being filtered (see
                // [`SessionLogs::filterable`]).
                SessionKey::Filter(level) => {
                    if logs.filterable() {
                        set_filter(ctx, &filter, level);
                    }
                }
                SessionKey::Suspend => {
                    // The TSTP handler restores the cooked terminal for the
                    // shell; SIGCONT re-asserts raw mode on `fg`.
                    crate::cli::signals::suspend_self();
                    ctx.out.note("resumed");
                    session_hint(ctx, logs.filterable());
                }
                SessionKey::Ignore => {}
            },
            rawmode::Input::Idle => {}
            rawmode::Input::Closed => break,
        }
        // Notice if the app crashed/exited, so the logs going quiet isn't a mystery.
        if let Some(r) = running.as_mut() {
            check_exit(ctx, r);
        }
    }
    let outcome = session_result(ever_launched, last_build);
    end_session(ctx, running, detach, outcome)
}

/// The plain session's teardown: a detach leaves the app running, and any
/// other ending stops it. The session exits with `outcome` unless that stop
/// failed ([`quit_result`]).
fn end_session(
    ctx: &Context,
    running: Option<Running>,
    detach: bool,
    outcome: CliResult,
) -> CliResult {
    let Some(r) = running else {
        return outcome;
    };
    if detach {
        ctx.out
            .note(&format!("detached — {} keeps running", r.name));
        if matches!(r.kind, RunningKind::Mac { .. }) {
            ctx.out.warn(
                "the macOS app's output pipes close when sweetpad exits — its next \
                 print may terminate it; relaunch from Finder for a long-lived detach",
            );
        }
        detach_app(r);
        return outcome;
    }
    let name = r.name.clone();
    let stopped = terminate_app(ctx, r);
    quit_result(outcome, &name, stopped, |e| ctx.out.error(e))
}

/// How the session's most recent build ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LastBuild {
    Succeeded,
    Failed,
    /// Ctrl-C during the build.
    Cancelled,
}

/// The session's exit, plain or `--hot`. Ctrl-C while a build runs cancels
/// the session: exit 6, whether or not the app ran earlier. Every other ending
/// (`q`, Ctrl-C or Ctrl-D at the prompt, `d`, stdin closing) is a quit: 0 once
/// the app has run, and otherwise non-zero, so a script or wrapper around
/// `app run` sees the failure even though the session stayed open for a
/// retry. That code follows the last build: 3 if it failed (the code `build`
/// uses), 1 if it succeeded but the launch failed.
fn session_result(ever_launched: bool, last_build: LastBuild) -> CliResult {
    match (last_build, ever_launched) {
        (LastBuild::Cancelled, _) => Err(CliError::new("cancelled").kind(ErrorKind::UserCancel)),
        (_, true) => Ok(()),
        (LastBuild::Failed, false) => Err(CliError::new(
            "the last build failed, so nothing was launched",
        )
        .kind(ErrorKind::BuildFailure)),
        (LastBuild::Succeeded, false) => {
            Err(CliError::new("the app was built but failed to launch"))
        }
    }
}

/// `app run --hot` — the built-in hot-reload session (iOS Simulator and native
/// macOS apps).
///
/// Builds with the interposable / frontend-command flags, starts the injection
/// server on `:8887`, launches the app with the client dylib injected, then
/// watches the workspace: each Swift save is recompiled and `.load`-ed into the
/// running app — no relaunch, state preserved. `r` still does a full
/// rebuild+relaunch (the client reconnects); `q`/Ctrl-C/Ctrl-D quit.
/// The hot-session status logger: bold magenta (when color is on) so the lines stand
/// out from the streamed os_log. One save stays on one line — an in-progress message
/// (ends with `…`) is drawn in place (carriage-return + clear-line, no newline) so the
/// outcome overwrites it; any other line commits with a newline and stays in the
/// scrollback. Status lines are progress chatter, so they follow the output
/// contract: stderr (stdout stays the app's own output) and muted by `--quiet`.
/// Without color (non-TTY) every line is a plain committed line.
#[allow(clippy::print_stderr)] // live hot-reload status line, drawn in place
fn hot_logger(out: &Output) -> Logger {
    use std::io::Write as _;
    let color = out.use_color();
    let quiet = out.is_quiet();
    Arc::new(move |m: &str| {
        if quiet {
            return;
        }
        if !color {
            eprintln!("{m}");
        } else if m.ends_with('…') {
            eprint!("\r\x1b[2K\x1b[1;35m{m}\x1b[0m");
            let _ = std::io::stderr().flush();
        } else {
            eprintln!("\r\x1b[2K\x1b[1;35m{m}\x1b[0m");
        }
    })
}

#[allow(clippy::too_many_lines)] // linear session setup/teardown, clearer unsplit
fn run_hot_session(
    ctx: &Context,
    plan: &RunPlan,
    mode: Mode,
    selfcheck: Option<&Path>,
) -> CliResult {
    // The injectable targets: a simulator (simctl forwards the insert env into
    // the simulated process) and a native mac app (spawned by us with the env
    // set directly). Devices strip DYLD_INSERT_LIBRARIES; a Swift package
    // executable has no .app bundle to inject into.
    match &plan.target {
        Target::Simulator(_) | Target::Mac => {}
        Target::Device(_) => {
            return Err(CliError::new(
                "--hot is not supported on physical devices (iOS strips DYLD_INSERT_LIBRARIES)",
            ));
        }
        Target::SpmRun(_) => {
            return Err(CliError::new(
                "--hot needs an .app bundle; a Swift package executable has none",
            ));
        }
    }
    let sdk = inject::sdk_for_destination(&plan.destination).ok_or_else(|| {
        CliError::new(format!(
            "--hot needs a simulator or macOS destination; got {:?}",
            plan.destination
        ))
    })?;

    let developer_dir = process::capture("xcode-select", &["-p"], None)?
        .trim()
        .to_string();
    let project_root = plan
        .resolved
        .container
        .path()
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map_or_else(|| std::path::PathBuf::from("."), Path::to_path_buf);

    // Per-session scratch dir for the recompiler's objects/dylibs + build log.
    // The guard removes it on every exit path — the early error returns below
    // would otherwise leak a multi-MB transcript per failed run (the pid-keyed
    // name means no later run cleans it up either).
    let work = std::env::temp_dir().join(format!("sweetpad-hot-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&work);
    let _work_guard = RemoveDirOnDrop(work.clone());
    let build_log = work.join("build.log");

    // Boot the simulator on a background thread so it comes up while the project
    // builds (and the injection server/dylib are resolved); joined before launch_hot.
    let mut boot = BgBoot::start(&plan.target);

    // Build first (capturing the transcript for the build-log recompiler).
    ctx.out.note(&format!(
        "hot reload: building {} ({}) for {} [{}]",
        plan.scheme,
        plan.configuration,
        plan.destination,
        match mode {
            Mode::Resolver => "resolver",
            Mode::BuildLog => "build-log",
        }
    ));
    match build(plan, &ctx.out, Some(&build_log)) {
        BuildOutcome::Ok => {}
        BuildOutcome::Failed(e) => return Err(e),
        // Ctrl-C during the build cancels the hot session before it starts
        // (see [`session_result`]). Join the background boot first so its
        // `simctl boot` child doesn't outlive the cancel.
        BuildOutcome::Aborted => {
            let _ = boot.wait();
            return session_result(false, LastBuild::Cancelled);
        }
    }
    let app = plan.app_bundle()?;

    // A mac product must actually be injectable — an explicit entitlements
    // file or a re-signing build phase can undo the hot build's settings; fail
    // here with the cause instead of launching a dead session.
    if matches!(plan.target, Target::Mac) {
        inject::mac_preflight(&app.path).map_err(|e| CliError::new(format!("hot reload: {e}")))?;
    }

    // Resolve the injection client dylib + the launch env: SIMCTL_CHILD_-
    // prefixed for a simctl launch (stripped as it's forwarded into the
    // simulated process), raw for the direct mac spawn. `run_app` checked
    // before the build that there is a client to find.
    // `SWEETPAD_HOTRELOAD_DYLIB` overrides the lookup (used by CI to point at a
    // downloaded client matching the active Xcode).
    let client_opts = inject::client::ClientOptions {
        developer_dir: developer_dir.clone(),
        sdk: sdk.to_string(),
        project_root: project_root.clone(),
        override_path: hot_dylib_override(),
    };
    let dylib = inject::client::resolve_dylib(&client_opts, &|msg| ctx.out.note(msg))
        .map_err(|e| CliError::new(e).kind(ErrorKind::ToolMissing))?;
    let env_prefix = match &plan.target {
        Target::Simulator(_) => "SIMCTL_CHILD_",
        _ => "",
    };
    let mut launch_env = inject::client::launch_env(&dylib, &client_opts, env_prefix);
    // User --env pairs ride alongside the injection client's.
    launch_env.extend(plan.launch.env_pairs(env_prefix)?);
    ctx.out
        .note(&format!("hot reload: injecting {}", dylib.display()));

    // The recompiler + injection server (server must listen before launch).
    let recompiler = Arc::new(Recompiler::new(
        mode,
        &plan.resolved.container,
        plan.scheme.clone(),
        plan.configuration.clone(),
        xcodebuild::command_line_settings(&plan.passthrough, &plan.resolved.container),
        sdk.to_string(),
        inject::host_arch(),
        developer_dir,
        Some(build_log.clone()),
        work,
    ));
    let log = hot_logger(&ctx.out);
    let server =
        Arc::new(InjectServer::start(recompiler, Arc::clone(&log)).map_err(CliError::new)?);

    // SwiftUI views need the Inject package to redraw on injection; warn once
    // if it's absent (UIKit apps don't need it, so this is advisory only).
    if inject::inject_dependency_present(&project_root) == Some(false) {
        ctx.out.note(
            "hot reload: the 'Inject' package isn't in Package.resolved — SwiftUI views \
             won't redraw on save until you add https://github.com/krzysztofzablocki/Inject \
             and annotate them with @ObserveInjection + .enableInjection() (UIKit apps can ignore this)",
        );
    }

    // Install + launch with the client injected, then start the session log
    // stream (kept across `r` relaunches; its predicate follows the app by name).
    // Finish the background boot first; the sim launch's own boot then confirms it.
    let _ = boot.wait();
    // Hot reload has no live filter UI; use the default threshold, never cycled.
    let filter = Arc::new(AtomicU8::new(default_filter(&ctx.out).threshold()));
    let mut hot_app = HotApp::new(&plan.target, Arc::clone(&filter));
    hot_app.launch(ctx, plan, &app, &launch_env)?;

    // A mac app that never dials back is running uninjected (something undid
    // the insert env); surface that instead of leaving a silently dead session.
    // The self-check does its own (fatal) connect wait, and the flag keeps a
    // watchdog that outlives a short session quiet after teardown.
    let session_done = Arc::new(AtomicBool::new(false));
    if matches!(plan.target, Target::Mac) && selfcheck.is_none() {
        let server = Arc::clone(&server);
        let log = Arc::clone(&log);
        let done = Arc::clone(&session_done);
        std::thread::spawn(move || {
            if !server.wait_connected(std::time::Duration::from_secs(15))
                && !done.load(Ordering::Relaxed)
            {
                log(
                    "hot reload: the app hasn't connected to :8887 — it's likely running \
                     uninjected. A run-script phase may be re-signing the product; \
                     'codesign -d -vv --entitlements - <app>' shows what it carries.",
                );
            }
        });
    }

    let mut logs = start_logs(ctx, plan, &filter, Senders::App);
    // Watch the workspace; each save drives `server.inject`.
    let session = HotSession::start(Arc::clone(&server), &project_root);

    // CI self-check: edit a file once, assert `.injected`, exit. Otherwise the
    // interactive key loop (`r`/`q`), or — non-TTY — follow logs until Ctrl-C.
    let mut end = HotLoopEnd::Quit;
    let outcome = if let Some(file) = selfcheck {
        hot_selfcheck(ctx, &server, file, &plan.target)
    } else if ctx.out.is_interactive() {
        end = hot_key_loop(
            ctx,
            plan,
            &mut hot_app,
            &app,
            &launch_env,
            &mut logs,
            &build_log,
        );
        // The app launched above, so only a cancelled rebuild fails the
        // session.
        let last_build = if end == HotLoopEnd::Cancelled {
            LastBuild::Cancelled
        } else {
            LastBuild::Succeeded
        };
        session_result(true, last_build)
    } else {
        ctx.out
            .note("hot reload: watching for Swift changes (Ctrl-C to stop)");
        if let Some(logs) = logs.as_mut() {
            logs.wait();
        }
        Ok(())
    };

    // Teardown: stop watcher + server, terminate the app (unless detached),
    // kill the log stream.
    session_done.store(true, Ordering::Relaxed);
    session.shutdown();
    server.shutdown();
    let outcome = if end == HotLoopEnd::Detach {
        hot_app.detach();
        outcome
    } else {
        let stopped = hot_app.terminate(ctx, &app);
        quit_result(outcome, &app.bundle_id, stopped, |e| ctx.out.error(e))
    };
    drop(logs);
    outcome
}

/// Removes a scratch directory on drop, so every exit path — including the
/// hot session's early error returns — cleans up after itself.
struct RemoveDirOnDrop(std::path::PathBuf);

impl Drop for RemoveDirOnDrop {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Marker token in the hot-reload fixture's `ContentView.swift` that the
/// self-check rewrites to a unique nonce. See `ci/fixture-app`.
const SELFCHECK_MARKER: &str = "SWEETPAD_MARKER_ORIGINAL";

/// CI self-check: wait for the client to connect, rewrite the fixture's marker to
/// a unique nonce (driving the watcher → recompile → `.load`), assert `.injected`,
/// then confirm the running app logged the **new** nonce — proving the injected
/// code actually ran, not merely that the patch was accepted. A hard pass/fail
/// end-to-end test for `app run --hot --hot-selfcheck FILE`.
fn hot_selfcheck(
    ctx: &Context,
    server: &Arc<InjectServer>,
    file: &Path,
    target: &Target,
) -> CliResult {
    use std::time::Duration;

    ctx.out
        .note("hot reload self-check: waiting for the app to connect…");
    if !server.wait_connected(Duration::from_secs(30)) {
        return Err(CliError::new(
            "hot reload self-check: the in-app client never connected to :8887",
        ));
    }
    let baseline = server.result_counts();
    let steps = server.progress();

    // A signal can kill the process anywhere in the (long) wait below, after
    // the nonce write but before the restore — so the pristine source is
    // first copied to a sibling backup, and a leftover backup from such a
    // death is restored on entry (the next run self-heals the fixture).
    let backup = selfcheck_backup_path(file);
    if backup.exists() {
        // The backup is the only pristine copy — it must outlive a failed
        // restore (EACCES, full disk), or the fixture stays nonce-corrupted
        // with nothing left to heal from.
        if std::fs::copy(&backup, file).is_ok() {
            let _ = std::fs::remove_file(&backup);
            ctx.out
                .note("hot reload self-check: restored the fixture from a previous run's backup");
        } else {
            ctx.out.warn(&format!(
                "hot reload self-check: could not restore {} from {} — keeping the backup",
                file.display(),
                backup.display()
            ));
        }
    }

    // Rewrite the marker to a unique nonce: a real behavioral change (the
    // interposed `sweetpadHotReloadMarker()` returns the nonce) that the fixture
    // logs on the injection notification.
    let original = std::fs::read_to_string(file)
        .map_err(|e| CliError::new(format!("self-check: read {}: {e}", file.display())))?;
    if !original.contains(SELFCHECK_MARKER) {
        return Err(CliError::new(format!(
            "self-check: {} has no '{SELFCHECK_MARKER}' marker (expected the hot-reload fixture)",
            file.display()
        )));
    }
    std::fs::write(&backup, &original)
        .map_err(|e| CliError::new(format!("self-check: write {}: {e}", backup.display())))?;
    let nonce = format!("SWEETPAD_NONCE_{}", std::process::id());
    std::fs::write(file, original.replace(SELFCHECK_MARKER, &nonce))
        .map_err(|e| CliError::new(format!("self-check: write {}: {e}", file.display())))?;
    ctx.out
        .note(&format!("hot reload self-check: edited {}", file.display()));

    // The first inject is the slowest: the resolver primes its frontend-command
    // cache with a whole-module `swiftc -###` dry-run before compiling + linking.
    // Be generous so a slow/contended CI runner doesn't flake (the real watcher
    // loop has no such deadline — this bound only guards the self-check).
    let result = server.wait_for_result(baseline, Duration::from_secs(180));
    // Read before the restore below, which is a save of its own.
    let stalled = server.progress().stalled_since(&steps);
    // Restore the fixture regardless of outcome, and drop the backup only
    // once the pristine content is verifiably back in place — a failed
    // restore must keep the backup so the next run can self-heal.
    match std::fs::write(file, &original) {
        Ok(()) => {
            let _ = std::fs::remove_file(&backup);
        }
        Err(e) => ctx.out.alert(&format!(
            "self-check: failed to restore {}: {e} (backup kept at {})",
            file.display(),
            backup.display()
        )),
    }

    match result {
        Some(true) => ctx.out.note("hot reload self-check: ✅ .injected"),
        Some(false) => return Err(CliError::new("hot reload self-check: ❌ injection failed")),
        None => {
            return Err(CliError::new(format!(
                "hot reload self-check: ❌ timed out waiting for .injected: {stalled}"
            )));
        }
    }

    // Behavioral check: the app must have logged the new nonce, proving the
    // injected code executed (not just that the client accepted the patch).
    ctx.out
        .note("hot reload self-check: confirming the new code ran…");
    if app_logged_marker(target, &nonce, Duration::from_secs(20)) {
        ctx.out
            .note("hot reload self-check: ✅ new code ran (marker observed in the app log)");
        Ok(())
    } else {
        Err(CliError::new(
            "hot reload self-check: ❌ injected, but the app never logged the new marker \
             (the patch was accepted but the new code did not run)",
        ))
    }
}

/// Where [`hot_selfcheck`] keeps the pristine copy of the fixture while the
/// nonce edit is live: `<file>.sweetpad-selfcheck-backup`, next to the file.
fn selfcheck_backup_path(file: &Path) -> std::path::PathBuf {
    let name = file.file_name().map_or_else(
        || "fixture".to_string(),
        |n| n.to_string_lossy().into_owned(),
    );
    file.with_file_name(format!("{name}.sweetpad-selfcheck-backup"))
}

/// Poll the target's unified log for `nonce` (emitted by the fixture's
/// injection observer via `os_log`) — the simulator's via `simctl spawn`, a
/// mac app's via the host `log` — returning true once it appears or false
/// after `timeout`.
fn app_logged_marker(target: &Target, nonce: &str, timeout: std::time::Duration) -> bool {
    use std::time::{Duration, Instant};
    let predicate = format!("eventMessage CONTAINS \"{nonce}\"");
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        let shown = match target {
            Target::Simulator(udid) => process::capture(
                "xcrun",
                &[
                    "simctl",
                    "spawn",
                    udid,
                    "log",
                    "show",
                    "--last",
                    "1m",
                    "--style",
                    "compact",
                    "--predicate",
                    &predicate,
                ],
                None,
            ),
            Target::Mac => process::capture(
                "log",
                &[
                    "show",
                    "--last",
                    "1m",
                    "--style",
                    "compact",
                    "--predicate",
                    &predicate,
                ],
                None,
            ),
            Target::Device(_) | Target::SpmRun(_) => return false,
        };
        if shown.is_ok_and(|out| out.contains(nonce)) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(1500));
    }
    false
}

/// Boot, install, and launch the app with the hot-reload env (plus any user
/// `--arg`s). Shared by the first launch and each `r`. Logs stream separately
/// for the whole session ([`start_logs`]), so this doesn't touch them.
fn launch_hot(
    ctx: &Context,
    udid: &str,
    app: &AppBundle,
    env: &[(String, String)],
    args: &[String],
) -> CliResult {
    ctx.out.step("Booting simulator", || simctl::boot(udid))?;
    ctx.out.step("Installing app", || {
        simctl::install(udid, &app.path.display().to_string())
    })?;
    let opts = simctl::LaunchOptions {
        args,
        env,
        wait_for_debugger: false,
    };
    let launched = ctx.out.step("Launching app", || {
        simctl::launch_opts(udid, &app.bundle_id, &opts)
    })?;
    ctx.out
        .note(&format!("Launched {} → {}", app.bundle_id, launched.trim()));
    Ok(())
}

/// The launched hot-session app, with the target-specific launch / terminate /
/// relaunch strategy: the simulator app is simctl's (installed and terminated
/// by bundle id), the mac app is our own spawned child (killed directly, its
/// piped stdout/stderr rendered as console output).
enum HotApp<'a> {
    Sim {
        udid: &'a str,
    },
    Mac {
        /// Held as the plain session holds its app, so the same
        /// [`check_exit`] notices and records the app's exit.
        running: Option<Running>,
        filter: Arc<AtomicU8>,
    },
}

impl HotApp<'_> {
    fn new(target: &Target, filter: Arc<AtomicU8>) -> HotApp<'_> {
        match target {
            Target::Simulator(udid) => HotApp::Sim { udid },
            Target::Mac => HotApp::Mac {
                running: None,
                filter,
            },
            Target::Device(_) | Target::SpmRun(_) => {
                unreachable!("hot sessions run on a simulator or the mac")
            }
        }
    }

    /// Launch (or relaunch) the app with the injection env. The mac arm kills
    /// any previous instance first — one app, one window across `r` relaunches.
    fn launch(
        &mut self,
        ctx: &Context,
        plan: &RunPlan,
        app: &AppBundle,
        env: &[(String, String)],
    ) -> CliResult {
        let args = &plan.launch.args;
        match self {
            HotApp::Sim { udid } => launch_hot(ctx, udid, app, env, args),
            HotApp::Mac { running, filter } => {
                if let Some(old) = running.take() {
                    report_stop(ctx, terminate_app(ctx, old));
                }
                let mut cmd = std::process::Command::new(app.executable.as_os_str());
                cmd.args(args)
                    .envs(env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::piped())
                    .stderr(std::process::Stdio::piped());
                let recorder = ExitRecorder::new(plan, app);
                let mut child = ctx.out.step("Launching app", || {
                    cmd.spawn().map_err(|e| {
                        CliError::new(format!("failed to run '{}': {e}", app.executable.display()))
                    })
                })?;
                // The client is sweetpad's, so its note that the session's
                // server went away is too.
                let own = OwnLines {
                    injection_disconnect: true,
                    ..OwnLines::of(plan)
                };
                render_console(&mut child, ctx.out.use_color(), filter, own);
                let reap_slot = crate::cli::signals::register_child(child.id());
                *running = Some(Running {
                    stream: Some(child),
                    kind: RunningKind::Mac { recorder },
                    name: app.bundle_id.clone(),
                    reported_exit: false,
                    reap_slot,
                });
                ctx.out.note(&format!("Launched {}", app.bundle_id));
                Ok(())
            }
        }
    }

    /// Terminate the running app (before each relaunch and on quit).
    fn terminate(&mut self, ctx: &Context, app: &AppBundle) -> CliResult {
        match self {
            HotApp::Sim { udid } => terminate_on_simulator(ctx, udid, &app.bundle_id),
            HotApp::Mac { running, .. } => running.take().map_or(Ok(()), |r| terminate_app(ctx, r)),
        }
    }

    /// Say that the mac app exited on its own and record the exit, through the
    /// plain session's [`check_exit`]. Polled while the session idles, so the
    /// record carries the time the app ended. A simulator app isn't sweetpad's
    /// child, so there is nothing to poll.
    fn poll_exit(&mut self, ctx: &Context) {
        if let HotApp::Mac {
            running: Some(r), ..
        } = self
        {
            check_exit(ctx, r);
        }
    }

    /// Leave the app running at session end (the `d` detach). The mac child's
    /// handle is dropped without killing; it leaves the signal registry so a
    /// SIGTERM to the CLI no longer reaps it.
    fn detach(&mut self) {
        if let HotApp::Mac { running, .. } = self
            && let Some(r) = running.take()
        {
            detach_app(r);
        }
    }

    /// The `d` confirmation. The mac app's console runs through our pipes, so
    /// its next print after the CLI exits raises SIGPIPE and may stop it —
    /// same caveat as the plain session's detach.
    fn detach_note(&self) -> &'static str {
        match self {
            HotApp::Sim { .. } => "detached — the app keeps running",
            HotApp::Mac { .. } => {
                "detached — the app keeps running (its console pipes close with the CLI; \
                 a later print may stop it)"
            }
        }
    }

    /// Bring the app's UI forward (the `o` key): the Simulator window, or the
    /// mac app itself while it is still running (`open` on the bundle
    /// activates the running instance, and would launch a stopped one).
    fn foreground(&mut self, ctx: &Context, app: &AppBundle) {
        match self {
            HotApp::Sim { .. } => {
                let _ = simctl::open_app();
            }
            HotApp::Mac { running, .. } => {
                if mac_app_still_running(ctx, running.as_mut()) {
                    focus_mac_app(&app.path);
                }
            }
        }
    }

    /// The `h` key list, with the target's own foreground wording.
    fn help_note(&self) -> &'static str {
        match self {
            HotApp::Sim { .. } => {
                "r rebuild+relaunch · s screenshot · o focus simulator · c clear · \
                 d detach · q quit"
            }
            HotApp::Mac { .. } => {
                "r rebuild+relaunch · s screenshot · o focus app · c clear · d detach · q quit"
            }
        }
    }
}

/// How the `--hot` key loop ended, which decides what teardown does with the
/// app and how the session exits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HotLoopEnd {
    /// `q`, Ctrl-C or Ctrl-D at the prompt, or stdin closing: the app is
    /// terminated.
    Quit,
    /// `d`: the app keeps running.
    Detach,
    /// Ctrl-C during an `r` rebuild.
    Cancelled,
}

/// The `--hot` keypress loop: `r` full rebuild+relaunch (the client
/// reconnects), `s`/`o`/`c`/`h` as in the plain session, `d` detaches (the app
/// keeps running), `q`/Ctrl-C/Ctrl-D quit. Injection happens out-of-band via
/// the watcher.
fn hot_key_loop(
    ctx: &Context,
    plan: &RunPlan,
    hot_app: &mut HotApp,
    app: &AppBundle,
    env: &[(String, String)],
    logs: &mut Option<LogStream>,
    build_log: &Path,
) -> HotLoopEnd {
    let Ok(_raw) = rawmode::RawMode::enable() else {
        // No TTY for raw mode — just follow the log stream until Ctrl-C.
        if let Some(logs) = logs.as_mut() {
            logs.wait();
        }
        return HotLoopEnd::Quit;
    };
    ctx.out
        .note("hot reload ready · edit a Swift file to inject · r rebuilds · d detaches · q quits");
    loop {
        match rawmode::poll_key() {
            rawmode::Input::Key(key) => match classify_key(key) {
                SessionKey::Rebuild => {
                    ctx.out.note("»  Full rebuild — relaunching…");
                    let app = match plan.app_bundle() {
                        Ok(a) => a,
                        Err(e) => {
                            ctx.out.error(&e);
                            continue;
                        }
                    };
                    // The session log stream follows the app by name, so it's
                    // left running — just terminate, rebuild, and relaunch.
                    // Re-tee the transcript so the build-log recompiler keeps
                    // seeing current frontend commands after the rebuild.
                    report_stop(ctx, hot_app.terminate(ctx, &app));
                    match build(plan, &ctx.out, Some(build_log)) {
                        BuildOutcome::Ok => {
                            if let Err(e) = hot_app.launch(ctx, plan, &app, env) {
                                ctx.out.error(&e);
                            }
                        }
                        BuildOutcome::Failed(e) => ctx.out.error(&e),
                        // Ctrl-C during the rebuild cancels the hot session.
                        BuildOutcome::Aborted => return HotLoopEnd::Cancelled,
                    }
                }
                SessionKey::Quit => break,
                SessionKey::Detach => {
                    ctx.out.note(hot_app.detach_note());
                    return HotLoopEnd::Detach;
                }
                SessionKey::Screenshot => session_screenshot(ctx, plan),
                SessionKey::Foreground => hot_app.foreground(ctx, app),
                SessionKey::Clear => ctx.out.line("\x1b[2J\x1b[H"),
                SessionKey::Help => ctx.out.note(hot_app.help_note()),
                SessionKey::Suspend => {
                    crate::cli::signals::suspend_self();
                    ctx.out.note("resumed");
                }
                // The hot session has no in-session filter keys — ignore them.
                SessionKey::Filter(_) | SessionKey::Ignore => {}
            },
            rawmode::Input::Idle => hot_app.poll_exit(ctx),
            rawmode::Input::Closed => break,
        }
    }
    HotLoopEnd::Quit
}

/// What sweetpad needs to record how a macOS app process it spawned ended.
/// launchd keeps no exit record for a process it didn't start, so for an app
/// `app run --mac` runs attached, this is what `app logs --exits` reads.
struct ExitRecorder {
    project: String,
    bundle_id: String,
    started: std::time::SystemTime,
}

impl ExitRecorder {
    /// Start the clock for a process of `app` about to be spawned.
    fn new(plan: &RunPlan, app: &AppBundle) -> Self {
        ExitRecorder {
            project: plan.resolved.container.key(),
            bundle_id: app.bundle_id.clone(),
            started: std::time::SystemTime::now(),
        }
    }

    /// Record that `pid` ended with `status`, `killed` when the signal was
    /// sweetpad's own. Best effort: a record that can't be written costs only
    /// a line of `--exits`.
    fn record(&self, pid: u32, status: std::process::ExitStatus, killed: bool) {
        use std::os::unix::process::ExitStatusExt as _;
        let epoch = |t: std::time::SystemTime| {
            t.duration_since(std::time::UNIX_EPOCH)
                .map_or(0.0, |d| d.as_secs_f64())
        };
        let signal = status.signal();
        let _ = crate::cli::state::ExitLog::record(
            &self.project,
            crate::cli::state::RecordedExit {
                bundle_identifier: self.bundle_id.clone(),
                pid,
                started: epoch(self.started),
                ended: epoch(std::time::SystemTime::now()),
                status: status.code(),
                signal,
                sent_by: (killed && signal.is_some()).then(|| "sweetpad".to_string()),
            },
        );
    }
}

/// Stop and reap a macOS app child sweetpad spawned, recording how it ended
/// when `recorder` is given: on its own if it already had, else by the
/// SIGKILL sent here.
fn reap_mac_child(child: &mut Child, recorder: Option<&ExitRecorder>) {
    let pid = child.id();
    let (status, killed) = if let Ok(Some(status)) = child.try_wait() {
        (Some(status), false)
    } else {
        let _ = child.kill();
        (child.wait().ok(), true)
    };
    if let (Some(recorder), Some(status)) = (recorder, status) {
        recorder.record(pid, status, killed);
    }
}

/// A launched app in the interactive session, plus what's needed to terminate it
/// between rebuilds and on quit. `stream` is the child whose stdout/stderr *is* the
/// app's console output: the simulator's `simctl launch --console-pty`, the device
/// console, or (macOS) the app process itself. Its exit signals the app's own exit
/// ([`check_exit`]); os_log is streamed separately ([`LogStream`]). The `--hot`
/// session holds its macOS app as one too ([`HotApp`]).
struct Running {
    stream: Option<Child>,
    kind: RunningKind,
    /// App identifier for status lines (bundle id, or the macOS executable name).
    name: String,
    /// Set once we've reported the app exiting, so we don't repeat it each tick.
    reported_exit: bool,
    /// The console child's slot in the signal handler's registry, so a
    /// SIGTERM mid-session reaps it alongside the log streams.
    reap_slot: Option<usize>,
}

enum RunningKind {
    /// Terminate via `simctl`; the attached console child (`Running.stream`) is what
    /// liveness is probed on.
    Simulator { udid: String, bundle_id: String },
    /// The console process launched the app; terminate via devicectl, which
    /// addresses processes by the `.app` directory name in their executable
    /// path (there is no terminate-by-bundle-id).
    Device { id: String, app_dir: String },
    /// The streamed child *is* the macOS app; killing it stops the app.
    Mac { recorder: ExitRecorder },
}

/// The session's os_log stream — the simulator's (via `simctl spawn`) or a macOS
/// app's (the host `log stream`). Its predicate matches by process name, so one
/// stream follows the app across rebuild/relaunch. The simulator's `log` process is
/// reparented to `launchd_sim` and outlives our `simctl` child, so it's reaped by a
/// predicate marker; the host stream is a direct child, killed directly. The reader
/// runs detached; [`Drop`] stops the stream at session end.
struct LogStream {
    child: Child,
    /// The simulator stream's session-unique, regex-safe predicate tag, used to reap
    /// its reparented `log` process on drop without touching another session's stream
    /// for the same app (see [`log_stream_marker`]). `None` for the host macOS
    /// stream, which is a direct child and needs no reaping.
    marker: Option<String>,
    /// Slot in the signal handler's child registry, so a SIGTERM mid-session
    /// still kills the stream child.
    reap_slot: Option<usize>,
}

/// The plain session's os_log stream. It starts at the first launch, since
/// until an app runs there is nothing it could show, and then stays up across
/// rebuilds: its predicate follows the relaunched app by name. It is tried
/// once, so a target with no stream (a device without `pymobiledevice3`)
/// isn't retried and re-reported at every relaunch. Dropping it stops it.
#[derive(Default)]
struct SessionLogs {
    /// Set at the first launch, whether or not a stream came up then.
    started: bool,
    stream: Option<LogStream>,
}

impl SessionLogs {
    /// An app just launched: start the stream if this is the first launch.
    fn launched(&mut self, ctx: &Context, plan: &RunPlan, filter: &Arc<AtomicU8>) {
        if !self.started {
            self.started = true;
            self.stream = start_logs(ctx, plan, filter, Senders::App);
        }
    }

    /// Whether there is an os_log stream for the level keys to filter: the
    /// simulator's, a macOS app's, or a device's through `pymobiledevice3`,
    /// never a device's raw console.
    fn filterable(&self) -> bool {
        self.stream.is_some()
    }
}

impl LogStream {
    /// Block until the stream ends on its own (e.g. the simulator shuts down).
    /// Used by the non-interactive `--hot` follow; Ctrl-C usually ends the
    /// process first.
    fn wait(&mut self) {
        let _ = self.child.wait();
    }
}

impl Drop for LogStream {
    fn drop(&mut self) {
        // Deregister before the reap: after wait() the pid can be recycled,
        // and the handler must never signal a stranger.
        crate::cli::signals::unregister_child(self.reap_slot.take());
        let _ = self.child.kill();
        let _ = self.child.wait();
        // `simctl spawn … log stream` reparents the `log` process to launchd_sim,
        // so killing our simctl child leaves it running — reap it by the
        // session-unique tag embedded in its predicate. Best-effort. The host macOS
        // stream is a direct child (no marker), already killed above.
        if let Some(marker) = &self.marker {
            let _ = process::run("pkill", &["-f", marker], None, true);
        }
    }
}

/// Install (where applicable) and launch the just-built app, returning a [`Running`]
/// whose `stream` is the launched child carrying the app's console output — rendered
/// as `N [print]` by [`render_console`] and gated by `filter` like os_log. Assumes
/// [`build`] already produced the bundle, so it never builds itself; os_log is
/// streamed separately ([`start_logs`]).
fn start_app(ctx: &Context, plan: &RunPlan, filter: &Arc<AtomicU8>) -> Result<Running, CliError> {
    let app = plan.app_bundle()?;
    let app_path = app.path.display().to_string();
    match &plan.target {
        Target::Simulator(udid) => {
            ctx.out.step("Booting simulator", || simctl::boot(udid))?;
            ctx.out
                .step("Installing app", || simctl::install(udid, &app_path))?;
            let (mut child, _) = launch_sim_console(ctx, plan, &app, udid, filter)?;
            // A console child that already ended was reaped by the wait, and
            // its pid may belong to someone else by now.
            let reap_slot = match child.try_wait() {
                Ok(None) => crate::cli::signals::register_child(child.id()),
                _ => None,
            };
            Ok(Running {
                stream: Some(child),
                kind: RunningKind::Simulator {
                    udid: udid.clone(),
                    bundle_id: app.bundle_id.clone(),
                },
                name: app.bundle_id,
                reported_exit: false,
                reap_slot,
            })
        }
        Target::Device(id) => {
            ctx.out.step("Installing app on device", || {
                devicectl::install(id, &app_path)
            })?;
            let mut child = devicectl::spawn_console(
                id,
                &app.bundle_id,
                &plan.launch.args,
                &plan.launch.env_pairs("DEVICECTL_CHILD_")?,
            )?;
            render_console(&mut child, ctx.out.use_color(), filter, OwnLines::of(plan));
            let reap_slot = crate::cli::signals::register_child(child.id());
            Ok(Running {
                stream: Some(child),
                kind: RunningKind::Device {
                    id: id.clone(),
                    app_dir: app_dir_name(&app.path),
                },
                name: app.bundle_id,
                reported_exit: false,
                reap_slot,
            })
        }
        Target::Mac => {
            // The direct spawn honors both --arg and --env (no simctl between
            // us and the process).
            let env = plan.launch.env_pairs("")?;
            let mut cmd = std::process::Command::new(app.executable.as_os_str());
            cmd.args(&plan.launch.args)
                .envs(env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped());
            let recorder = ExitRecorder::new(plan, &app);
            let mut child = cmd.spawn().map_err(|e| {
                CliError::new(format!("failed to run '{}': {e}", app.executable.display()))
            })?;
            if plan.launch.wait_for_debugger {
                stop_for_debugger(ctx, child.id());
            }
            render_console(&mut child, ctx.out.use_color(), filter, OwnLines::of(plan));
            let reap_slot = crate::cli::signals::register_child(child.id());
            Ok(Running {
                stream: Some(child),
                kind: RunningKind::Mac { recorder },
                name: app.bundle_id,
                reported_exit: false,
                reap_slot,
            })
        }
        Target::SpmRun(_) => unreachable!("SPM run does not use the interactive session"),
    }
}

/// Launch the installed app on `udid` with its console attached, rendering
/// what the app writes to stdout and stderr (`print`, NSLog's stderr leg) as it
/// arrives, which a plain `simctl launch` drops. Returns the console child,
/// which lives as long as the app does, and the app's pid once its process
/// shows up.
///
/// `--console-pty` keeps the launch attached, so the child's stdout/stderr are
/// the app's and its exit means the app exited. Its start is bounded like any
/// other launch. A process of the app already running (one a stuck terminate
/// left behind) doesn't count as this one starting.
fn launch_sim_console(
    ctx: &Context,
    plan: &RunPlan,
    app: &AppBundle,
    udid: &str,
    filter: &Arc<AtomicU8>,
) -> Result<(Child, Option<u32>), CliError> {
    let env = plan.launch.env_pairs("SIMCTL_CHILD_")?;
    let opts = plan.simctl_launch(&env);
    let app_dir = app_dir_name(&app.path);
    let exe = process_name(app).to_string();
    let before = simctl::app_pids(udid, &app_dir, &exe);
    let started = || {
        simctl::app_pids(udid, &app_dir, &exe)
            .into_iter()
            .find(|pid| !before.contains(pid))
    };
    let mut child = ctx.out.step("Launching app", || {
        let mut child = simctl::spawn_console(udid, &app.bundle_id, &opts)?;
        simctl::await_console_start(&mut child, udid, || started().is_some())?;
        Ok::<_, CliError>(child)
    })?;
    render_console(&mut child, ctx.out.use_color(), filter, OwnLines::of(plan));
    Ok((child, started()))
}

/// Detach from the running app: stop watching without stopping the app (the
/// `d` key). For simulator/device targets the console child is only an
/// observer — reap it and go. A macOS target's streamed child *is* the app,
/// so it's left alone — but its stdout/stderr are pipes into this process,
/// and once the CLI exits their read ends close, so the app's next print
/// raises SIGPIPE and likely terminates it (the session warns on `d`).
fn detach_app(running: Running) {
    let Running {
        stream,
        kind,
        reap_slot,
        ..
    } = running;
    crate::cli::signals::unregister_child(reap_slot);
    match kind {
        RunningKind::Mac { .. } => drop(stream),
        RunningKind::Simulator { .. } | RunningKind::Device { .. } => {
            if let Some(mut stream) = stream {
                let _ = stream.kill();
                let _ = stream.wait();
            }
        }
    }
}

/// The `.app` directory name of a built bundle (`/…/My.app` → `My.app`) — the
/// key [`devicectl::terminate`] matches running processes by.
fn app_dir_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Terminate the running app and stop its output stream. The session-scoped
/// simulator log stream is left running — it's torn down once, at session end.
/// A terminate that fails, or runs out its bound on a wedged simulator, comes
/// back as the error, since the app may still be running: a relaunch reports
/// it and carries on, and a quit exits with it ([`quit_result`]).
fn terminate_app(ctx: &Context, running: Running) -> CliResult {
    let Running {
        stream,
        kind,
        reap_slot,
        reported_exit,
        ..
    } = running;
    crate::cli::signals::unregister_child(reap_slot);
    let stopped = match kind {
        RunningKind::Simulator {
            udid, bundle_id, ..
        } => terminate_on_simulator(ctx, &udid, &bundle_id),
        RunningKind::Device { id, app_dir } => ctx
            .out
            .step("Terminating app on device", || {
                devicectl::terminate(&id, &app_dir)
            })
            .context("terminating the app on the device"),
        // The macOS app *is* the streamed child, so reaping it stops it; an
        // exit `check_exit` already recorded isn't recorded twice.
        RunningKind::Mac { recorder } => {
            if let Some(mut stream) = stream {
                reap_mac_child(&mut stream, (!reported_exit).then_some(&recorder));
            }
            return Ok(());
        }
    };
    if let Some(mut stream) = stream {
        let _ = stream.kill();
        let _ = stream.wait();
    }
    stopped
}

/// Stop a session's simulator app. `simctl terminate` gets two minutes
/// before the simulator counts as stuck, and the caller reports a failure,
/// since one dropped here reads as the session hanging after 'q' or 'r'.
fn terminate_on_simulator(ctx: &Context, udid: &str, bundle_id: &str) -> CliResult {
    ctx.out
        .step("Terminating app", || simctl::terminate(udid, bundle_id))
}

/// Report a relaunch's failed stop and carry on: the rebuild goes ahead, and
/// the launch after it takes over from whatever is left running.
fn report_stop(ctx: &Context, stopped: CliResult) {
    if let Err(e) = stopped {
        ctx.out.error(&e);
    }
}

/// A session's exit once its quit has stopped the app. A stop that failed
/// leaves the app possibly running, so a quit that would exit 0 exits 1
/// with it instead, and a session already failing keeps its own code with
/// the stop's error handed to `report` ahead of it. The sessions report it
/// with [`Output::error`].
fn quit_result(
    outcome: CliResult,
    name: &str,
    stopped: CliResult,
    report: impl FnOnce(&CliError),
) -> CliResult {
    let Err(e) = stopped else {
        return outcome;
    };
    let e = e.context(format!("couldn't stop {name}, so it may still be running"));
    match outcome {
        Ok(()) => Err(e),
        Err(session) => {
            report(&e);
            Err(session)
        }
    }
}

/// The result of an interactive [`build`]. A Ctrl-C [`BuildOutcome::Aborted`]
/// cancels the whole session; a [`BuildOutcome::Failed`] build keeps the session
/// open so the error can be fixed and rebuilt with `r`.
enum BuildOutcome {
    /// Built successfully.
    Ok,
    /// The user pressed Ctrl-C — cancel the session.
    Aborted,
    /// Build failed (non-zero exit, or a spawn/wait error); carries the error.
    Failed(CliError),
}

/// Run the build, with Ctrl-C cancelling both the build and the session. While
/// xcodebuild runs, a watcher thread polls stdin: Ctrl-C (`0x03`) sends SIGINT to
/// the build's process group and reports [`BuildOutcome::Aborted`]; any other key
/// is swallowed so stray presses during a long build can't queue up as commands
/// once we're back at the prompt. A non-zero exit is [`BuildOutcome::Failed`],
/// which keeps the session open to fix and rebuild.
fn build(plan: &RunPlan, out: &Output, capture: Option<&std::path::Path>) -> BuildOutcome {
    let engine = match crate::cli::swbuild::Engine::selected() {
        Ok(engine) => engine,
        Err(error) => return BuildOutcome::Failed(error),
    };
    if engine == crate::cli::swbuild::Engine::SwiftBuild {
        return match plan.run_build(out) {
            Ok(_) => BuildOutcome::Ok,
            Err(error) => BuildOutcome::Failed(error),
        };
    }
    build_xcodebuild(plan, out, capture)
}

fn build_xcodebuild(
    plan: &RunPlan,
    out: &Output,
    capture: Option<&std::path::Path>,
) -> BuildOutcome {
    use std::io::Write as _;
    let build_plan = plan.build_plan();
    // This path spawns xcodebuild itself rather than going through
    // `BuildPlan::run`, so it owns the slot cleanup too.
    build_plan.prepare_result_bundle();
    let (parts, cwd) = build_plan.command();
    let args: Vec<&str> = parts.iter().map(String::as_str).collect();
    let (mut child, reader, leftovers) =
        match process::spawn_piped_group("xcodebuild", &args, cwd.as_deref()) {
            Ok(spawned) => spawned,
            Err(e) => return BuildOutcome::Failed(e),
        };
    let pid = child.id();
    // The child leads its own process group, so a SIGINT delivered to *us*
    // (e.g. Ctrl-C during the `--hot` initial build, before raw mode is on)
    // must be forwarded or the build keeps running detached.
    crate::cli::signals::set_build_pgid(pid);
    // Spinner + elapsed timer while xcodebuild is silent (its planning prelude,
    // or a no-op up-to-date build); erased as soon as the first line renders.
    let mut progress = buildlog::BuildProgress::start(out, "Building");
    // For the build-log recompiler (path A): tee the *raw* transcript (with its
    // `EMIT_FRONTEND_COMMAND_LINES` frontend commands) to a file, while the
    // beautifier still renders the structured stream below.
    let mut capture_file = capture.and_then(|p| std::fs::File::create(p).ok());

    let aborted = Arc::new(AtomicBool::new(false));
    let done = Arc::new(AtomicBool::new(false));
    let watcher = std::thread::spawn({
        let aborted = Arc::clone(&aborted);
        let done = Arc::clone(&done);
        move || {
            while !done.load(Ordering::Relaxed) {
                match rawmode::poll_key() {
                    rawmode::Input::Key('\u{3}') => {
                        signal_group(pid, libc::SIGINT);
                        aborted.store(true, Ordering::Relaxed);
                        break;
                    }
                    // EOF on stdin (`/dev/null`, a closed pipe): nothing will
                    // ever arrive — stop polling instead of spinning on an
                    // always-readable fd for the whole build.
                    rawmode::Input::Closed => break,
                    rawmode::Input::Key(_) | rawmode::Input::Idle => {}
                }
            }
        }
    });

    // Beautify xcodebuild's merged output on this thread (the same path as
    // [`buildlog::run`], inlined so we own the child for the watcher), also
    // collecting diagnostics for the last-build artifact and watching for a
    // build blocked on plugin approval. Lossy decoding — one bad byte from a
    // run-script must not end the stream and SIGPIPE a still-writing
    // xcodebuild.
    let mut diagnostics: Vec<serde_json::Value> = Vec::new();
    let mut blocker = buildlog::BlockerWatch::default();
    let mut parser = buildlog::LogParser::default();
    let mut show = |parsed: &buildlog::Parsed| {
        if matches!(parsed.event, buildlog::Event::Diagnostic { .. })
            && let Some(json) = buildlog::event_json(&parsed.event)
        {
            diagnostics.push(json);
        }
        if let Some(rendered) = progress.parsed(parsed) {
            out.line(rendered.as_str());
        }
    };
    process::read_lines_lossy(reader, &mut |line: &str| {
        if let Some(file) = capture_file.as_mut() {
            let _ = writeln!(file, "{line}");
        }
        blocker.line(line);
        parser.push(line).iter().for_each(&mut show);
    });
    parser.finish().iter().for_each(&mut show);

    // The output stream has ended, so the build is exiting: clear the forward
    // target *before* the reap, or a signal in the gap could target a recycled
    // process group. The watcher stops before the reap for the same reason —
    // it signals the group by raw pid, and a keystroke landing after `wait()`
    // freed the pgid would SIGINT a recycled group (costs one poll tick).
    crate::cli::signals::clear_build_pgid();
    done.store(true, Ordering::Relaxed);
    let _ = watcher.join();
    let status = child.wait();
    drop(leftovers);

    // A build that failed without xcodebuild's own banner (a destination
    // error) closes on one, as `BuildPlan::run`'s stream does.
    if !aborted.load(Ordering::Relaxed)
        && matches!(&status, Ok(s) if !s.success())
        && let Some(banner) = progress.close_failed(buildlog::ResultKind::BuildFailed)
    {
        out.line(&banner);
    }
    // Erase the spinner before the post-build notes in case nothing ever
    // rendered (e.g. Ctrl-C during the silent prelude).
    drop(progress);

    if aborted.load(Ordering::Relaxed) {
        out.note("Build cancelled");
        return BuildOutcome::Aborted;
    }
    xcodebuild::record_build_diagnostics(
        &plan.resolved.container,
        matches!(&status, Ok(s) if s.success()),
        &diagnostics,
    );
    match status {
        Ok(s) if s.success() => {
            opt_into_private_logs(out, plan);
            BuildOutcome::Ok
        }
        // The stream above already closed on `✗ Build failed` under the errors
        // that caused it, as `BuildPlan::run`'s does, and the failure reads the
        // same as there.
        Ok(_) => BuildOutcome::Failed(
            xcodebuild::build_failure(
                &parts,
                diagnostics,
                blocker.hint(),
                true,
                !Output::streams_share_a_file(),
                "",
            )
            .context("building the app"),
        ),
        Err(e) => BuildOutcome::Failed(
            CliError::new(format!("failed to wait for xcodebuild: {e}"))
                .context("building the app"),
        ),
    }
}

/// SIGINT (etc.) a process group spawned via [`process::spawn_piped_group`].
/// The child leads its own group, so its pid is the group id; the negative
/// target signals the whole tree, mirroring a terminal Ctrl-C.
fn signal_group(pid: u32, sig: libc::c_int) {
    // Safety: kill() with a pgid and signal number; failure (already-exited
    // group) is harmless and ignored.
    unsafe {
        libc::kill(-pid.cast_signed(), sig);
    }
}

/// One build + launch + inline follow until Ctrl-C — the non-interactive path
/// (CI/piped, or when stdin isn't a terminal).
fn follow_once(ctx: &Context, plan: &RunPlan) -> CliResult {
    let app = build_and_install(plan, &ctx.out)?;
    match &plan.target {
        Target::Simulator(udid) => {
            // Launched with its console, as the session launches it, so the
            // app's own stdout and stderr show next to its os_log stream.
            let filter = Arc::new(AtomicU8::new(default_filter(&ctx.out).threshold()));
            let (mut console, pid) = launch_sim_console(ctx, plan, &app, udid, &filter)?;
            ctx.out.note(&match pid {
                Some(pid) => format!("Launched {} (pid {pid})", app.bundle_id),
                None => format!("Launched {}", app.bundle_id),
            });
            let reap_slot = match console.try_wait() {
                Ok(None) => crate::cli::signals::register_child(console.id()),
                _ => None,
            };
            let streamed = stream_logs(
                ctx,
                &LogSource::Simulator(udid),
                &app,
                &LogFilterArgs::default(),
            );
            // The console only watches the app, which keeps running, as it
            // does after a plain launch.
            crate::cli::signals::unregister_child(reap_slot);
            let _ = console.kill();
            let _ = console.wait();
            streamed
        }
        Target::Device(id) => {
            ctx.out.note(&format!(
                "Launching {} with console (Ctrl-C to stop)",
                app.bundle_id
            ));
            // Stream the device's os_log (pymobiledevice3) alongside the devicectl
            // console; no live filter on the non-interactive path, so use the default.
            let filter = Arc::new(AtomicU8::new(default_filter(&ctx.out).threshold()));
            let _logs = start_logs(ctx, plan, &filter, Senders::App);
            devicectl::launch_console(
                id,
                &app.bundle_id,
                &plan.launch.args,
                &plan.launch.env_pairs("DEVICECTL_CHILD_")?,
            )
        }
        Target::Mac => {
            ctx.out
                .note(&format!("Running {} (Ctrl-C to stop)", app.bundle_id));
            // Stream the app's os_log alongside its inherited stdout/stderr; the
            // non-interactive path has no live filter, so use the default threshold.
            let filter = Arc::new(AtomicU8::new(default_filter(&ctx.out).threshold()));
            let _logs = start_logs(ctx, plan, &filter, Senders::App);
            // This path runs the app in the foreground and waits for it, so a
            // stopped-before-main process would just hang with no pid to
            // attach to. Refuse rather than accept and ignore.
            if plan.launch.wait_for_debugger {
                return Err(CliError::new(
                    "--wait-for-debugger needs a launch that returns: use 'app launch --mac \
                     --wait-for-debugger' (it reports the stopped pid), or run at an \
                     interactive terminal",
                ));
            }
            // Direct spawn (inherited stdio) so --arg/--env reach the process.
            let env = plan.launch.env_pairs("")?;
            let recorder = ExitRecorder::new(plan, &app);
            let failed = |e: std::io::Error| {
                CliError::new(format!("failed to run '{}': {e}", app.executable.display()))
            };
            let mut child = std::process::Command::new(app.executable.as_os_str())
                .args(&plan.launch.args)
                .envs(env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
                .spawn()
                .map_err(failed)?;
            let status = child.wait().map_err(failed)?;
            recorder.record(child.id(), status, false);
            if status.success() {
                Ok(())
            } else {
                Err(
                    CliError::new(format!("{} exited with {status}", app.executable.display()))
                        .context("running the macOS app"),
                )
            }
        }
        Target::SpmRun(_) => unreachable!("SPM run handled before this match"),
    }
}

/// What the session does with a keystroke.
#[derive(Debug, PartialEq, Eq)]
enum SessionKey {
    Rebuild,
    Quit,
    /// Leave the app running and end the session (the flutter `d`).
    Detach,
    /// Save a simulator screenshot into ./sweetpad-shots/.
    Screenshot,
    /// Bring the app forward: the Simulator window, or the macOS app.
    Foreground,
    /// Clear the terminal.
    Clear,
    /// Show the key list.
    Help,
    /// Set the live log filter (the `1`–`4` keys).
    Filter(LogFilter),
    /// Suspend to the shell (Ctrl-Z — raw mode eats the real one).
    Suspend,
    Ignore,
}

/// Map a keystroke to a session action (the flutter-run keymap): `r`/`R`
/// rebuild; `d` detaches (app keeps running); `s` screenshot; `o` brings the
/// app forward; `c` clears; `h` lists keys; `q`, Ctrl-C, and Ctrl-D quit;
/// `1`–`4` set the log filter (debug/info/error/off); everything else is
/// ignored. The key is first folded to the Latin letter on its physical position
/// ([`map_key_to_latin`]), so the shortcuts work on non-Latin layouts (Cyrillic
/// `к`/`й`) without switching. (A closed stdin is handled separately as
/// [`rawmode::Input::Closed`].)
fn classify_key(key: char) -> SessionKey {
    match map_key_to_latin(key) {
        'r' | 'R' => SessionKey::Rebuild,
        'q' | 'Q' | '\u{3}' | '\u{4}' => SessionKey::Quit,
        // Ctrl-Z arrives as a byte with ISIG off; hand control back to the
        // shell properly instead of silently ignoring job control.
        '\u{1a}' => SessionKey::Suspend,
        'd' | 'D' => SessionKey::Detach,
        's' | 'S' => SessionKey::Screenshot,
        'o' | 'O' => SessionKey::Foreground,
        'c' | 'C' => SessionKey::Clear,
        'h' | 'H' => SessionKey::Help,
        '1' => SessionKey::Filter(LogFilter::Debug),
        '2' => SessionKey::Filter(LogFilter::Info),
        '3' => SessionKey::Filter(LogFilter::Error),
        '4' => SessionKey::Filter(LogFilter::Off),
        _ => SessionKey::Ignore,
    }
}

/// Fold a character typed on a non-Latin keyboard layout to the Latin letter on
/// the same physical key, so the session shortcuts work without switching layouts.
/// Ported from Flutter's `keyboardLayoutMappings` — mapped by key *position*, not
/// visual resemblance (Cyrillic `р` sits on the QWERTY `h` key, so → `h`, not `p`).
/// Covers the Cyrillic ЙЦУКЕН family over the letter positions: Russian, Ukrainian,
/// and Belarusian share every letter key except `s`, which types `ы` (Russian) or
/// `і` (Ukrainian/Belarusian). Every other character passes through. (The other
/// Ukrainian-specific letters — є/ї/ґ — sit on punctuation keys, not shortcut keys.)
fn map_key_to_latin(key: char) -> char {
    match key {
        'й' => 'q',
        'ц' => 'w',
        'у' => 'e',
        'к' => 'r',
        'е' => 't',
        'н' => 'y',
        'г' => 'u',
        'ш' => 'i',
        'щ' => 'o',
        'з' => 'p',
        'ф' => 'a',
        'ы' | 'і' => 's',
        'в' => 'd',
        'а' => 'f',
        'п' => 'g',
        'р' => 'h',
        'о' => 'j',
        'л' => 'k',
        'д' => 'l',
        'я' => 'z',
        'ч' => 'x',
        'с' => 'c',
        'м' => 'v',
        'и' => 'b',
        'т' => 'n',
        'ь' => 'm',
        'Й' => 'Q',
        'Ц' => 'W',
        'У' => 'E',
        'К' => 'R',
        'Е' => 'T',
        'Н' => 'Y',
        'Г' => 'U',
        'Ш' => 'I',
        'Щ' => 'O',
        'З' => 'P',
        'Ф' => 'A',
        'Ы' | 'І' => 'S',
        'В' => 'D',
        'А' => 'F',
        'П' => 'G',
        'Р' => 'H',
        'О' => 'J',
        'Л' => 'K',
        'Д' => 'L',
        'Я' => 'Z',
        'Ч' => 'X',
        'С' => 'C',
        'М' => 'V',
        'И' => 'B',
        'Т' => 'N',
        'Ь' => 'M',
        other => other,
    }
}

/// The session's short key hint; `h` prints the full list.
fn session_hint(ctx: &Context, _filterable: bool) {
    ctx.out.note("r rebuild · d detach · q quit · h keys");
}

/// The full keymap, on `h`. The log-level keys are shown only when there's an
/// os_log stream to filter (the simulator or a macOS app).
fn session_keys_help(ctx: &Context, target: &Target, filterable: bool) {
    ctx.out.note(&session_keys(target));
    if filterable {
        ctx.out
            .note("log level: 1 debug · 2 info · 3 error · 4 off");
    }
}

/// The plain session's key list for `target`. `s` and `o` are listed only
/// where there is a window to capture or bring forward: a simulator, or a
/// macOS app.
fn session_keys(target: &Target) -> String {
    let window = match target {
        Target::Simulator(_) => " · s screenshot · o focus simulator",
        Target::Mac => " · s screenshot · o focus app",
        Target::Device(_) | Target::SpmRun(_) => "",
    };
    format!(
        "r rebuild+relaunch{window} · c clear · d detach (leave the app running) · \
         q quit (terminate the app)"
    )
}

/// The `o` key: bring the Simulator window forward, or the running macOS app.
/// A device's screen isn't on this Mac, so there it only says so.
fn session_foreground(ctx: &Context, plan: &RunPlan, running: Option<&mut Running>) {
    match &plan.target {
        Target::Simulator(_) => {
            let _ = simctl::open_app();
        }
        Target::Mac => {
            if !mac_app_still_running(ctx, running) {
                return;
            }
            match plan.app_bundle() {
                Ok(app) => focus_mac_app(&app.path),
                Err(e) => ctx.out.error(&e),
            }
        }
        Target::Device(_) | Target::SpmRun(_) => {
            ctx.out.note(
                "'o' brings a simulator or macOS app forward; a device has no window on this Mac",
            );
        }
    }
}

/// Whether the session's macOS app is still running, checked before `o`
/// brings it forward. `open` on a bundle that isn't running launches it,
/// outside the session and without its launch arguments, so an app that has
/// exited gets a note instead, and its exit is reported through
/// [`check_exit`] if the idle poll hasn't reported it yet. Shared by the
/// plain session and the `--hot` one.
fn mac_app_still_running(ctx: &Context, running: Option<&mut Running>) -> bool {
    let live = running.is_some_and(|r| {
        check_exit(ctx, r);
        !r.reported_exit
    });
    if !live {
        ctx.out
            .note("the app isn't running; press 'r' to rebuild and launch it");
    }
    live
}

/// Bring a running macOS app forward. `open` on its bundle activates the
/// running instance rather than starting another.
fn focus_mac_app(app: &Path) {
    let _ = process::run("open", &[&app.display().to_string()], None, true);
}

/// The `s` key: screenshot a simulator or macOS target into ./sweetpad-shots/.
fn session_screenshot(ctx: &Context, plan: &RunPlan) {
    let result = match &plan.target {
        Target::Simulator(udid) => {
            let name = sim_name(udid).unwrap_or_else(|| "simulator".to_string());
            let path = super::simulator::default_screenshot_path(&name);
            if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
                let _ = std::fs::create_dir_all(parent);
            }
            simctl::screenshot(udid, &path.display().to_string()).map(|()| path)
        }
        Target::Mac => plan.app_bundle().and_then(|app| {
            let shot = mac_shot_for(ctx, &app.executable, &app.bundle_id)?;
            let path = super::simulator::default_screenshot_path(&shot.name);
            if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
                let _ = std::fs::create_dir_all(parent);
            }
            let (window, _) = wait_for_window(ctx, &shot, None)?;
            macwin::capture_window(window.number, &path).map(|()| path)
        }),
        Target::Device(_) | Target::SpmRun(_) => {
            ctx.out.note("screenshots need a simulator or macOS target");
            return;
        }
    };
    match result {
        Ok(path) => ctx.out.note(&format!("📸 {}", path.display())),
        Err(e) => ctx.out.error(&e),
    }
}

/// A live log-filter choice (the `1`–`4` keys). `Debug`/`Info`/`Error` show that
/// level *and above*; `Off` mutes the stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LogFilter {
    Debug,
    Info,
    Error,
    Off,
}

impl LogFilter {
    /// The minimum entry level to show, as a `u8` compared against
    /// [`oslog::Level::as_u8`]. `Off` sits above the highest level — nothing matches.
    fn threshold(self) -> u8 {
        match self {
            LogFilter::Debug => oslog::Level::Debug.as_u8(),
            LogFilter::Info => oslog::Level::Info.as_u8(),
            LogFilter::Error => oslog::Level::Error.as_u8(),
            LogFilter::Off => oslog::Level::Fault.as_u8() + 1,
        }
    }

    /// What this level shows, for the inline `log level:` marker.
    fn description(self) -> &'static str {
        match self {
            LogFilter::Debug => "all logs",
            LogFilter::Info => "info and above",
            LogFilter::Error => "errors only",
            LogFilter::Off => "muted",
        }
    }
}

/// The default live filter: `info` (hides Debug noise like the Xcode debug-dylib
/// bootstrap), or `debug` under `-v`/`--verbose`.
fn default_filter(out: &Output) -> LogFilter {
    if out.is_verbose() {
        LogFilter::Debug
    } else {
        LogFilter::Info
    }
}

/// Apply a log filter and print an inline marker, so the new threshold is visible
/// in the stream and reads as a setting that governs the logs from here on.
fn set_filter(ctx: &Context, filter: &AtomicU8, choice: LogFilter) {
    filter.store(choice.threshold(), Ordering::Relaxed);
    ctx.out
        .note(&format!("── log level: {} ──", choice.description()));
}

/// What an `r` rebuild asks the session to do next.
enum RebuildOutcome {
    /// Carry on; `build` records how the build ended and `launched` whether the
    /// app came back up (a failed build keeps the session open with nothing
    /// running).
    Continue { build: LastBuild, launched: bool },
    /// Ctrl-C during the rebuild: cancel the whole session.
    Cancelled,
}

/// Stop the running app, rebuild, and relaunch (the `r` key). The session log
/// stream is left running, since it follows the relaunched app by process
/// name, or starts here when this is the session's first launch. Ctrl-C
/// during the rebuild returns [`RebuildOutcome::Cancelled`] so the session ends.
fn do_rebuild(
    ctx: &Context,
    plan: &RunPlan,
    running: &mut Option<Running>,
    logs: &mut SessionLogs,
    filter: &Arc<AtomicU8>,
) -> RebuildOutcome {
    ctx.out.note("»  Restarting — rebuilding…");
    if let Some(old) = running.take() {
        report_stop(ctx, terminate_app(ctx, old));
    }
    let started = Instant::now();
    match build(plan, &ctx.out, None) {
        BuildOutcome::Ok => match start_app(ctx, plan, filter) {
            Ok(r) => {
                *running = Some(r);
                note_launch(ctx, "Relaunched", started);
                logs.launched(ctx, plan, filter);
                RebuildOutcome::Continue {
                    build: LastBuild::Succeeded,
                    launched: true,
                }
            }
            Err(e) => {
                ctx.out.error(&e);
                RebuildOutcome::Continue {
                    build: LastBuild::Succeeded,
                    launched: false,
                }
            }
        },
        // Failed build: nothing runs until the next rebuild; the session stays open.
        BuildOutcome::Failed(e) => {
            ctx.out.error(&e);
            RebuildOutcome::Continue {
                build: LastBuild::Failed,
                launched: false,
            }
        }
        BuildOutcome::Aborted => RebuildOutcome::Cancelled,
    }
}

/// `▶ scheme · configuration · destination [· hot reload]` — the session
/// header shown before the build, so what's about to run (and what was
/// auto-selected) is clear up front; the build time lands on the `✓ Launched
/// in N.Ns` line once it's known.
fn print_summary(ctx: &Context, plan: &RunPlan) {
    let hot = if plan.hot { " · hot reload on" } else { "" };
    ctx.out.note(&format!(
        "▶ {} · {} · {}{hot}",
        plan.scheme,
        plan.configuration,
        destination_label(plan)
    ));
}

/// A human-readable destination name for the summary (simulator/device name where
/// available, else a generic label).
fn destination_label(plan: &RunPlan) -> String {
    match &plan.target {
        Target::Simulator(udid) => sim_name(udid).unwrap_or_else(|| "iOS Simulator".to_string()),
        Target::Device(_) => "device".to_string(),
        Target::Mac => "macOS".to_string(),
        Target::SpmRun(product) => format!("swift run {product}"),
    }
}

/// Look up a booted/known simulator's name by udid (best-effort).
fn sim_name(udid: &str) -> Option<String> {
    simctl::list()
        .ok()?
        .into_iter()
        .find(|s| s.udid == udid)
        .map(|s| s.name)
}

/// Print `✓ {verb} in {N.N}s` for the build+launch that began at `started`.
fn note_launch(ctx: &Context, verb: &str, started: Instant) {
    ctx.out.note(&format!(
        "✓ {verb} in {:.1}s",
        started.elapsed().as_secs_f64()
    ));
}

/// Notice (once) if the running app has exited/crashed, detected by its launched
/// child (the attached console / app process) exiting. Best-effort: a missed notice
/// only costs the convenience alert, never correctness.
fn check_exit(ctx: &Context, running: &mut Running) {
    if running.reported_exit {
        return;
    }
    let Some(child) = running.stream.as_mut() else {
        return;
    };
    // Deregister around the probe: `try_wait` returning `Some` *is* the reap,
    // after which the pid can be recycled and the handler must never signal
    // it — a session stays open for hours after an app crash, plenty of time
    // for the pid space to wrap. Not-exited re-registers (a microsecond
    // window, same class as the accepted spawn→register gap).
    crate::cli::signals::unregister_child(running.reap_slot.take());
    if let Ok(Some(status)) = child.try_wait() {
        ctx.out.alert(&format!("✗ {} exited", running.name));
        running.reported_exit = true;
        if let RunningKind::Mac { recorder } = &running.kind {
            recorder.record(child.id(), status, false);
        }
    } else {
        running.reap_slot = crate::cli::signals::register_child(child.id());
    }
}

/// Where an os_log stream is tapped: a simulator (via `simctl spawn`) or the host
/// (a macOS app). Both speak the same `log stream --style ndjson` format, so
/// [`render_logs`] formats either.
enum LogSource<'a> {
    Simulator(&'a str),
    Mac,
}

/// Whose unified-log entries a stream shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Senders {
    /// The app's own code.
    App,
    /// The app's own code and its NSLog calls. With a debugger attached,
    /// NSLog writes to the unified log instead of stderr, so a debug session
    /// takes it from the stream. A plain run leaves it out: a simulator app
    /// writes NSLog to both, and it would show twice. A device's stream reads
    /// the app's own images only, so it has no NSLog either way.
    AppAndNSLog,
}

/// Spawn an os_log stream as a background child with both stdout and stderr piped,
/// for [`render_logs`] to format and [`render_log_stderr`] to filter. See
/// [`log_command`] for the stream's shape.
fn spawn_logs(
    source: &LogSource,
    app: &AppBundle,
    level: &str,
    marker: Option<&str>,
    senders: Senders,
) -> Result<Child, CliError> {
    let (program, args) = log_command(
        source,
        app,
        level,
        marker,
        &LogFilterArgs::default(),
        senders,
    );
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    process::spawn_piped_both(program, &refs, None)
}

/// The os_log stream level: `info` by default — which hides `Debug`-level entries
/// like the Xcode debug-dylib bootstrap chatter (and the app's own `.debug()`
/// lines) — raised to `debug` under `-v`/`--verbose`.
fn log_level(out: &Output) -> &'static str {
    if out.is_verbose() { "debug" } else { "info" }
}

/// Build the `log stream --style ndjson` command for the app's os_log output at
/// `level` (see [`log_level`]) — `xcrun simctl spawn <udid> log stream …` for a
/// simulator, or the host `log stream …` for a macOS app. The predicate matches by
/// process image — and the Xcode 15+ `.debug.dylib` sender, which carries app code
/// in Debug builds — so logs show even when the app sets no `Logger(subsystem:)`,
/// while Apple framework chatter stays out. ndjson is what [`oslog`] parses.
///
/// A `marker` appends an always-true clause that embeds a session-unique tag in the
/// predicate (and so in the reparented `log` process's argv), so the session can
/// later reap exactly its own stream. No process is named the tag, so
/// `process != "<tag>"` holds for every entry — the matched set is unchanged. Only
/// the simulator reparents its `log` process; the host stream is a direct child, so
/// it's spawned without a marker.
fn log_command(
    source: &LogSource,
    app: &AppBundle,
    level: &str,
    marker: Option<&str>,
    filters: &LogFilterArgs,
    senders: Senders,
) -> (&'static str, Vec<String>) {
    let predicate = log_predicate(app, filters, marker, senders);
    let mut stream = vec![
        "stream".to_string(),
        "--level".to_string(),
        level.to_string(),
        "--style".to_string(),
        "ndjson".to_string(),
        "--predicate".to_string(),
        predicate,
    ];
    match source {
        LogSource::Mac => ("log", stream),
        LogSource::Simulator(udid) => {
            let mut args = vec![
                "simctl".to_string(),
                "spawn".to_string(),
                (*udid).to_string(),
                "log".to_string(),
            ];
            args.append(&mut stream);
            ("xcrun", args)
        }
    }
}

/// The NSPredicate shared by [`log_command`] (stream) and [`log_show_command`]
/// (history): match the app's process image — and the Xcode 15+ `.debug.dylib`
/// sender that carries app code in Debug builds — so logs show even without a
/// `Logger(subsystem:)`, while Apple framework chatter stays out. A raw
/// `--predicate` replaces this wholesale; `--subsystem`/`--category` narrow it.
/// See [`log_command`] for what a `marker` clause is for.
///
/// [`Senders::AppAndNSLog`] also matches NSLog: Foundation sends it, with no
/// subsystem. The predicate can't test for a missing subsystem (`== nil` and
/// `== ""` both match nothing), so it tests for one without a dot, which every
/// Apple subsystem has.
fn log_predicate(
    app: &AppBundle,
    filters: &LogFilterArgs,
    marker: Option<&str>,
    senders: Senders,
) -> String {
    use std::fmt::Write as _;
    let exe = predicate_escape(process_name(app));
    let mut predicate = filters.predicate.clone().unwrap_or_else(|| {
        let nslog = match senders {
            Senders::App => "",
            Senders::AppAndNSLog => " OR (sender == \"Foundation\" AND NOT subsystem CONTAINS \".\")",
        };
        format!(
            "process == \"{exe}\" AND (sender == \"{exe}\" OR sender == \"{exe}.debug.dylib\"{nslog})"
        )
    });
    if let Some(subsystem) = &filters.subsystem {
        let _ = write!(
            predicate,
            " AND subsystem == \"{}\"",
            predicate_escape(subsystem)
        );
    }
    if let Some(category) = &filters.category {
        let _ = write!(
            predicate,
            " AND category == \"{}\"",
            predicate_escape(category)
        );
    }
    if let Some(marker) = marker {
        let _ = write!(
            predicate,
            " AND (process CONTAINS \"{marker}\" OR process != \"{marker}\")"
        );
    }
    predicate
}

/// Build the one-shot `log show --style ndjson --last <dur>` command for the
/// backfill (`app logs --last`) — the host `log` for a macOS app, or `xcrun
/// simctl spawn <udid> log` for a simulator. Unlike `log stream`, `log show`
/// selects verbosity with the `--info`/`--debug` flags rather than `--level`, so
/// `level` maps to those; and it needs no reaping marker, since it exits on its
/// own instead of streaming until killed.
fn log_show_command(
    source: &LogSource,
    app: &AppBundle,
    filters: &LogFilterArgs,
    last: &str,
    level: &str,
) -> (&'static str, Vec<String>) {
    let predicate = log_predicate(app, filters, None, Senders::App);
    let mut show = vec![
        "show".to_string(),
        "--style".to_string(),
        "ndjson".to_string(),
        "--last".to_string(),
        last.to_string(),
        "--predicate".to_string(),
        predicate,
    ];
    // `log show` omits Info/Debug entries unless asked; `--debug` implies both.
    match level {
        "debug" => {
            show.push("--info".to_string());
            show.push("--debug".to_string());
        }
        "info" => show.push("--info".to_string()),
        _ => {}
    }
    match source {
        LogSource::Mac => ("log", show),
        LogSource::Simulator(udid) => {
            let mut args = vec![
                "simctl".to_string(),
                "spawn".to_string(),
                (*udid).to_string(),
                "log".to_string(),
            ];
            args.append(&mut show);
            ("xcrun", args)
        }
    }
}

/// Render a `log stream` child's ndjson stdout (the simulator or a macOS app) as
/// colored lines on a detached thread, dropping entries below the live `filter`
/// threshold. The thread ends when the child's stdout closes — i.e. when the stream
/// is dropped/killed, or the process exits — so it's never joined.
#[allow(clippy::print_stdout)] // live os_log stream on a detached thread
fn render_logs(
    child: &mut Child,
    color: bool,
    filter: Arc<AtomicU8>,
    mut watch: Option<private_logs::Watch>,
) {
    let Some(stdout) = child.stdout.take() else {
        return;
    };
    std::thread::spawn(move || {
        // Lossy line reads: one invalid-UTF-8 byte must not end the thread —
        // dropping the pipe's read end SIGPIPEs the still-writing child.
        process::read_lines_lossy(stdout, &mut |line| {
            let Some(rendered) = oslog::render_ndjson_line(line, color) else {
                return;
            };
            let shown = rendered.level.as_u8() >= filter.load(Ordering::Relaxed);
            if shown {
                println!("{}", rendered.text);
            }
            if let Some(watch) = &mut watch {
                watch.saw(&rendered, shown);
            }
        });
    });
}

/// Render a launched app's own stdout and stderr as blue `HH:MM:SS.sss N [print]`
/// lines on detached threads — its direct console output (`print()`, etc.), stamped
/// with the local arrival time, distinct from os_log ([`render_logs`]). Both pipes
/// are drained so neither blocks the app; known
/// boot noise ([`is_boot_noise`]) is dropped, and lines obey the live `filter` like
/// os_log, so `4 off` silences them too. `own` names the stderr lines that are
/// about sweetpad's launch rather than the app, which are dropped too.
fn render_console(child: &mut Child, color: bool, filter: &Arc<AtomicU8>, own: OwnLines) {
    render_console_pipes(
        child
            .stdout
            .take()
            .map(|s| Box::new(s) as Box<dyn std::io::Read + Send>),
        child
            .stderr
            .take()
            .map(|s| Box::new(s) as Box<dyn std::io::Read + Send>),
        color,
        filter,
        own,
    );
}

/// [`render_console`] for an app's stdout and stderr pipes held without a
/// [`Child`], as a process started by [`process::spawn_suspended`] is.
#[allow(clippy::print_stdout)] // live app stdout/stderr stream on detached threads
fn render_console_pipes(
    stdout: Option<Box<dyn std::io::Read + Send>>,
    stderr: Option<Box<dyn std::io::Read + Send>>,
    color: bool,
    filter: &Arc<AtomicU8>,
    own: OwnLines,
) {
    let pipes = [(stdout, OwnLines::default()), (stderr, own)];
    for (pipe, own) in pipes {
        let Some(pipe) = pipe else {
            continue;
        };
        let filter = Arc::clone(filter);
        std::thread::spawn(move || {
            // Lossy line reads: a binary dump on the app's own stdout must
            // not end this thread — on the Mac target the streamed child *is*
            // the app, and a dropped read end SIGPIPE-kills it mid-session.
            process::read_lines_lossy(pipe, &mut |line| {
                if is_boot_noise(line) || own.covers(line) {
                    return;
                }
                // Console output has no timestamp of its own; stamp it with the local
                // time the line arrived, so it lines up with the os_log stream.
                let now = oslog::now_clock();
                let rendered = oslog::render_console_line(Some(&now), line, color);
                if rendered.level.as_u8() >= filter.load(Ordering::Relaxed) {
                    println!("{}", rendered.text);
                }
            });
        });
    }
}

/// Render the os_log stream child's **stderr** on a detached thread: drop known
/// boot-time noise (see [`is_boot_noise`]) and surface anything else as an
/// `E [system]` line, so a genuine `log` / `simctl` diagnostic (a rejected
/// predicate, say) reads like the rest of the output instead of an unprefixed raw
/// line. Gated by the live `filter` like [`render_logs`], so `4 off` silences it too.
#[allow(clippy::print_stdout)] // live log-tool stderr stream on a detached thread
fn render_log_stderr(child: &mut Child, color: bool, filter: Arc<AtomicU8>) {
    let Some(stderr) = child.stderr.take() else {
        return;
    };
    std::thread::spawn(move || {
        process::read_lines_lossy(stderr, &mut |line| {
            if line.trim().is_empty() || is_boot_noise(line) {
                return;
            }
            let rendered = oslog::render_fields(None, "Error", "system", line, color);
            if rendered.level.as_u8() >= filter.load(Ordering::Relaxed) {
                println!("{}", rendered.text);
            }
        });
    });
}

/// Whether a line is harmless boot-time noise worth hiding wherever it surfaces — the
/// log-stream stderr ([`render_log_stderr`]) or the app's own console
/// ([`render_console`]). A process launched into the simulator's user context can't
/// resolve the host uid against the sim's user database, so libSystem prints
/// `getpwuid_r did not find a match for uid <n>`. It says nothing useful, so drop it;
/// genuine diagnostics fall through to their renderer.
fn is_boot_noise(line: &str) -> bool {
    line.contains("getpwuid_r did not find a match for uid")
}

/// Whether a line is AppKit's note that [`IGNORE_PERSISTENCE`] took effect,
/// which it writes to stderr at every launch that carries the pair, after
/// the usual `<date> <App>[<pid>:<tid>] ` log prefix:
/// `ApplePersistenceIgnoreState: Existing state will not be touched. New
/// state will be written to <path>`. The message has to open the line, so an
/// app's own line that merely quotes it still shows.
fn is_persistence_note(line: &str) -> bool {
    const NOTE: &str = "ApplePersistenceIgnoreState: Existing state will not be touched";
    let message = line.split_once("] ").map_or(line, |(_, rest)| rest);
    message.starts_with(NOTE)
}

/// Whether a line is the hot-reload client's note that its connection ended
/// while it waited for the next command, which it logs through NSLog when the
/// session's injection server closes at quit or detach, after the usual log
/// prefix: `[<InjectionNext: 0x…> readInt:0x… length:4] error: 0 Operation
/// not supported`. Zero bytes read is the connection ending between commands;
/// a read cut off partway reports a count and still shows.
fn is_injection_disconnect(line: &str) -> bool {
    let message = line.split_once("] ").map_or(line, |(_, rest)| rest);
    message.starts_with("[<InjectionNext: ")
        && message.contains(" readInt:")
        && message.contains(" length:4] error: 0 ")
}

/// The stderr lines of a launched app that are about sweetpad's own doing
/// rather than the app, which the session leaves out of the app's output.
#[derive(Debug, Clone, Copy, Default)]
struct OwnLines {
    /// AppKit's note about an `-ApplePersistenceIgnoreState` sweetpad added
    /// ([`RunPlan::added_ignore_persistence`], [`is_persistence_note`]).
    persistence_note: bool,
    /// The injection client's line for the hot session's server going away
    /// ([`is_injection_disconnect`]).
    injection_disconnect: bool,
}

impl OwnLines {
    /// The lines a plain session leaves out of `plan`'s app.
    fn of(plan: &RunPlan) -> Self {
        OwnLines {
            persistence_note: plan.added_ignore_persistence,
            injection_disconnect: false,
        }
    }

    /// Whether `line` is one of these.
    fn covers(self, line: &str) -> bool {
        (self.persistence_note && is_persistence_note(line))
            || (self.injection_disconnect && is_injection_disconnect(line))
    }
}

/// Render a device's `pymobiledevice3` syslog stdout on a detached thread, mirroring
/// [`render_logs`]: parse each line, keep only the app's own images (its executable
/// or `.debug.dylib`, the analog of the `log stream` `sender ==` predicate), drop
/// entries below the live `filter` threshold, and format via [`oslog::render_fields`]
/// so device logs read identically to the simulator's.
#[allow(clippy::print_stdout)] // live device syslog stream on a detached thread
fn render_device_logs(child: &mut Child, color: bool, exe: String, filter: Arc<AtomicU8>) {
    let Some(stdout) = child.stdout.take() else {
        return;
    };
    let debug_dylib = format!("{exe}.debug.dylib");
    std::thread::spawn(move || {
        // Multi-line messages (JSON dumps, stack traces) span several physical
        // lines; only the first matches the syslog shape. Print the rest
        // verbatim while they continue an entry that was just shown, instead
        // of silently dropping lines 2..n of the app's own message.
        let mut continuing = false;
        process::read_lines_lossy(stdout, &mut |line| {
            let Some(entry) = pymobiledevice3::parse_line(line) else {
                if continuing {
                    println!("{line}");
                }
                return;
            };
            if entry.image != exe && entry.image != debug_dylib {
                continuing = false;
                return;
            }
            let rendered = oslog::render_fields(
                Some(entry.timestamp),
                entry.level,
                entry.category,
                entry.message,
                color,
            );
            continuing = rendered.level.as_u8() >= filter.load(Ordering::Relaxed);
            if continuing {
                println!("{}", rendered.text);
            }
        });
    });
}

/// Start the session's os_log stream (see [`LogStream`]) — the simulator's or a
/// macOS app's via `log stream`, or a device's via `pymobiledevice3`. `None` if the
/// app bundle or stream can't be resolved, or (for a device) when `pymobiledevice3`
/// is missing — logs are best-effort and the device console keeps working. The
/// stream carries every level; `filter` decides what's shown, so the live filter
/// can reveal debug on demand without restarting it.
fn start_logs(
    ctx: &Context,
    plan: &RunPlan,
    filter: &Arc<AtomicU8>,
    senders: Senders,
) -> Option<LogStream> {
    let app = plan.app_bundle().ok()?;
    let (source, marker) = match &plan.target {
        Target::Simulator(udid) => (LogSource::Simulator(udid), Some(log_stream_marker())),
        Target::Mac => (LogSource::Mac, None),
        Target::Device(id) => return start_device_logs(ctx, id, &app, filter),
        Target::SpmRun(_) => return None,
    };
    let mut child = spawn_logs(&source, &app, "debug", marker.as_deref(), senders).ok()?;
    // Only a Mac redacts what the stream reads.
    let watch = matches!(plan.target, Target::Mac)
        .then(|| private_logs::Watch::new(&app, plan.private_logs, senders, ctx.out.clone()));
    render_logs(&mut child, ctx.out.use_color(), Arc::clone(filter), watch);
    render_log_stderr(&mut child, ctx.out.use_color(), Arc::clone(filter));
    let reap_slot = crate::cli::signals::register_child(child.id());
    Some(LogStream {
        child,
        marker,
        reap_slot,
    })
}

/// Start a physical device's os_log stream via `pymobiledevice3` — the host `log`
/// can't target a device, and the devicectl console carries only stdout/stderr, so
/// this is where `os_log`/`Logger` output comes from. Augments the console; returns
/// `None` with an install hint when `pymobiledevice3` is absent, so the run keeps
/// its console output.
fn start_device_logs(
    ctx: &Context,
    device: &str,
    app: &AppBundle,
    filter: &Arc<AtomicU8>,
) -> Option<LogStream> {
    if !cfg!(target_os = "macos") && crate::cli::device_network::configured() {
        let mut request = network_log_request(device, app, "debug", &LogFilterArgs::default());
        request["readyEvent"] = false.into();
        let mut child = crate::cli::device_network::spawn(&request).ok()?;
        render_logs(&mut child, ctx.out.use_color(), Arc::clone(filter), None);
        let reap_slot = crate::cli::signals::register_child(child.id());
        return Some(LogStream {
            child,
            marker: None,
            reap_slot,
        });
    }
    if !pymobiledevice3::is_available() {
        ctx.out.alert(&format!(
            "{} not found — device os_log won't be streamed (the console still shows stdout/stderr).",
            pymobiledevice3::BINARY
        ));
        ctx.out
            .note("  install: brew install uv && uv tool install pymobiledevice3");
        return None;
    }
    let exe = process_name(app).to_string();
    let mut child = pymobiledevice3::spawn(device, &exe).ok()?;
    render_device_logs(&mut child, ctx.out.use_color(), exe, Arc::clone(filter));
    let reap_slot = crate::cli::signals::register_child(child.id());
    // `pymobiledevice3` is a direct child, killed on drop — no reparented `log` to reap.
    Some(LogStream {
        child,
        marker: None,
        reap_slot,
    })
}

/// A per-session, regex-safe tag for the log stream's predicate, so its reparented
/// `log` process can be reaped by exactly this session on drop (see [`LogStream`]).
/// Unique across concurrent runs (our pid) and across streams within one run (a
/// counter); plain ASCII, so `pkill -f` matches it literally rather than as a regex.
fn log_stream_marker() -> String {
    static SEQ: AtomicU32 = AtomicU32::new(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    format!("sweetpad-logstream-{}-{seq}", std::process::id())
}

/// The app's process name (CFBundleExecutable) — the predicate key for the log
/// stream and the marker used to reap it.
fn process_name(app: &AppBundle) -> &str {
    app.executable
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
}

/// The stage-only `app` actions (install/launch/logs/stop) share resolution.
#[derive(Clone, Copy)]
enum Stage {
    Install,
    Launch,
    Uninstall,
    Stop,
}

/// The passthrough for a verb that finds an already-built product instead of
/// building one: the project's `[xcodebuild] args`, since it takes no `--`
/// tail. Those arguments decide where the build put the `.app`, so a plan
/// without them looks somewhere other than where `build` wrote it, or runs a
/// stale product that `build` and `app run` refuse to go near.
fn project_xcodebuild_args(ctx: &Context) -> Result<Vec<String>, CliError> {
    ctx.xcodebuild_args(xcodebuild::Action::Build, &[])
}

/// `tail` is what this invocation adds to the project's arguments: the `--`
/// passthrough `install` builds with, or the `-derivedDataPath` that `launch
/// --derived-data-path` locates the product by.
fn simple(
    ctx: &mut Context,
    stage: Stage,
    launch: &LaunchArgs,
    stage_target: &StageTargetArgs,
    tail: &[String],
) -> CommandResult {
    let on_device = stage_target.device || stage_target.device_id.is_some();
    // `stop` acts on the *running* app: when a launch is recorded, use it
    // directly instead of resolving (and possibly prompting for, and
    // remembering) a whole build target just to kill a process. Targeting
    // flags that name another app opt out: `app stop --scheme Other` means
    // that scheme's app, not whatever launched last.
    if matches!(stage, Stage::Stop)
        && let Some(last) = matching_last_launch(ctx, stage_target)
    {
        let held = last
            .simulator_udid
            .as_deref()
            .zip(resolve::container(ctx).ok());
        if let Some((udid, container)) = &held
            && let Some(other) = sim_hold::elsewhere(ctx, container, udid)
        {
            return Ok(Rendered::data(stopped_nothing(
                &other,
                &last.bundle_identifier,
                udid,
            )));
        }
        if let Some(result) = stop_recorded(ctx, &last) {
            if result.is_ok()
                && let Some((udid, container)) = &held
            {
                sim_hold::release(&container.key(), udid);
            }
            return result;
        }
    }

    // Every stage plans with the project's `[xcodebuild] args`, not only the
    // one that builds (see `project_xcodebuild_args`).
    let passthrough = ctx.xcodebuild_args(xcodebuild::Action::Build, tail)?;
    // Simulator by default (the common headless case); --device/--device-id
    // switch every stage to devicectl.
    let opts = RunOpts {
        device: on_device,
        device_id: stage_target.device_id.as_deref(),
        mac: stage_target.mac,
        no_logs: true,
        detach: false,
        hot: false,
        hot_explicit: false,
        hot_mode: Mode::Resolver,
        hot_selfcheck: None,
        keep_sandbox: false,
        hot_entitlements: None,
        launch,
        passthrough: &passthrough,
        uses: match stage {
            Stage::Install => Uses::Briefly("sweetpad app install"),
            Stage::Launch => Uses::App("sweetpad app launch"),
            Stage::Uninstall | Stage::Stop => Uses::Nothing,
        },
    };
    let plan = plan(ctx, &opts)?;
    let app = plan.app_bundle()?;
    if let (Stage::Stop | Stage::Uninstall, Target::Simulator(udid)) = (stage, &plan.target)
        && let Some(other) = sim_hold::elsewhere(ctx, &plan.resolved.container, udid)
    {
        if matches!(stage, Stage::Uninstall) {
            return Err(other.not_uninstalled(udid));
        }
        return Ok(Rendered::data(stopped_nothing(
            &other,
            &app.bundle_id,
            udid,
        )));
    }

    let mut report = match &plan.target {
        Target::Simulator(udid) => simple_on_simulator(ctx, stage, &plan, &app, udid)?,
        Target::Device(id) => simple_on_device(ctx, stage, &plan, &app, id)?,
        // A macOS app needs no install step — it runs in place out of
        // DerivedData — but `launch` and `stop` are real operations on it.
        Target::Mac if matches!(stage, Stage::Stop) => {
            stop_mac(ctx, &app.executable, &app.bundle_id)?
        }
        Target::Mac if matches!(stage, Stage::Launch) => launch_mac(ctx, &plan, &app)?,
        Target::Mac | Target::SpmRun(_) => {
            return Err(CliError::new(
                "app install/uninstall act on a simulator or device — a macOS app is built \
                 in place; use 'app launch --mac' to start it or 'app run --mac' to follow it",
            ));
        }
    };
    if matches!(stage, Stage::Launch) {
        record_last_launched(ctx, &plan);
        report.left_open = plan.left_open();
    }
    if let (Stage::Stop, Target::Simulator(udid)) = (stage, &plan.target) {
        sim_hold::release(&plan.resolved.container.key(), udid);
    }
    Ok(Rendered::data(report))
}

/// Where a detached macOS app's console output goes. Its stdio cannot be a
/// pipe to us — we exit immediately and the app would die on its next `print`
/// (see [`HotApp::detach_note`]) — so it is redirected to a file the user can
/// tail afterwards (`app logs --mac`, or [`follow_console_file`]).
pub(crate) fn detached_log_path(bundle_id: &str) -> Option<std::path::PathBuf> {
    let dir = sweetpad_core::paths::sweetpad_state_dir()?.join("logs");
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir.join(format!("{bundle_id}.log")))
}

/// Open (truncating) the file a detached macOS app's stdout/stderr are captured
/// to, stamped with a one-line run header. The file is reused per bundle id, so
/// truncating is what keeps a later `app logs` read from replaying `print`
/// output left by a previous run — the exact staleness that made the captured
/// file untrustworthy. The two returned handles share one open file
/// description, so stdout and stderr append in order after the header. `None`
/// (no writable state dir) leaves the caller to discard the app's stdio.
fn open_detached_log(
    path: &Path,
    app: &AppBundle,
    plan: &RunPlan,
) -> Option<(std::fs::File, std::fs::File)> {
    use std::io::Write as _;
    let file = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(path)
        .ok()?;
    let _ = writeln!(
        &file,
        "{}",
        launch_header(
            process_name(app),
            &oslog::now_clock(),
            &plan.launch.args,
            plan.added_ignore_persistence
        )
    );
    let err = file.try_clone().ok()?;
    Some((file, err))
}

/// How the run header of a captured file opens and closes.
const HEADER_OPEN: &str = "=== sweetpad launched ";
const HEADER_CLOSE: &str = " ===";

/// The header's last clause when sweetpad put [`IGNORE_PERSISTENCE`] ahead of
/// the app's arguments itself. The file is the app's own stderr, so this is
/// how a later read of it knows that AppKit's note about the key is
/// sweetpad's to leave out ([`CapturedLog`]).
const HEADER_OURS: &str = " · sweetpad added: -ApplePersistenceIgnoreState YES";

/// The one-line run header [`open_detached_log`] writes, e.g. `=== sweetpad
/// launched MyApp at 12:00:00.000 · args: --flag ===`. `args` are the
/// process's; with `ours_ignore_persistence` they open with the pair
/// sweetpad added, which the header names in its own clause instead.
fn launch_header(
    name: &str,
    clock: &str,
    args: &[String],
    ours_ignore_persistence: bool,
) -> String {
    let (ours, args) = if ours_ignore_persistence {
        (
            HEADER_OURS,
            args.get(IGNORE_PERSISTENCE.len()..).unwrap_or_default(),
        )
    } else {
        ("", args)
    };
    let args = if args.is_empty() {
        String::new()
    } else {
        format!(" · args: {}", args.join(" "))
    };
    format!("{HEADER_OPEN}{name} at {clock}{args}{ours}{HEADER_CLOSE}")
}

/// Reads a detached launch's captured file ([`detached_log_path`]) a line at
/// a time. Its run header is sweetpad's, not the app's, so it renders as a
/// dim `── … ──` separator in human output and is left out of the JSON
/// stream, and AppKit's persistence note is left out when the header says
/// sweetpad added the key. A key the caller or the scheme set keeps its note.
#[derive(Default)]
struct CapturedLog {
    ours_ignore_persistence: bool,
}

/// What one line of a captured file is ([`CapturedLog::read`]).
#[derive(Debug, PartialEq, Eq)]
enum CapturedLine {
    /// The run header, as its separator reads.
    Header(String),
    /// A line sweetpad's launch caused, left out.
    Own,
    /// One of the app's own lines.
    App,
}

impl CapturedLog {
    /// Read one line of the file, its trailing newline already trimmed.
    fn read(&mut self, text: &str) -> CapturedLine {
        if let Some(inner) = text
            .strip_prefix(HEADER_OPEN)
            .and_then(|rest| rest.strip_suffix(HEADER_CLOSE))
        {
            self.ours_ignore_persistence = inner.ends_with(HEADER_OURS);
            return CapturedLine::Header(format!("── sweetpad launched {inner} ──"));
        }
        if self.ours_ignore_persistence && is_persistence_note(text) {
            return CapturedLine::Own;
        }
        CapturedLine::App
    }

    /// Emit one line of the file, a trailing newline trimmed. Returns whether
    /// it was one of the app's lines, the only ones an `--until` matches.
    #[allow(clippy::print_stdout)] // the point of `app logs` is stdout
    fn emit(&mut self, buf: &[u8], color: bool, json: bool) -> bool {
        let mut line = buf;
        while matches!(line.last(), Some(b'\n' | b'\r')) {
            line = &line[..line.len() - 1];
        }
        match self.read(&String::from_utf8_lossy(line)) {
            CapturedLine::Header(rule) => {
                if !json {
                    let rule = if color {
                        format!("\x1b[90m{rule}\x1b[0m")
                    } else {
                        rule
                    };
                    println!("{rule}");
                }
                false
            }
            CapturedLine::Own => false,
            CapturedLine::App => {
                emit_console_line(line, color, json);
                true
            }
        }
    }
}

/// Start a macOS app and return, leaving it running — the counterpart to
/// [`stop_mac`]. Unlike `app run --mac`, the process does not belong to this
/// CLI: it gets its own session (so a Ctrl-C in this terminal can't reach it)
/// and file-backed stdio (so it survives our exit).
fn launch_mac(
    ctx: &mut Context,
    plan: &RunPlan,
    app: &AppBundle,
) -> Result<AppStageReport, CliError> {
    if !app.executable.exists() {
        let elsewhere = if xcodebuild_args::has_flag(&plan.passthrough, "-derivedDataPath") {
            ""
        } else {
            ", or pass '--derived-data-path <dir>' if it was built with \
             '-- -derivedDataPath <dir>'"
        };
        return Err(CliError::new(format!(
            "{} isn't built yet; build it with {}{elsewhere}",
            app.path.display(),
            follow_up(ctx, "build", &["--on", "mac"])
        )));
    }
    let (pid, log) = spawn_detached_mac(ctx, plan, app)?;
    Ok(AppStageReport {
        action: "launched",
        note: format!("Launched {}", app.bundle_id),
        bundle_id: app.bundle_id.clone(),
        udid: None,
        pid: pid.try_into().ok(),
        detail: log.map(|p| format!("output → {}", p.display())),
        left_open: None,
    })
}

/// Give a directly-spawned macOS app its own session, detaching it from this
/// terminal's job control. Wanted when the app outlives us; not wanted for a
/// session child that Ctrl-C should still reach.
fn own_session_on_spawn(cmd: &mut std::process::Command) {
    use std::os::unix::process::CommandExt;
    // Safety: `setsid` is async-signal-safe and touches no shared state; this
    // closure runs in the forked child before `exec`.
    unsafe {
        cmd.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
}

/// Stop a just-spawned app so a debugger can attach, and report its pid.
///
/// Deliberately signalled from the parent *after* `spawn`, not from
/// `pre_exec`: that hook runs before `exec`, and stopping there deadlocks —
/// `spawn` blocks reading the child's exec-status pipe, which never closes.
/// The cost is that the stop lands just after `exec` (during dyld load)
/// rather than being a hard pre-`main` guarantee.
fn stop_for_debugger(ctx: &Context, pid: u32) {
    if let Ok(pid) = i32::try_from(pid) {
        // Safety: signalling a child we just spawned and have not reaped.
        unsafe {
            libc::kill(pid, libc::SIGSTOP);
        }
    }
    ctx.out.note(&format!(
        "stopped for the debugger — attach to pid {pid}, then 'kill -CONT {pid}' to continue"
    ));
}

/// Spawn a macOS app so it outlives this process, returning its pid and the
/// file its console output goes to. Shared by `app launch --mac` and
/// `app run --mac --detach`.
///
/// Spawning the executable directly (rather than via `open`) is what lets
/// `--env` reach the process; `open` forwards arguments but not environment.
fn spawn_detached_mac(
    ctx: &Context,
    plan: &RunPlan,
    app: &AppBundle,
) -> Result<(u32, Option<std::path::PathBuf>), CliError> {
    // Replace any instance already running, matching `simctl launch
    // --terminate-running-process` and `devicectl … --terminate-existing`.
    // Without this the same verb means "replace" on two targets and "start a
    // duplicate" on the third — and the duplicate would silently ignore the
    // `--arg`/`--env` the caller just passed.
    if let Ok(pids) = macwin::pids_for_executable(&app.executable)
        && !pids.is_empty()
    {
        for pid in &pids {
            // Safety: SIGTERM to a pid we resolved from the app's own
            // executable path; the app gets its normal termination path.
            unsafe {
                libc::kill(*pid, libc::SIGTERM);
            }
        }
    }
    let env = plan.launch.env_pairs("")?;
    let log = detached_log_path(&app.bundle_id);
    let mut cmd = std::process::Command::new(app.executable.as_os_str());
    cmd.args(&plan.launch.args)
        .envs(env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .stdin(std::process::Stdio::null());
    match log.as_ref().and_then(|p| open_detached_log(p, app, plan)) {
        Some((out, err)) => {
            cmd.stdout(out).stderr(err);
        }
        // No writable state dir: discard rather than inherit our stdio, which
        // would tie the app's lifetime to this terminal.
        None => {
            cmd.stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null());
        }
    }
    // Own session: the app must not receive this terminal's job-control
    // signals once we're gone. `--wait-for-debugger` additionally stops the
    // process before it runs `main`, so a debugger can attach to the pid we
    // report — the macOS equivalent of simctl's `--wait-for-debugger`, which
    // this path used to accept and silently drop.
    own_session_on_spawn(&mut cmd);
    let child = ctx.out.step("Launching app", || {
        cmd.spawn().map_err(|e| {
            CliError::new(format!("failed to run '{}': {e}", app.executable.display()))
        })
    })?;
    // Deliberately not registered with the signal registry and never waited
    // on: it outlives this process. Dropping `Child` on Unix does not kill it.
    if plan.launch.wait_for_debugger {
        stop_for_debugger(ctx, child.id());
    }
    Ok((child.id(), log))
}

/// Terminate a running macOS app by its executable path: SIGTERM to every
/// matching pid (the graceful quit — the app can save state and exit).
fn stop_mac(ctx: &Context, executable: &Path, bundle_id: &str) -> Result<AppStageReport, CliError> {
    let pids = macwin::pids_for_executable(executable)?;
    if pids.is_empty() {
        return Err(CliError::new(format!("{bundle_id} isn't running")));
    }
    ctx.out.step("Terminating app", || {
        for pid in &pids {
            unsafe {
                libc::kill(*pid, libc::SIGTERM);
            }
        }
    });
    Ok(AppStageReport {
        action: "terminated",
        note: format!("Terminated {bundle_id}"),
        bundle_id: bundle_id.to_string(),
        udid: None,
        pid: pids.first().copied(),
        detail: None,
        left_open: None,
    })
}

/// The `RunOpts` shared by `app debug`/`app diagnose`: build + install and
/// hand off to lldb, never a hot session, no log streaming.
fn lldb_run_opts<'a>(
    stage_target: &'a StageTargetArgs,
    launch: &'a LaunchArgs,
    passthrough: &'a [String],
    what: &'static str,
) -> RunOpts<'a> {
    RunOpts {
        device: stage_target.device || stage_target.device_id.is_some(),
        device_id: stage_target.device_id.as_deref(),
        mac: stage_target.mac,
        no_logs: true,
        detach: false,
        hot: false,
        hot_explicit: false,
        hot_mode: Mode::Resolver,
        hot_selfcheck: None,
        keep_sandbox: false,
        hot_entitlements: None,
        launch,
        passthrough,
        uses: Uses::App(what),
    }
}

/// Build, install, and launch the app **suspended** on `udid`, returning the
/// bundle and the stopped pid for lldb to attach to. Shared by interactive
/// `app debug`, `app debug --batch`, and `app diagnose` on a simulator.
fn launch_suspended_on_sim(
    ctx: &Context,
    plan: &RunPlan,
    udid: &str,
) -> Result<(AppBundle, u32), CliError> {
    let app = build_and_install(plan, &ctx.out)?;
    let env = plan.launch.env_pairs("SIMCTL_CHILD_")?;
    let mut launch_opts = plan.simctl_launch(&env);
    launch_opts.wait_for_debugger = true;
    let launched = ctx.out.step("Launching app (suspended)", || {
        simctl::launch_opts(udid, &app.bundle_id, &launch_opts)
    })?;
    // `simctl launch` prints `<bundle>: <pid>`.
    let pid = launched
        .trim()
        .rsplit(':')
        .next()
        .map(str::trim)
        .and_then(|p| p.parse::<u32>().ok())
        .ok_or_else(|| {
            CliError::new(format!(
                "could not read the launched pid from simctl output {launched:?}"
            ))
        })?;
    Ok((app, pid))
}

/// `app debug`: attach lldb to the built app. Interactive by default; with
/// `--batch` it drives lldb from `--cmd` commands and streams the output
/// (for scripts and agents). On a simulator the app is launched suspended and
/// lldb attaches; on macOS lldb owns the launch outright.
fn debug(
    ctx: &mut Context,
    stage_target: &StageTargetArgs,
    launch: &LaunchArgs,
    batch: &DebugBatchArgs,
    passthrough: &[String],
) -> CommandResult {
    // `--batch` streams lldb's output live; like `app run` there's no coherent
    // one-shot JSON for it. Point at `app diagnose` for a structured report.
    if batch.batch && (ctx.out.is_json() || ctx.out.is_ndjson()) {
        return Err(CliError::new(
            "'app debug --batch' streams lldb output and has no machine-readable form; use \
             'app diagnose -o json' for a structured exception/crash report",
        )
        .kind(ErrorKind::Usage));
    }
    let opts = lldb_run_opts(stage_target, launch, passthrough, "sweetpad app debug");
    let mut plan = plan(ctx, &opts)?;
    // lldb copies the app's log text onto its stderr in full.
    plan.private_logs = false;
    match &plan.target {
        // A macOS app runs on this machine, so lldb can own the launch
        // outright — no suspended-launch-then-attach dance, and breakpoints
        // can be set before the process exists.
        Target::Mac if batch.batch => debug_batch_mac(ctx, &plan, batch),
        Target::Mac => debug_mac(ctx, &plan),
        Target::Simulator(udid) => {
            let udid = udid.clone();
            if batch.batch {
                debug_batch_sim(ctx, &plan, &udid, batch)
            } else {
                debug_sim_interactive(ctx, &plan, &udid)
            }
        }
        Target::Device(_) => Err(CliError::new(
            "app debug can't drive a physical device yet; debug on a simulator, or \
             attach Xcode to the device",
        )),
        Target::SpmRun(_) => Err(CliError::new(
            "app debug works on an app target; for a Swift package run 'lldb -- swift run'",
        )),
    }
}

/// Interactive `app debug` on a simulator: launch suspended, then attach
/// `lldb -p <pid>` and hand over the terminal — type `continue` to resume.
fn debug_sim_interactive(ctx: &mut Context, plan: &RunPlan, udid: &str) -> CommandResult {
    let (app, pid) = launch_suspended_on_sim(ctx, plan, udid)?;
    ctx.out.note(&format!(
        "attaching lldb to {} (pid {pid}) — type 'continue' to resume the app",
        app.bundle_id
    ));
    // Ctrl-C inside lldb is its break-into-the-debuggee gesture; the terminal
    // delivers it to the whole foreground group, and the CLI dying underneath
    // would orphan lldb against the shell prompt.
    crate::cli::signals::with_sigint_ignored(|| {
        process::stream("lldb", &["-p", &pid.to_string()], None)
    })
    .map(|()| Rendered::Streamed)
    .map_err(|e| e.context("attaching lldb"))
}

/// `app debug --batch` on a simulator: launch suspended, then run lldb
/// non-interactively against the attached pid from the user's `--cmd` chain.
fn debug_batch_sim(
    ctx: &mut Context,
    plan: &RunPlan,
    udid: &str,
    batch: &DebugBatchArgs,
) -> CommandResult {
    let (app, pid) = launch_suspended_on_sim(ctx, plan, udid)?;
    let args = batch_lldb_args(&LldbTarget::AttachPid(pid), &batch.cmd, &batch.on_crash);
    ctx.out.note(&format!(
        "running lldb --batch against {} (pid {pid})",
        app.bundle_id
    ));
    let pid_i32 = i32::try_from(pid).unwrap_or(0);
    run_lldb_streamed(&args, &[], batch_timeout(batch.timeout), || vec![pid_i32])
        .map(|()| Rendered::Streamed)
}

/// `app debug --batch` on macOS: lldb owns the launch, driven from `--cmd`.
fn debug_batch_mac(ctx: &mut Context, plan: &RunPlan, batch: &DebugBatchArgs) -> CommandResult {
    let app = build_and_install(plan, &ctx.out)?;
    let env = plan.launch.env_pairs("")?;
    let exe = app.executable.display().to_string();
    let args = batch_lldb_args(
        &LldbTarget::Mac {
            exe: &exe,
            args: &plan.launch.args,
        },
        &batch.cmd,
        &batch.on_crash,
    );
    ctx.out
        .note(&format!("running lldb --batch on {}", app.bundle_id));
    let executable = app.executable.clone();
    run_lldb_streamed(&args, &env, batch_timeout(batch.timeout), || {
        macwin::pids_for_executable(&executable).unwrap_or_default()
    })
    .map(|()| Rendered::Streamed)
}

/// The simulator side of a lifecycle stage.
fn simple_on_simulator(
    ctx: &mut Context,
    stage: Stage,
    plan: &RunPlan,
    app: &AppBundle,
    udid: &str,
) -> Result<AppStageReport, CliError> {
    Ok(match stage {
        Stage::Install => {
            plan.run_build(&ctx.out)
                .map_err(|e| e.or_kind(ErrorKind::BuildFailure))?;
            ctx.out.step("Booting simulator", || simctl::boot(udid))?;
            ctx.out.step("Installing app", || {
                simctl::install(udid, &app.path.display().to_string())
            })?;
            stage_report(
                "installed",
                &format!("Installed {}", app.bundle_id),
                app,
                udid,
                None,
            )
        }
        Stage::Launch => {
            ctx.out.step("Booting simulator", || simctl::boot(udid))?;
            // Bring the Simulator window up so the launched app is visible (best-effort).
            let _ = simctl::open_app();
            let env = plan.launch.env_pairs("SIMCTL_CHILD_")?;
            let launch_opts = plan.simctl_launch(&env);
            let out = ctx.out.step("Launching app", || {
                simctl::launch_opts(udid, &app.bundle_id, &launch_opts)
            })?;
            let detail = out.trim().to_string();
            stage_report(
                "launched",
                &format!("Launched {} → {detail}", app.bundle_id),
                app,
                udid,
                Some(detail),
            )
        }
        Stage::Uninstall => {
            ctx.out.step("Booting simulator", || simctl::boot(udid))?;
            ctx.out.step("Uninstalling app", || {
                simctl::uninstall(udid, &app.bundle_id)
            })?;
            stage_report(
                "uninstalled",
                &format!("Uninstalled {}", app.bundle_id),
                app,
                udid,
                None,
            )
        }
        Stage::Stop => {
            ctx.out.step("Terminating app", || {
                simctl::terminate(udid, &app.bundle_id)
            })?;
            stage_report(
                "terminated",
                &format!("Terminated {}", app.bundle_id),
                app,
                udid,
                None,
            )
        }
    })
}

/// The devicectl side of a lifecycle stage.
fn simple_on_device(
    ctx: &mut Context,
    stage: Stage,
    plan: &RunPlan,
    app: &AppBundle,
    id: &str,
) -> Result<AppStageReport, CliError> {
    Ok(match stage {
        Stage::Install => {
            plan.run_build(&ctx.out)
                .map_err(|e| e.or_kind(ErrorKind::BuildFailure))?;
            ctx.out.step("Installing app on device", || {
                devicectl::install(id, &app.path.display().to_string())
            })?;
            stage_report(
                "installed",
                &format!("Installed {} on device", app.bundle_id),
                app,
                id,
                None,
            )
        }
        Stage::Launch => {
            let out = ctx.out.step("Launching app on device", || {
                devicectl::launch(
                    id,
                    &app.bundle_id,
                    &plan.launch.args,
                    &plan.launch.env_pairs("DEVICECTL_CHILD_")?,
                    plan.launch.wait_for_debugger,
                )
            })?;
            let detail = out.trim().to_string();
            stage_report(
                "launched",
                &format!("Launched {} on device → {detail}", app.bundle_id),
                app,
                id,
                Some(detail),
            )
        }
        Stage::Uninstall => {
            ctx.out.step("Uninstalling app from device", || {
                devicectl::uninstall(id, &app.bundle_id)
            })?;
            stage_report(
                "uninstalled",
                &format!("Uninstalled {} from device", app.bundle_id),
                app,
                id,
                None,
            )
        }
        Stage::Stop => {
            ctx.out.step("Terminating app on device", || {
                devicectl::terminate(id, &app_dir_name(&app.path))
            })?;
            stage_report(
                "terminated",
                &format!("Terminated {} on device", app.bundle_id),
                app,
                id,
                None,
            )
        }
    })
}

fn stage_report(
    action: &'static str,
    note: &str,
    app: &AppBundle,
    udid: &str,
    detail: Option<String>,
) -> AppStageReport {
    AppStageReport {
        action,
        note: note.to_string(),
        bundle_id: app.bundle_id.clone(),
        udid: Some(udid.to_string()),
        pid: None,
        detail,
        left_open: None,
    }
}

/// What `app stop` reports when another checkout is on the simulator and this
/// one isn't. Not an error: the caller's own app is no longer there, which is
/// all it asked for.
fn stopped_nothing(other: &sim_hold::Elsewhere, bundle_id: &str, udid: &str) -> AppStageReport {
    let state = other.state();
    AppStageReport {
        action: "none",
        note: format!("Stopped nothing: this checkout isn't using the simulator. {state}"),
        bundle_id: bundle_id.to_string(),
        udid: Some(udid.to_string()),
        pid: None,
        detail: Some(state),
        left_open: None,
    }
}

/// Serve `app stop` from the recorded last launch: no scheme resolution, no
/// build-settings query, no prompting. `None` (fall back to the full plan)
/// when the record lacks what its kind needs to find the process.
fn stop_recorded(ctx: &Context, last: &LastLaunchedApp) -> Option<CommandResult> {
    match last.kind.as_str() {
        "simulator" => {
            let udid = last.simulator_udid.clone()?;
            Some(
                ctx.out
                    .step("Terminating app", || {
                        simctl::terminate(&udid, &last.bundle_identifier)
                    })
                    .map(|()| {
                        Rendered::data(AppStageReport {
                            action: "terminated",
                            note: format!("Terminated {}", last.bundle_identifier),
                            bundle_id: last.bundle_identifier.clone(),
                            udid: Some(udid.clone()),
                            pid: None,
                            detail: None,
                            left_open: None,
                        })
                    }),
            )
        }
        "macos" => {
            let exe = mac_executable(last)?;
            Some(stop_mac(ctx, &exe, &last.bundle_identifier).map(Rendered::data))
        }
        "device" => {
            // The record already holds everything `devicectl` needs, so a bare
            // `app stop` shouldn't demand an explicit --device.
            let id = last.destination_id.clone()?;
            let app_dir = last
                .app_name
                .clone()
                .or_else(|| last.executable_name.clone())?;
            Some(
                ctx.out
                    .step("Terminating app", || devicectl::terminate(&id, &app_dir))
                    .map(|()| {
                        Rendered::data(AppStageReport {
                            action: "terminated",
                            note: format!("Terminated {}", last.bundle_identifier),
                            bundle_id: last.bundle_identifier.clone(),
                            udid: None,
                            pid: None,
                            detail: None,
                            left_open: None,
                        })
                    }),
            )
        }
        _ => None,
    }
}

/// The recorded last launch for this project, when it is the app this
/// invocation names. The verbs that act on a running app read the record
/// before resolving a build target because it carries what the launch
/// started, including a product under a typed `-derivedDataPath` that a fresh
/// resolve of the same flags would look for in the default DerivedData. So
/// targeting flags keep the record when they agree with it and yield to a
/// full resolve when they name another scheme, configuration or destination
/// (see [`launch_matches`]). `stage` carries the mode flags of the verbs that
/// take them; the rest pass the default.
fn matching_last_launch(ctx: &Context, stage: &StageTargetArgs) -> Option<LastLaunchedApp> {
    let key = resolve::container(ctx).ok()?.key();
    let last = ctx.state.projects.get(&key)?.last_launched_app.clone()?;
    launch_matches(ctx, &key, &last, stage).then_some(last)
}

/// Whether every targeting flag this invocation was given agrees with the
/// recorded launch. An absent flag agrees with anything. A typed scheme,
/// configuration or raw `--destination` must equal the recorded one, so a
/// record written before those were kept never matches one. `--mac`,
/// `--device` and `--device-id` must name the record's kind, and `--on` must
/// resolve to its Mac, simulator or device: a UDID or `mac` is compared
/// directly, and any other reference is resolved against the live simulator
/// list the way the plan would resolve it.
fn launch_matches(
    ctx: &Context,
    key: &str,
    last: &LastLaunchedApp,
    stage: &StageTargetArgs,
) -> bool {
    let t = &ctx.targeting;
    let agrees =
        |typed: &Option<String>, recorded: &Option<String>| typed.is_none() || typed == recorded;
    if !agrees(&t.scheme, &last.scheme)
        || !agrees(&t.configuration, &last.configuration)
        || !agrees(&t.destination, &last.destination)
    {
        return false;
    }
    let kind = last.kind.as_str();
    if stage.mac && kind != "macos" {
        return false;
    }
    if (stage.device || stage.device_id.is_some()) && kind != "device" {
        return false;
    }
    if let Some(id) = &stage.device_id
        && !last
            .destination_id
            .as_deref()
            .is_some_and(|recorded| recorded.eq_ignore_ascii_case(id))
    {
        return false;
    }
    let Some(reference) = t.on.as_deref() else {
        return true;
    };
    if resolve::on_is_mac(ctx, key, reference) {
        return kind == "macos";
    }
    let recorded = match kind {
        "simulator" => last.simulator_udid.as_deref(),
        "device" => last.destination_id.as_deref(),
        _ => None,
    };
    let Some(recorded) = recorded else {
        return false;
    };
    if reference.eq_ignore_ascii_case(recorded) {
        return true;
    }
    let Ok(sims) = simctl::list() else {
        return false;
    };
    match resolve::resolve_on(ctx, key, reference, &sims) {
        Ok(resolve::OnTarget::Simulator { udid, .. } | resolve::OnTarget::Device { udid, .. }) => {
            udid.eq_ignore_ascii_case(recorded)
        }
        _ => false,
    }
}

/// The executable path inside a recorded macOS launch's `.app` bundle.
fn mac_executable(last: &LastLaunchedApp) -> Option<std::path::PathBuf> {
    let name = last.executable_name.as_deref()?;
    Some(
        std::path::PathBuf::from(&last.app_path)
            .join("Contents/MacOS")
            .join(name),
    )
}

/// `app logs` — its own entry point so the stream filters reach
/// [`stream_logs`]. Uses the recorded last launch when available, else the
/// resolved build target.
fn simple_logs(
    ctx: &mut Context,
    stage_target: &StageTargetArgs,
    filters: &LogFilterArgs,
) -> CommandResult {
    if !cfg!(target_os = "macos")
        && crate::cli::device_network::configured()
        && let Some(last) = matching_last_launch(ctx, stage_target)
        && last.kind == "device"
        && !filters.exits
        && let Some(id) = last.destination_id.as_deref()
    {
        let app = AppBundle {
            path: std::path::PathBuf::from(&last.app_path),
            bundle_id: last.bundle_identifier,
            executable: std::path::PathBuf::from(last.executable_name.unwrap_or_default()),
        };
        stream_network_device_logs(ctx, id, &app, filters)?;
        return Ok(Rendered::Streamed);
    }
    // The simulator fast path serves a recorded simulator launch that the
    // targeting flags, `--mac` and `--device` included, agree with.
    if let Some(last) = matching_last_launch(ctx, stage_target)
        && let Some((udid, app)) = recorded_sim(&last)
    {
        ctx.out.step("Booting simulator", || simctl::boot(&udid))?;
        if filters.exits {
            return exits_report(ctx, &exits::Source::Simulator(&udid), &app, None, filters);
        }
        stream_logs(ctx, &LogSource::Simulator(&udid), &app, filters)?;
        return Ok(Rendered::Streamed);
    }
    let opts = RunOpts {
        device: stage_target.device || stage_target.device_id.is_some(),
        device_id: stage_target.device_id.as_deref(),
        mac: stage_target.mac,
        no_logs: true,
        detach: false,
        hot: false,
        hot_explicit: false,
        hot_mode: Mode::Resolver,
        hot_selfcheck: None,
        keep_sandbox: false,
        hot_entitlements: None,
        launch: &LaunchArgs::default(),
        passthrough: &project_xcodebuild_args(ctx)?,
        uses: Uses::Nothing,
    };
    let plan = plan(ctx, &opts)?;
    let app = plan.app_bundle()?;
    match &plan.target {
        Target::Simulator(udid) => {
            // Boot first so the stream attaches instead of failing with
            // "device is not booted" when the simulator is shut down.
            ctx.out.step("Booting simulator", || simctl::boot(udid))?;
            if filters.exits {
                return exits_report(ctx, &exits::Source::Simulator(udid), &app, None, filters);
            }
            stream_logs(ctx, &LogSource::Simulator(udid), &app, filters)?;
        }
        Target::Mac if filters.exits => {
            let project = plan.resolved.container.key();
            return exits_report(ctx, &exits::Source::Mac, &app, Some(&project), filters);
        }
        // The host's own `log stream`, the same source `app run --mac` uses.
        Target::Mac => stream_logs(ctx, &LogSource::Mac, &app, filters)?,
        Target::Device(_) if filters.exits => {
            return Err(CliError::new(
                "app logs --exits isn't supported for a physical device; it reads launchd's \
                 exit records from a simulator's or this Mac's unified log",
            ));
        }
        Target::Device(id)
            if !cfg!(target_os = "macos") && crate::cli::device_network::configured() =>
        {
            stream_network_device_logs(ctx, id, &app, filters)?;
        }
        Target::Device(_) => {
            return Err(CliError::new(
                "app logs can't follow a physical device yet — a device's os_log needs \
                 pymobiledevice3 (as 'app run --device' uses); use 'app run --device' to \
                 follow it during a run",
            ));
        }
        Target::SpmRun(_) => {
            return Err(CliError::new(
                "a Swift package executable has no os_log stream; its output goes to the \
                 terminal during 'app run'",
            ));
        }
    }
    Ok(Rendered::Streamed)
}

/// `app debug` for a native macOS app: build, then hand the executable to
/// lldb and let *it* launch the process.
///
/// The simulator path has to launch first and attach, because `simctl` owns
/// the launch. Locally there is no such constraint, and lldb-launches is
/// strictly better: breakpoints can be set before `run`, and there is no
/// window where a suspended process is waiting for an attach that might fail.
fn debug_mac(ctx: &mut Context, plan: &RunPlan) -> CommandResult {
    let app = build_and_install(plan, &ctx.out)?;
    // lldb passes its own environment to the target (`target.inherit-env`
    // defaults on), so `--env` reaches the app without a settings dance.
    let env = plan.launch.env_pairs("")?;
    let exe = app.executable.display().to_string();
    let mut args: Vec<&str> = vec!["--", &exe];
    args.extend(plan.launch.args.iter().map(String::as_str));
    ctx.out.note(&format!(
        "starting lldb for {} — type 'run' to launch it, 'quit' to leave",
        app.bundle_id
    ));
    // Ctrl-C is lldb's break-into-the-debuggee gesture; the terminal delivers
    // it to the whole foreground group, and the CLI dying underneath would
    // orphan lldb against the shell prompt.
    crate::cli::signals::with_sigint_ignored(|| process::stream_env("lldb", &args, None, &env))
        .map(|()| Rendered::Streamed)
}

/// How lldb should reach the app: macOS lldb owns the launch (the executable
/// and its args go after `--`, started with `run`); the simulator path
/// attaches to an already-launched, suspended pid and `continue`s it.
enum LldbTarget<'a> {
    Mac { exe: &'a str, args: &'a [String] },
    AttachPid(u32),
}

impl LldbTarget<'_> {
    /// The lldb verb that starts/resumes the target: `run` when lldb owns the
    /// launch, `continue` when it attached to a suspended process.
    fn start_verb(&self) -> &'static str {
        match self {
            LldbTarget::Mac { .. } => "run",
            LldbTarget::AttachPid(_) => "continue",
        }
    }

    /// The leading `-p <pid>` for an attach, empty when lldb owns the launch.
    fn attach_flag(&self) -> Vec<String> {
        match self {
            LldbTarget::AttachPid(pid) => vec!["-p".to_string(), pid.to_string()],
            LldbTarget::Mac { .. } => Vec::new(),
        }
    }

    /// The trailing `-- <exe> <args…>` for a macOS launch, empty for an attach.
    fn launch_suffix(&self) -> Vec<String> {
        match self {
            LldbTarget::Mac { exe, args } => {
                let mut v = vec!["--".to_string(), (*exe).to_string()];
                v.extend(args.iter().cloned());
                v
            }
            LldbTarget::AttachPid(_) => Vec::new(),
        }
    }
}

/// Push an lldb one-line command (`-o <cmd>`) onto an argv.
fn push_one_line(args: &mut Vec<String>, cmd: &str) {
    args.push("-o".to_string());
    args.push(cmd.to_string());
}

/// Push an lldb on-crash command (`-k <cmd>`) onto an argv.
fn push_on_crash(args: &mut Vec<String>, cmd: &str) {
    args.push("-k".to_string());
    args.push(cmd.to_string());
}

/// Sentinels `app diagnose` prints (via `script print`) between the sections
/// of its lldb chain, so a captured transcript splits into clean pieces even
/// though lldb interleaves prompts and diagnostics. `-Q` suppresses lldb's
/// command echo so nothing but these markers and command output appears.
const SENTINEL_EXC: &str = "@@SWEETPAD_EXC@@";
const SENTINEL_REASON: &str = "@@SWEETPAD_REASON@@";
const SENTINEL_BT: &str = "@@SWEETPAD_BT@@";
const SENTINEL_END: &str = "@@SWEETPAD_END@@";

/// The `lldb -b` argv for `app diagnose`: break on `objc_exception_throw` (lldb
/// then stops with `stop reason = hit Objective-C exception`), start the app,
/// and dump the exception name/reason and a backtrace between the sentinels
/// before killing it. `$arg1` is `objc_exception_throw`'s first argument — the
/// `NSException` — valid only at that breakpoint, so the caller ignores those
/// fields for a plain signal crash or a clean exit.
///
/// Batch mode runs the `-o` chain only while the process stops normally. A
/// breakpoint (the Objective-C throw) is a normal stop, so the chain goes on
/// and dumps the exception. A crash (a Mach exception, a signal, a Swift
/// runtime failure) ends it after the start verb and runs the `-k` commands
/// instead, which dump the backtrace and kill the app. A clean exit also
/// carries the chain on, with no process to read, so each command that needs
/// one runs [`when_stopped`]: it is skipped, only the sentinels print, and
/// lldb exits 0 instead of stopping at a failed `po` with status 1.
fn diagnose_lldb_args(target: &LldbTarget) -> Vec<String> {
    let mut a = vec!["-b".to_string(), "-Q".to_string()];
    a.extend(target.attach_flag());
    push_one_line(&mut a, "breakpoint set -n objc_exception_throw");
    push_one_line(&mut a, target.start_verb());
    push_one_line(&mut a, &format!("script print('{SENTINEL_EXC}')"));
    push_one_line(&mut a, &when_stopped("po (id)[(id)$arg1 name]"));
    push_one_line(&mut a, &format!("script print('{SENTINEL_REASON}')"));
    push_one_line(&mut a, &when_stopped("po (id)[(id)$arg1 reason]"));
    let backtrace_and_kill = [
        (format!("script print('{SENTINEL_BT}')"), false),
        ("bt".to_string(), true),
        (format!("script print('{SENTINEL_END}')"), false),
        ("process kill".to_string(), true),
        ("quit".to_string(), false),
    ];
    for (cmd, needs_process) in &backtrace_and_kill {
        if *needs_process {
            push_one_line(&mut a, &when_stopped(cmd));
        } else {
            push_one_line(&mut a, cmd);
        }
    }
    // A crash leaves the process stopped, so the `-k` commands run as is.
    for (cmd, _) in &backtrace_and_kill {
        push_on_crash(&mut a, cmd);
    }
    a.extend(target.launch_suffix());
    a
}

/// An lldb command that runs `cmd` only while the process is stopped, and
/// does nothing (successfully) once it has exited. `lldb.process` is the
/// selected process, invalid when there is none, which also skips.
fn when_stopped(cmd: &str) -> String {
    debug_assert!(!cmd.contains(['"', '\\']), "{cmd}");
    format!(
        "script lldb.debugger.HandleCommand(\"{cmd}\") \
         if lldb.process.GetState() == lldb.eStateStopped else None"
    )
}

/// The `lldb -b` argv for `app debug --batch`: forward the user's `--cmd`
/// commands as `-o` (in order) and `--on-crash` commands as `-k`, verbatim.
fn batch_lldb_args(target: &LldbTarget, cmds: &[String], on_crash: &[String]) -> Vec<String> {
    let mut a = vec!["-b".to_string()];
    a.extend(target.attach_flag());
    for c in cmds {
        push_one_line(&mut a, c);
    }
    for c in on_crash {
        push_on_crash(&mut a, c);
    }
    a.extend(target.launch_suffix());
    a
}

/// What `app diagnose` extracts from an lldb transcript. `stop_reason` present
/// means the app stopped on an exception or a signal (not a clean exit); the
/// exception name/reason are set only for an Objective-C exception.
#[derive(Debug, Default, PartialEq, Eq)]
struct DiagnoseOutcome {
    /// The debuggee's pid, from lldb's own `Process <pid> launched|stopped|…`.
    pid: Option<u32>,
    stop_reason: Option<String>,
    /// The signal lldb stopped on (`signal SIGABRT`), or the one the Mach
    /// exception it stopped on turns into (see [`mach_fault`]).
    signal: Option<String>,
    /// A Mach exception stop, read into plain words.
    fault: Option<MachFault>,
    /// The message of a Swift runtime failure stop (see [`swift_failure`]).
    swift_failure: Option<String>,
    exit_status: Option<i32>,
    exception_name: Option<String>,
    exception_reason: Option<String>,
    backtrace: Vec<String>,
    /// Whether lldb's command chain printed its closing sentinel, which it
    /// does once the backtrace is dumped. lldb stops a `-b` chain at the
    /// first command that fails, so `false` with no timeout means it
    /// stopped partway.
    chain_complete: bool,
}

impl DiagnoseOutcome {
    fn stopped(&self) -> bool {
        self.stop_reason.is_some()
    }
}

/// Parse an `app diagnose` lldb transcript into an outcome. The first
/// `stop reason = …` is the real stop — the trailing `exited with status = 9
/// killed` from our own `process kill` carries none, so it never masquerades
/// as the result. `attached` says lldb attached to a process launched
/// suspended (the simulator path): attaching stops it with `signal SIGSTOP`
/// before the `continue`, and that stop is skipped. Section extraction is
/// best-effort; the raw transcript is always carried alongside for the cases
/// parsing can't cover.
fn parse_diagnose(transcript: &str, attached: bool) -> DiagnoseOutcome {
    // lldb's status lines start the line; the app's own log lines carry its
    // pid too, but inside a `Name[pid:tid]` prefix, never after `Process `.
    let pid = transcript.lines().find_map(|l| {
        let mut words = l.strip_prefix("Process ")?.split(' ');
        let pid = words.next()?.parse().ok()?;
        matches!(
            words.next()?,
            "launched:" | "stopped" | "exited" | "resuming"
        )
        .then_some(pid)
    });
    let mut stop_reasons = transcript.lines().filter_map(|l| {
        l.split_once("stop reason = ")
            .map(|(_, r)| r.trim().to_string())
    });
    let stop_reason = match stop_reasons.next() {
        Some(first) if attached && first == "signal SIGSTOP" => stop_reasons.next(),
        first => first,
    };
    let is_objc = stop_reason
        .as_deref()
        .is_some_and(|r| r.contains("Objective-C exception"));
    let fault = stop_reason.as_deref().and_then(mach_fault);
    let swift_failure = stop_reason
        .as_deref()
        .and_then(swift_failure)
        .map(str::to_string);
    let signal = stop_reason
        .as_deref()
        .and_then(|r| {
            r.strip_prefix("signal ")
                .map(|s| s.split_whitespace().next().unwrap_or(s).to_string())
        })
        .or_else(|| fault.as_ref().and_then(|f| f.signal).map(str::to_string))
        .or_else(|| swift_failure.as_ref().map(|_| "SIGTRAP".to_string()));
    // A clean exit only counts when nothing stopped us first.
    let exit_status = if stop_reason.is_none() {
        transcript
            .split("exited with status = ")
            .nth(1)
            .and_then(|rest| rest.split_whitespace().next())
            .and_then(|n| n.parse::<i32>().ok())
    } else {
        None
    };

    let section = |start: &str, end: &str| -> Option<String> {
        let s = transcript.find(start)? + start.len();
        let e = transcript[s..]
            .find(end)
            .map_or(transcript.len(), |i| s + i);
        Some(transcript[s..e].trim().to_string())
    };
    // A `po` on a non-exception stop (or after exit) prints an `error:` line;
    // drop those rather than surface them as a name/reason.
    let clean = |v: Option<String>| -> Option<String> {
        v.filter(|s| !s.is_empty() && !s.contains("error:"))
            .map(|s| s.trim_matches('"').to_string())
    };
    let (exception_name, exception_reason) = if is_objc {
        (
            clean(section(SENTINEL_EXC, SENTINEL_REASON)),
            clean(section(SENTINEL_REASON, SENTINEL_BT)),
        )
    } else {
        (None, None)
    };
    let backtrace = section(SENTINEL_BT, SENTINEL_END)
        .map(|bt| {
            bt.lines()
                .map(str::trim)
                .filter(|l| l.contains("frame #"))
                .map(String::from)
                .collect()
        })
        .unwrap_or_default();
    let chain_complete = transcript.lines().any(|l| l.trim() == SENTINEL_END);

    DiagnoseOutcome {
        pid,
        stop_reason,
        signal,
        fault,
        swift_failure,
        exit_status,
        exception_name,
        exception_reason,
        backtrace,
        chain_complete,
    }
}

/// A Mach exception lldb stopped on, read into the signal the kernel
/// delivers for it and a phrase for the verdict.
#[derive(Debug, PartialEq, Eq)]
struct MachFault {
    /// The exception's name, e.g. `EXC_BAD_ACCESS`.
    exception: String,
    /// What the kernel turns it into when nothing handles it, as XNU's
    /// `ux_exception` maps it: a bad access at an unmapped address (code 1,
    /// `KERN_INVALID_ADDRESS`, or an Intel general protection fault) is
    /// `SIGSEGV` and any other bad access `SIGBUS`; a trap instruction is
    /// `SIGTRAP`, an illegal instruction `SIGILL`, an arithmetic fault
    /// `SIGFPE`.
    signal: Option<&'static str>,
    /// What happened, in plain words.
    what: String,
}

/// Read an lldb stop reason that names a Mach exception, as lldb's
/// `StopInfoMachException` words it: `EXC_BAD_ACCESS (code=1, address=0x10)`,
/// `EXC_BREAKPOINT (code=1, subcode=0x100000538)`. A code lldb has a CPU name
/// for is printed as that name (`code=EXC_I386_GPFLT`). `None` for any other
/// stop, and for the exceptions with no settled signal or reading
/// (`EXC_GUARD`, `EXC_RESOURCE`, …), which keep their raw text.
fn mach_fault(reason: &str) -> Option<MachFault> {
    let (exception, rest) = reason.split_once(' ').unwrap_or((reason, ""));
    let fields: Vec<(&str, &str)> = rest
        .trim()
        .strip_prefix('(')
        .and_then(|r| r.split(')').next())
        .map(|inner| {
            inner
                .split(',')
                .filter_map(|kv| kv.trim().split_once('='))
                .collect()
        })
        .unwrap_or_default();
    let field = |name: &str| fields.iter().find(|(k, _)| *k == name).map(|(_, v)| *v);
    let (signal, what) = match exception {
        "EXC_BAD_ACCESS" => (
            field("code").map(|code| match code {
                "1" | "EXC_I386_GPFLT" => "SIGSEGV",
                _ => "SIGBUS",
            }),
            field("address").map_or_else(
                || "a bad memory access".to_string(),
                |address| format!("a bad memory access at {address}"),
            ),
        ),
        "EXC_BREAKPOINT" => (
            Some("SIGTRAP"),
            "a trap instruction, the way a failed Swift check or fatalError stops the app"
                .to_string(),
        ),
        "EXC_BAD_INSTRUCTION" => (Some("SIGILL"), "an illegal instruction".to_string()),
        "EXC_ARITHMETIC" => (
            Some("SIGFPE"),
            "an arithmetic error, such as an integer division by zero".to_string(),
        ),
        _ => return None,
    };
    Some(MachFault {
        exception: exception.to_string(),
        signal,
        what,
    })
}

/// The message of a stop lldb reports for a Swift runtime failure, which it
/// catches before the trap instruction that ends the app: `Fatal error:
/// <message>` where the runtime reports one (`fatalError`, a failed
/// `precondition`, a nil force-unwrap, an index out of range in a Debug
/// build), and `Swift runtime failure: <message>` where an optimized build
/// traps in place. Either way the app dies of `SIGTRAP` without a debugger.
fn swift_failure(reason: &str) -> Option<&str> {
    reason
        .strip_prefix("Fatal error: ")
        .or_else(|| reason.strip_prefix("Swift runtime failure: "))
}

/// A `--timeout <secs>` value as a `Duration`; `0` means unbounded.
fn batch_timeout(secs: u64) -> Duration {
    Duration::from_secs(secs)
}

/// Wait for `child`, giving up after `timeout` (zero = wait indefinitely).
/// Returns whether the wait timed out; the caller kills on `true`.
fn wait_with_timeout(child: &mut std::process::Child, timeout: Duration) -> bool {
    if timeout.is_zero() {
        let _ = child.wait();
        return false;
    }
    let start = Instant::now();
    loop {
        match child.try_wait() {
            // Exited, or a wait error we can't recover here — either way, done.
            Ok(Some(_)) | Err(_) => return false,
            Ok(None) => {}
        }
        if start.elapsed() >= timeout {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Kill the debuggee (its pids from `cleanup_pids`) and then lldb — the order
/// that lets lldb notice the inferior died and unwind its own batch cleanly.
fn kill_lldb_and_inferior(child: &mut std::process::Child, cleanup_pids: impl Fn() -> Vec<i32>) {
    for pid in cleanup_pids() {
        // Safety: SIGKILL to a pid we resolved from the app we launched.
        unsafe {
            libc::kill(pid, libc::SIGKILL);
        }
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// What a captured lldb run left: its transcript, whether it ran out its
/// timeout, and lldb's own exit code. The code is `None` when lldb was
/// killed, at the timeout or by a signal.
struct LldbCapture {
    transcript: String,
    timed_out: bool,
    status: Option<i32>,
}

/// Spawn `lldb <args>` with its output **captured** to a temp file, wait up to
/// `timeout`, and on expiry kill the inferior and lldb. Capturing to a file
/// (not a pipe) avoids a full-pipe deadlock when a chatty app blocks lldb
/// inside `run`.
fn run_lldb_captured(
    args: &[String],
    env: &[(String, String)],
    timeout: Duration,
    cleanup_pids: impl Fn() -> Vec<i32>,
) -> Result<LldbCapture, CliError> {
    let path = std::env::temp_dir().join(format!("sweetpad-diagnose-{}.log", std::process::id()));
    let file = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .read(true)
        .truncate(true)
        .open(&path)
        .map_err(|e| {
            CliError::new(format!(
                "failed to open diagnose log {}: {e}",
                path.display()
            ))
        })?;
    let err = file
        .try_clone()
        .map_err(|e| CliError::new(format!("failed to set up diagnose capture: {e}")))?;
    let mut child = std::process::Command::new("lldb")
        .args(args)
        .envs(env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .stdin(std::process::Stdio::null())
        .stdout(file)
        .stderr(err)
        .spawn()
        .map_err(|e| CliError::new(format!("failed to run 'lldb': {e}")))?;
    let slot = crate::cli::signals::register_child(child.id());
    let timed_out = wait_with_timeout(&mut child, timeout);
    let status = if timed_out {
        kill_lldb_and_inferior(&mut child, cleanup_pids);
        None
    } else {
        // Already reaped by the wait, so this returns its status at once.
        child.wait().ok().and_then(|s| s.code())
    };
    crate::cli::signals::unregister_child(slot);
    let transcript = std::fs::read_to_string(&path).unwrap_or_default();
    let _ = std::fs::remove_file(&path);
    Ok(LldbCapture {
        transcript,
        timed_out,
        status,
    })
}

/// Spawn `lldb <args>` with stdio inherited (output **streams** to the
/// terminal), enforcing `timeout`. Errors if the session had to be killed.
fn run_lldb_streamed(
    args: &[String],
    env: &[(String, String)],
    timeout: Duration,
    cleanup_pids: impl Fn() -> Vec<i32>,
) -> Result<(), CliError> {
    let mut child = std::process::Command::new("lldb")
        .args(args)
        .envs(env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .spawn()
        .map_err(|e| CliError::new(format!("failed to run 'lldb': {e}")))?;
    let slot = crate::cli::signals::register_child(child.id());
    let timed_out = wait_with_timeout(&mut child, timeout);
    if timed_out {
        kill_lldb_and_inferior(&mut child, cleanup_pids);
    }
    crate::cli::signals::unregister_child(slot);
    if timed_out {
        return Err(CliError::new(format!(
            "lldb --batch hit the {}s timeout and was killed; raise --timeout, or add 'quit' to \
             your --cmd chain",
            timeout.as_secs()
        )));
    }
    Ok(())
}

/// `app diagnose`: run the app under lldb, catch the first Objective-C
/// exception or crash, and report it structurally. Simulator and macOS only.
fn diagnose(
    ctx: &mut Context,
    stage_target: &StageTargetArgs,
    launch: &LaunchArgs,
    timeout_secs: u64,
    passthrough: &[String],
) -> CommandResult {
    let opts = lldb_run_opts(stage_target, launch, passthrough, "sweetpad app diagnose");
    let mut plan = plan(ctx, &opts)?;
    // lldb copies the app's log text onto its stderr in full.
    plan.private_logs = false;
    match &plan.target {
        Target::Mac => diagnose_mac(ctx, &plan, timeout_secs),
        Target::Simulator(udid) => {
            let udid = udid.clone();
            diagnose_sim(ctx, &plan, &udid, timeout_secs)
        }
        Target::Device(_) => Err(CliError::new(
            "app diagnose can't drive a physical device yet; diagnose on a simulator or macOS",
        )),
        Target::SpmRun(_) => Err(CliError::new(
            "app diagnose works on an app target; for a Swift package run \
             'lldb -b -o run -o bt -- <binary>'",
        )),
    }
}

/// `app diagnose` on macOS: lldb owns the launch, so breakpoints are armed
/// before the process exists.
fn diagnose_mac(ctx: &mut Context, plan: &RunPlan, timeout_secs: u64) -> CommandResult {
    let app = build_and_install(plan, &ctx.out)?;
    // lldb passes its own environment to the target, so `--env` reaches it.
    let env = plan.launch.env_pairs("")?;
    let exe = app.executable.display().to_string();
    let args = diagnose_lldb_args(&LldbTarget::Mac {
        exe: &exe,
        args: &plan.launch.args,
    });
    ctx.out.note(&format!(
        "running {} under lldb (timeout {timeout_secs}s) — catching the first exception or crash",
        app.bundle_id
    ));
    let executable = app.executable.clone();
    // lldb prints `Process <pid> launched` only once `run` returns, so a run
    // that times out still running names its pid only through the kill.
    let killed = std::cell::RefCell::new(Vec::new());
    let capture = run_lldb_captured(&args, &env, batch_timeout(timeout_secs), || {
        let pids = macwin::pids_for_executable(&executable).unwrap_or_default();
        killed.borrow_mut().clone_from(&pids);
        pids
    })?;
    let outcome = parse_diagnose(&capture.transcript, false);
    let pid = outcome.pid.or_else(|| {
        killed
            .borrow()
            .first()
            .and_then(|pid| u32::try_from(*pid).ok())
    });
    Ok(Rendered::data(DiagnoseReport {
        target: "macOS",
        bundle_id: app.bundle_id,
        pid,
        timed_out: capture.timed_out,
        timeout_secs,
        lldb_status: capture.status,
        outcome,
        transcript: capture.transcript,
    }))
}

/// `app diagnose` on a simulator: launch suspended, then attach lldb.
fn diagnose_sim(ctx: &mut Context, plan: &RunPlan, udid: &str, timeout_secs: u64) -> CommandResult {
    let (app, pid) = launch_suspended_on_sim(ctx, plan, udid)?;
    let args = diagnose_lldb_args(&LldbTarget::AttachPid(pid));
    ctx.out.note(&format!(
        "attaching lldb to {} (pid {pid}, timeout {timeout_secs}s) — catching the first \
         exception or crash",
        app.bundle_id
    ));
    let pid_i32 = i32::try_from(pid).unwrap_or(0);
    let capture = run_lldb_captured(&args, &[], batch_timeout(timeout_secs), || vec![pid_i32])?;
    Ok(Rendered::data(DiagnoseReport {
        target: "simulator",
        bundle_id: app.bundle_id,
        pid: Some(pid),
        timed_out: capture.timed_out,
        timeout_secs,
        lldb_status: capture.status,
        outcome: parse_diagnose(&capture.transcript, true),
        transcript: capture.transcript,
    }))
}

/// The `app diagnose` payload: the parsed outcome plus the full lldb
/// transcript. Human mode prints a one-line verdict and the backtrace; `--json`
/// carries every field, including the transcript, for an agent to act on.
struct DiagnoseReport {
    target: &'static str,
    bundle_id: String,
    pid: Option<u32>,
    timed_out: bool,
    timeout_secs: u64,
    /// lldb's own exit code (see [`LldbCapture`]).
    lldb_status: Option<i32>,
    outcome: DiagnoseOutcome,
    transcript: String,
}

impl DiagnoseReport {
    /// What the run came to, in one line without the bundle id: the human
    /// verdict, and `verdict` in JSON beside the raw fields it is read from.
    fn verdict(&self) -> String {
        if self.timed_out {
            return format!(
                "no exception or crash within {}s — the app was still running and has been \
                 killed",
                self.timeout_secs
            );
        }
        let outcome = &self.outcome;
        match (
            &outcome.exception_name,
            &outcome.signal,
            outcome.exit_status,
        ) {
            (Some(name), _, _) => {
                let reason = outcome.exception_reason.as_deref().unwrap_or("<no reason>");
                format!("caught Objective-C exception {name}: {reason}")
            }
            (None, Some(sig), _) => match (&outcome.fault, &outcome.swift_failure) {
                (Some(fault), _) => {
                    format!("crashed with {sig}: {} ({})", fault.what, fault.exception)
                }
                (None, Some(message)) => {
                    format!("crashed with {sig}: Swift fatal error \"{message}\"")
                }
                (None, None) => format!("crashed with {sig}"),
            },
            (None, None, Some(status)) => {
                format!("exited cleanly (status {status}) — no exception or crash observed")
            }
            _ => match (&outcome.fault, &outcome.stop_reason) {
                (Some(fault), _) => format!("crashed: {} ({})", fault.what, fault.exception),
                (None, Some(reason)) => reason.clone(),
                (None, None) => self
                    .stopped_partway()
                    .unwrap_or_else(|| "no stop observed".into()),
            },
        }
    }

    /// The verdict for an lldb that failed partway through its chain before
    /// the app stopped or exited, a failed attach say: its exit code and its
    /// first error line. `None` when the chain ran to its end or lldb exited
    /// 0.
    fn stopped_partway(&self) -> Option<String> {
        let status = self.lldb_status.filter(|s| *s != 0)?;
        if self.outcome.chain_complete {
            return None;
        }
        let error = self
            .transcript
            .lines()
            .find_map(|l| l.trim().strip_prefix("error: "));
        Some(match error {
            Some(error) => format!("lldb stopped partway with status {status}: {error}"),
            None => format!("lldb stopped partway with status {status}"),
        })
    }
}

impl Render for DiagnoseReport {
    fn human(&self, out: &Output) {
        out.note(&format!("{}: {}", self.bundle_id, self.verdict()));
        if self.timed_out {
            return;
        }
        if !self.outcome.backtrace.is_empty() {
            out.line("");
            for frame in &self.outcome.backtrace {
                out.line(frame);
            }
        }
    }

    fn json(&self) -> serde_json::Value {
        serde_json::json!({
            "bundleId": self.bundle_id,
            "target": self.target,
            "pid": self.pid,
            "timedOut": self.timed_out,
            "timeoutSecs": self.timeout_secs,
            "lldbStatus": self.lldb_status,
            "chainComplete": self.outcome.chain_complete,
            "stopped": self.outcome.stopped(),
            "stopReason": self.outcome.stop_reason,
            "signal": self.outcome.signal,
            "exitStatus": self.outcome.exit_status,
            "verdict": self.verdict(),
            "exception": self.outcome.exception_name.as_ref().map(|name| serde_json::json!({
                "name": name,
                "reason": self.outcome.exception_reason,
            })),
            "backtrace": self.outcome.backtrace,
            "transcript": self.transcript,
        })
    }
}

/// The command a hint tells the user to run next, quoted for the message:
/// `sweetpad <verb>`, the project and target flags this invocation resolved
/// its app with, then `rest`, which names the destination. A typed `--scheme`
/// is not remembered, so a hint that drops it can stop at "no scheme
/// specified". `--on`/`--destination` are left out because `rest` replaces
/// them.
pub(crate) fn follow_up(ctx: &Context, verb: &str, rest: &[&str]) -> String {
    let t = &ctx.targeting;
    hint_command(
        ctx,
        verb,
        &[
            ("--scheme", t.scheme.clone()),
            ("--configuration", t.configuration.clone()),
            ("--sdk", t.sdk.clone()),
        ],
        rest,
    )
}

/// A [`follow_up`] for a verb that reads the last run's result bundle back,
/// such as 'test attachments': it takes the project flags, which pick the
/// bundle, and refuses the target flags.
pub(crate) fn read_back_follow_up(ctx: &Context, verb: &str, rest: &[&str]) -> String {
    hint_command(ctx, verb, &[], rest)
}

/// `sweetpad <verb>` with the project flags this invocation was given, then
/// `target` for those that are set, then `rest`, quoted for a message.
fn hint_command(
    ctx: &Context,
    verb: &str,
    target: &[(&str, Option<String>)],
    rest: &[&str],
) -> String {
    let t = &ctx.targeting;
    let path = |p: &Option<std::path::PathBuf>| p.as_ref().map(|p| p.display().to_string());
    let mut words = vec!["sweetpad".to_string()];
    if let Some(dir) = path(&ctx.global.chdir) {
        words.extend(["-C".to_string(), hint_quote(&dir)]);
    }
    words.push(verb.to_string());
    let project = [
        ("--workspace", path(&t.workspace)),
        ("--project", path(&t.project)),
    ];
    for (flag, value) in project.iter().chain(target).cloned() {
        if let Some(value) = value {
            words.extend([flag.to_string(), hint_quote(&value)]);
        }
    }
    words.extend(rest.iter().map(|w| hint_quote(w)));
    format!("'{}'", words.join(" "))
}

/// Double-quote a word of a [`follow_up`] command when the shell would split
/// or expand it. The command sits in single quotes, so nesting those would
/// read as the end of it.
fn hint_quote(word: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "-_./=:,+@%".contains(c);
    if !word.is_empty() && word.chars().all(plain) {
        return word.to_string();
    }
    let mut quoted = String::from('"');
    for c in word.chars() {
        if matches!(c, '"' | '\\' | '$' | '`') {
            quoted.push('\\');
        }
        quoted.push(c);
    }
    quoted.push('"');
    quoted
}

/// Whether the invocation named its target explicitly (scheme, configuration,
/// destination, or `--on`), which a `--pid` that skips app resolution
/// refuses. Container flags don't count: they only say where to look.
fn explicit_targeting(ctx: &Context) -> bool {
    ctx.targeting.scheme.is_some()
        || ctx.targeting.configuration.is_some()
        || ctx.targeting.destination.is_some()
        || ctx.targeting.on.is_some()
}

/// A recorded launch's `(udid, bundle)`, when it targeted a simulator.
fn recorded_sim(last: &LastLaunchedApp) -> Option<(String, AppBundle)> {
    if last.kind != "simulator" {
        return None;
    }
    let udid = last.simulator_udid.clone()?;
    let app = AppBundle {
        path: std::path::PathBuf::from(&last.app_path),
        bundle_id: last.bundle_identifier.clone(),
        executable: std::path::PathBuf::from(last.executable_name.as_deref().unwrap_or_default()),
    };
    Some((udid, app))
}

/// The result of an `app install`/`launch`/`stop` stage: a status note in human
/// mode, or `{ action, bundleId, udid, pid, detail }` in the JSON envelope.
/// `udid` carries the simulator/device id; a macOS stage has none and reports
/// the process `pid` instead.
struct AppStageReport {
    action: &'static str,
    note: String,
    bundle_id: String,
    udid: Option<String>,
    pid: Option<i32>,
    detail: Option<String>,
    /// The simulator a launched app keeps for this checkout.
    left_open: Option<sim_hold::LeftOpen>,
}

impl Render for AppStageReport {
    fn human(&self, out: &Output) {
        out.note(&self.note);
        note_left_open(out, self.left_open.as_ref());
    }

    fn json(&self) -> serde_json::Value {
        with_left_open(
            serde_json::json!({
                "action": self.action,
                "bundleId": self.bundle_id,
                "udid": self.udid,
                "pid": self.pid,
                "detail": self.detail,
            }),
            self.left_open.as_ref(),
        )
    }
}

/// The `app screenshot` payload: where the PNG landed and what was captured
/// (`udid` for a simulator capture; `pid`/`windowId`/`windows` for a macOS
/// window).
struct ShotReport {
    path: String,
    /// What was captured, for the human note; not serialized.
    label: String,
    udid: Option<String>,
    pid: Option<i32>,
    window_id: Option<u32>,
    bundle_id: Option<String>,
    windows: Option<usize>,
}

impl Render for ShotReport {
    fn human(&self, out: &Output) {
        out.note(&format!(
            "saved screenshot of {} to {}",
            self.label, self.path
        ));
    }

    fn json(&self) -> serde_json::Value {
        serde_json::json!({
            "path": self.path,
            "udid": self.udid,
            "pid": self.pid,
            "windowId": self.window_id,
            "bundleId": self.bundle_id,
            "windows": self.windows,
        })
    }
}

/// A macOS app to capture: its live pids plus naming for the default file
/// and the report.
struct MacShot {
    pids: Vec<i32>,
    /// Display name — the executable name, or `pid N` — used for the note
    /// and (slugged) the default filename.
    name: String,
    bundle_id: Option<String>,
}

/// `app screenshot` — capture the running app to a PNG (CLI_DESIGN §9h): a
/// macOS app's window via the window server + `screencapture`, or the
/// simulator it launched on via `simctl io screenshot`. Resolution mirrors
/// `stop`: an explicit `--pid` wins, then the recorded last launch, then the
/// resolved build target — no build, ever.
fn screenshot(ctx: &mut Context, args: &ScreenshotArgs) -> CommandResult {
    if args.window == Some(0) {
        return Err(
            CliError::new("--window is 1-based (1 is the frontmost)").kind(ErrorKind::Usage)
        );
    }
    if let Some(pid) = args.pid {
        if explicit_targeting(ctx) {
            return Err(CliError::new(
                "--pid captures a process directly; scheme/destination flags don't apply",
            )
            .kind(ErrorKind::Usage));
        }
        // Positive pids only — 0/negative would address a process *group* in
        // the liveness probe below.
        if pid <= 0 {
            return Err(CliError::new("--pid takes a positive process id").kind(ErrorKind::Usage));
        }
        // ESRCH now beats "no on-screen window" after a 5s wait.
        if unsafe { libc::kill(pid, 0) } != 0
            && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH)
        {
            return Err(CliError::new(format!("no process with pid {pid}")));
        }
        return mac_screenshot(
            ctx,
            &MacShot {
                pids: vec![pid],
                name: format!("pid {pid}"),
                bundle_id: None,
            },
            args,
        );
    }

    // The recorded last launch serves the flags that agree with it, with no
    // scheme resolution and no prompting, exactly like `stop`.
    if let Some(last) = matching_last_launch(ctx, &StageTargetArgs::default()) {
        match last.kind.as_str() {
            "macos" => {
                if let Some(exe) = mac_executable(&last) {
                    let shot = mac_shot_for(ctx, &exe, &last.bundle_identifier)?;
                    return mac_screenshot(ctx, &shot, args);
                }
                // No executable recorded (an older state file) — fall through
                // to the resolver, which knows it.
            }
            "simulator" => {
                if let Some(udid) = last.simulator_udid.clone() {
                    return simulator_screenshot(ctx, &udid, args);
                }
            }
            "device" => {
                return Err(CliError::new(
                    "physical devices don't support screenshots (devicectl exposes no capture)",
                ));
            }
            _ => {}
        }
    }

    // Full resolution: the destination decides which capture path runs.
    let opts = RunOpts {
        device: false,
        device_id: None,
        mac: false,
        no_logs: true,
        detach: false,
        hot: false,
        hot_explicit: false,
        hot_mode: Mode::Resolver,
        hot_selfcheck: None,
        keep_sandbox: false,
        hot_entitlements: None,
        launch: &LaunchArgs::default(),
        passthrough: &project_xcodebuild_args(ctx)?,
        uses: Uses::Nothing,
    };
    let plan = plan(ctx, &opts)?;
    match &plan.target {
        Target::Mac => {
            let app = plan.app_bundle()?;
            let shot = mac_shot_for(ctx, &app.executable, &app.bundle_id)?;
            mac_screenshot(ctx, &shot, args)
        }
        Target::Simulator(udid) => simulator_screenshot(ctx, udid, args),
        Target::Device(_) => Err(CliError::new(
            "physical devices don't support screenshots (devicectl exposes no capture)",
        )),
        Target::SpmRun(_) => Err(CliError::new(
            "a Swift package executable has no app bundle to capture; use --pid for a \
             window it opened",
        )),
    }
}

/// Build the [`MacShot`] for an executable path, erroring when nothing runs.
fn mac_shot_for(ctx: &Context, executable: &Path, bundle_id: &str) -> Result<MacShot, CliError> {
    let pids = macwin::pids_for_executable(executable)?;
    if pids.is_empty() {
        return Err(CliError::new(format!(
            "{bundle_id} isn't running — launch it with {}",
            follow_up(ctx, "app run", &["--mac", "--no-logs"])
        )));
    }
    Ok(MacShot {
        pids,
        name: process_name_of(executable),
        bundle_id: Some(bundle_id.to_string()),
    })
}

/// The executable's file name, for notes and the default screenshot name.
fn process_name_of(executable: &Path) -> String {
    executable
        .file_name()
        .map_or_else(|| "app".to_string(), |n| n.to_string_lossy().into_owned())
}

/// Capture a macOS app's window: TCC preflight, a short grace poll for the
/// first window (a just-`open`ed app may not have mapped one yet), pick,
/// `screencapture`.
fn mac_screenshot(ctx: &Context, shot: &MacShot, args: &ScreenshotArgs) -> CommandResult {
    let (window, count) = wait_for_window(ctx, shot, args.window)?;
    let path = args
        .output_file
        .clone()
        .unwrap_or_else(|| super::simulator::default_screenshot_path(&shot.name));
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        let _ = std::fs::create_dir_all(parent);
    }
    macwin::capture_window(window.number, &path)?;
    if args.clipboard {
        super::simulator::copy_png_to_clipboard(&path)?;
        ctx.out.note("copied to the clipboard");
    }
    Ok(Rendered::data(ShotReport {
        path: path.display().to_string(),
        // In `--pid` mode the name *is* "pid N" — don't repeat it.
        label: if shot.bundle_id.is_some() {
            format!("{} (pid {})", shot.name, window.pid)
        } else {
            shot.name.clone()
        },
        udid: None,
        pid: Some(window.pid),
        window_id: Some(window.number),
        bundle_id: shot.bundle_id.clone(),
        windows: Some(count),
    }))
}

/// The `app sample` payload: the verdict on the main thread, anything else
/// the report showed, and where the full report is.
struct SampleReport {
    pid: i32,
    /// What was sampled, for the human note; not serialized.
    label: String,
    bundle_id: Option<String>,
    seconds: u64,
    report_path: String,
    analysis: sample::Analysis,
    /// The `app diagnose` command a swallowed exception points at, for the
    /// human flag line; not serialized.
    diagnose: String,
}

impl Render for SampleReport {
    fn human(&self, out: &Output) {
        let main = &self.analysis.main_thread;
        let of = |part: u64| format!("{part} of {} samples", main.samples);
        match main.state {
            _ if main.samples == 0 => {
                out.line("main thread: unclassified — the report has no call graph to read");
            }
            sample::State::Idle => {
                out.line(&format!(
                    "main thread: idle — waiting for events in its run loop ({})",
                    of(main.breakdown.run_loop)
                ));
                out.line(
                    "  not hung: if work stopped, look for a callback, completion handler or \
                     queue that never fired",
                );
            }
            sample::State::Blocked => {
                let (what, from, samples) = main.wait.as_ref().map_or(
                    ("a wait", String::new(), main.breakdown.waiting),
                    |w| {
                        let from = w
                            .caller
                            .as_ref()
                            .map_or(String::new(), |c| format!(" in {}", c.symbol));
                        (w.kind.describe(), from, w.samples)
                    },
                );
                out.line(&format!(
                    "main thread: blocked — waiting on {what}{from} ({})",
                    of(samples)
                ));
            }
            sample::State::Busy => {
                out.line(&format!(
                    "main thread: busy — running code ({})",
                    of(main.breakdown.running)
                ));
            }
            sample::State::Unclassified => {
                let pct = |part: u64| part * 100 / main.samples;
                let parts: Vec<String> = [
                    (main.breakdown.run_loop, "run-loop wait"),
                    (main.breakdown.waiting, "waiting"),
                    (main.breakdown.running, "running"),
                    (main.breakdown.syscall, "other system calls"),
                ]
                .into_iter()
                .filter(|(n, _)| *n > 0)
                .map(|(n, what)| format!("{}% {what}", pct(n)))
                .collect();
                out.line(&format!(
                    "main thread: unclassified — no state holds most of its {} samples ({})",
                    main.samples,
                    parts.join(", ")
                ));
            }
        }
        // The frames say where the time went; for idle and blocked the verdict
        // line already says it.
        if matches!(
            main.state,
            sample::State::Busy | sample::State::Unclassified
        ) {
            for top in main.top_frames.iter().take(3) {
                out.line(&format!(
                    "  {:>6}  {}  ({})",
                    top.samples, top.frame.symbol, top.frame.image
                ));
            }
        }
        for flag in &self.analysis.flags {
            match flag {
                sample::Flag::SwallowedException { thread } => out.line(&format!(
                    "flag: AppKit swallowed an Objective-C exception and kept running \
                     (thread '{thread}'); {} stops at the throw",
                    self.diagnose
                )),
            }
        }
        out.note(&format!(
            "saved the full sample of {} to {}",
            self.label, self.report_path
        ));
    }

    fn json(&self) -> serde_json::Value {
        let main = &self.analysis.main_thread;
        let frame = |f: &sample::Frame| serde_json::json!({"symbol": f.symbol, "image": f.image});
        let mut main_thread = serde_json::json!({
            "state": main.state.as_str(),
            "samples": main.samples,
            "breakdown": {
                "runLoop": main.breakdown.run_loop,
                "waiting": main.breakdown.waiting,
                "running": main.breakdown.running,
                "syscall": main.breakdown.syscall,
            },
            "topFrames": main.top_frames.iter().map(|t| serde_json::json!({
                "symbol": t.frame.symbol,
                "image": t.frame.image,
                "samples": t.samples,
            })).collect::<Vec<_>>(),
        });
        if let Some(wait) = &main.wait {
            main_thread["wait"] = serde_json::json!({
                "kind": wait.kind.as_str(),
                "symbol": wait.symbol,
                "caller": wait.caller.as_ref().map(frame),
                "samples": wait.samples,
            });
        }
        let flags: Vec<serde_json::Value> = self
            .analysis
            .flags
            .iter()
            .map(|flag| match flag {
                sample::Flag::SwallowedException { thread } => serde_json::json!({
                    "kind": "swallowedException",
                    "thread": thread,
                }),
            })
            .collect();
        serde_json::json!({
            "pid": self.pid,
            "bundleId": self.bundle_id,
            "seconds": self.seconds,
            "reportPath": self.report_path,
            "mainThread": main_thread,
            "flags": flags,
        })
    }
}

/// `app sample` — sample the running app and read its main thread back as a
/// verdict (CLI_DESIGN §9r). Resolution is `screenshot`'s: an explicit
/// `--pid`, then the recorded last launch, then the resolved build target —
/// never a build. A simulator app is a process on this Mac, so it samples like
/// a macOS one; a physical device's processes are out of reach.
fn sample(ctx: &mut Context, args: &SampleArgs) -> CommandResult {
    if let Some(pid) = args.pid {
        if explicit_targeting(ctx) {
            return Err(CliError::new(
                "--pid samples a process directly; scheme/destination flags don't apply",
            )
            .kind(ErrorKind::Usage));
        }
        if pid <= 0 {
            return Err(CliError::new("--pid takes a positive process id").kind(ErrorKind::Usage));
        }
        if unsafe { libc::kill(pid, 0) } != 0
            && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH)
        {
            return Err(CliError::new(format!("no process with pid {pid}")));
        }
        return sample_pid(ctx, pid, &format!("pid {pid}"), None, &[], args);
    }

    if let Some(last) = matching_last_launch(ctx, &StageTargetArgs::default()) {
        match last.kind.as_str() {
            "macos" => {
                if let Some(exe) = mac_executable(&last) {
                    let shot = mac_shot_for(ctx, &exe, &last.bundle_identifier)?;
                    return sample_shot(ctx, &shot, &["--mac"], args);
                }
            }
            "simulator" => {
                if let (Some(udid), Some(exe)) = (&last.simulator_udid, &last.executable_name) {
                    let shot = sim_shot_for(ctx, udid, &last.bundle_identifier, exe)?;
                    return sample_shot(ctx, &shot, &["--on", udid], args);
                }
            }
            "device" => return Err(sample_not_local()),
            _ => {}
        }
    }

    let opts = RunOpts {
        device: false,
        device_id: None,
        mac: false,
        no_logs: true,
        detach: false,
        hot: false,
        hot_explicit: false,
        hot_mode: Mode::Resolver,
        hot_selfcheck: None,
        keep_sandbox: false,
        hot_entitlements: None,
        launch: &LaunchArgs::default(),
        passthrough: &project_xcodebuild_args(ctx)?,
        uses: Uses::Nothing,
    };
    let plan = plan(ctx, &opts)?;
    match &plan.target {
        Target::Mac => {
            let app = plan.app_bundle()?;
            let shot = mac_shot_for(ctx, &app.executable, &app.bundle_id)?;
            sample_shot(ctx, &shot, &["--mac"], args)
        }
        Target::Simulator(udid) => {
            let app = plan.app_bundle()?;
            let shot = sim_shot_for(ctx, udid, &app.bundle_id, &process_name_of(&app.executable))?;
            sample_shot(ctx, &shot, &["--on", udid], args)
        }
        Target::Device(_) => Err(sample_not_local()),
        Target::SpmRun(_) => Err(CliError::new(
            "a Swift package executable has no app bundle to find; use --pid for the process \
             it started",
        )),
    }
}

/// A simulator app's host process: the simulator runs it on this Mac, out of
/// the installed bundle, so its executable path finds its pid the way a macOS
/// app's does.
fn sim_shot_for(
    ctx: &Context,
    udid: &str,
    bundle_id: &str,
    executable: &str,
) -> Result<MacShot, CliError> {
    let bundle = simctl::app_container(udid, bundle_id, "app")
        .map_err(|e| e.context(format!("finding {bundle_id} on the simulator")))?
        .ok_or_else(|| {
            CliError::new(format!(
                "{bundle_id} isn't installed on the simulator; install it with {}",
                follow_up(ctx, "app install", &["--on", udid])
            ))
        })?;
    let pids = macwin::pids_for_executable(&Path::new(bundle.trim()).join(executable))?;
    if pids.is_empty() {
        return Err(CliError::new(format!(
            "{bundle_id} isn't running on the simulator; start it with {}",
            follow_up(ctx, "app launch", &["--on", udid])
        )));
    }
    Ok(MacShot {
        pids,
        name: executable.to_string(),
        bundle_id: Some(bundle_id.to_string()),
    })
}

/// `destination` names where the app runs, as `--mac` or `--on <udid>`, for
/// the report's pointer at `app diagnose`.
fn sample_shot(
    ctx: &Context,
    shot: &MacShot,
    destination: &[&str],
    args: &SampleArgs,
) -> CommandResult {
    let pid = one_pid(shot)?;
    let label = format!("{} (pid {pid})", shot.name);
    sample_pid(ctx, pid, &label, shot.bundle_id.clone(), destination, args)
}

fn sample_pid(
    ctx: &Context,
    pid: i32,
    label: &str,
    bundle_id: Option<String>,
    destination: &[&str],
    args: &SampleArgs,
) -> CommandResult {
    let path = args.output_file.clone().unwrap_or_else(|| {
        let name = label.split(" (pid").next().unwrap_or(label);
        default_sample_path(name)
    });
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        let _ = std::fs::create_dir_all(parent);
    }
    let text = ctx
        .out
        .step(&format!("Sampling {label} for {}s", args.seconds), || {
            sample::capture(pid, args.seconds, &path)
        })?;
    Ok(Rendered::data(SampleReport {
        pid,
        label: label.to_string(),
        bundle_id,
        seconds: args.seconds,
        report_path: path.display().to_string(),
        analysis: sample::analyze(&sample::parse(&text)),
        diagnose: follow_up(ctx, "app diagnose", destination),
    }))
}

/// `<state>/sweetpad/samples/<app>-<epoch-millis>.txt`. Unlike a screenshot,
/// a report is evidence to read back rather than a file to keep beside the
/// project, so it stays out of the working directory.
fn default_sample_path(name: &str) -> std::path::PathBuf {
    let file = super::simulator::timestamped_file_name(name, "txt");
    sweetpad_core::paths::sweetpad_state_dir().map_or_else(
        || std::env::temp_dir().join(&file),
        |dir| dir.join("samples").join(&file),
    )
}

/// Why a physical device's app can't be sampled.
fn sample_not_local() -> CliError {
    CliError::new(
        "'app sample' needs a process on this Mac: a macOS app, or an app in a simulator. \
         An app on a physical device runs on the device, where 'sample' can't reach it",
    )
}

/// The window-poll + permission half of [`mac_screenshot`], shared with the
/// session's `s` key. Fails fast on a missing Screen Recording permission —
/// without it `screencapture` silently produces the wallpaper — requesting
/// the one-time OS prompt only on an interactive terminal.
fn wait_for_window(
    ctx: &Context,
    shot: &MacShot,
    index: Option<usize>,
) -> Result<(macwin::WindowInfo, usize), CliError> {
    if !macwin::has_screen_capture_access() {
        if ctx.out.is_interactive() {
            macwin::request_screen_capture_access();
        }
        return Err(macwin::permission_error());
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let windows = macwin::list_windows()?;
        match macwin::pick_window(&windows, &shot.pids, index) {
            Ok(picked) => return Ok(picked),
            Err(reason) => {
                if Instant::now() >= deadline {
                    return Err(CliError::new(format!("{}: {reason}", shot.name)));
                }
                std::thread::sleep(Duration::from_millis(250));
            }
        }
    }
}

/// The simulator side of `app screenshot`: the same `simctl io screenshot`
/// capture `simulator screenshot` does, reached from the app's own verb so
/// one command serves the loop on either destination.
fn simulator_screenshot(ctx: &Context, udid: &str, args: &ScreenshotArgs) -> CommandResult {
    // simctl captures the whole device screen; there is no window to pick.
    // Accepting the flag and ignoring it would silently not do what was asked.
    if args.window.is_some() {
        return Err(CliError::new(
            "--window applies to a macOS app's windows; a simulator capture is the whole \
             device screen",
        ));
    }
    let name = sim_name(udid).unwrap_or_else(|| "simulator".to_string());
    let path = args
        .output_file
        .clone()
        .unwrap_or_else(|| super::simulator::default_screenshot_path(&name));
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        let _ = std::fs::create_dir_all(parent);
    }
    simctl::screenshot(udid, &path.display().to_string())?;
    if args.clipboard {
        super::simulator::copy_png_to_clipboard(&path)?;
        ctx.out.note("copied to the clipboard");
    }
    Ok(Rendered::data(ShotReport {
        path: path.display().to_string(),
        label: name,
        udid: Some(udid.to_string()),
        pid: None,
        window_id: None,
        bundle_id: None,
        windows: None,
    }))
}

/// `app container` — where the app's files live on this Mac (CLI_DESIGN
/// §9o). Resolution mirrors `stop`: the recorded last launch unless a flag
/// names another target, else the resolved build target — no build, ever.
fn container(ctx: &mut Context, stage: &StageTargetArgs, kind: ContainerKind) -> CommandResult {
    // The recorded launch serves the targeting flags, `--mac` and `--device`
    // included, that agree with it.
    if let Some(last) = matching_last_launch(ctx, stage) {
        match last.kind.as_str() {
            "simulator" => {
                if let Some(udid) = &last.simulator_udid {
                    return simulator_container(ctx, udid, &last.bundle_identifier, kind);
                }
            }
            "macos" => {
                return mac_container(
                    ctx,
                    Path::new(&last.app_path),
                    &last.bundle_identifier,
                    "platform=macOS",
                    kind,
                );
            }
            "device" => {
                return Err(device_container_error(
                    last.destination_id.as_deref(),
                    &last.bundle_identifier,
                ));
            }
            _ => {}
        }
    }

    let opts = RunOpts {
        device: stage.device || stage.device_id.is_some(),
        device_id: stage.device_id.as_deref(),
        mac: stage.mac,
        no_logs: true,
        detach: false,
        hot: false,
        hot_explicit: false,
        hot_mode: Mode::Resolver,
        hot_selfcheck: None,
        keep_sandbox: false,
        hot_entitlements: None,
        launch: &LaunchArgs::default(),
        passthrough: &project_xcodebuild_args(ctx)?,
        uses: Uses::Nothing,
    };
    let plan = plan(ctx, &opts)?;
    match &plan.target {
        Target::Simulator(udid) => {
            let app = plan.app_bundle()?;
            simulator_container(ctx, udid, &app.bundle_id, kind)
        }
        Target::Mac => {
            let app = plan.app_bundle()?;
            mac_container(ctx, &app.path, &app.bundle_id, &plan.destination, kind)
        }
        Target::Device(id) => {
            let app = plan.app_bundle()?;
            Err(device_container_error(Some(id), &app.bundle_id))
        }
        Target::SpmRun(_) => Err(CliError::new(
            "a Swift package executable has no app bundle, so it has no container",
        )),
    }
}

/// The simulator side of `app container`: `simctl get_app_container`, after
/// booting the simulator, since a shut-down one can't answer the lookup.
fn simulator_container(
    ctx: &Context,
    udid: &str,
    bundle_id: &str,
    kind: ContainerKind,
) -> CommandResult {
    let sims = simctl::list()?;
    let sim = simctl::find(&sims, udid).ok_or_else(|| {
        CliError::new(format!("no simulator matching {udid:?}")).kind(ErrorKind::TargetResolution)
    })?;
    if !sim.is_booted() {
        ctx.out
            .step("Booting simulator", || simctl::boot(&sim.udid))?;
    }
    let raw = simctl::app_container(&sim.udid, bundle_id, kind.as_str())?.ok_or_else(|| {
        CliError::new(format!(
            "{bundle_id} isn't installed on {}; install it there with {}",
            sim.label(),
            follow_up(ctx, "app install", &["--on", &sim.udid])
        ))
    })?;
    let found = match kind {
        ContainerKind::Groups => ContainerPaths::Groups(simctl::parse_app_groups(&raw)),
        ContainerKind::Data | ContainerKind::App => ContainerPaths::One(raw.trim().to_string()),
    };
    Ok(Rendered::data(ContainerReport {
        kind,
        bundle_id: bundle_id.to_string(),
        destination: sim.destination(),
        found,
    }))
}

/// The macOS side of `app container`. The `.app` is the product sweetpad
/// launches; the data and App Group containers are whatever its signed
/// entitlements grant. Those are read from the product rather than inferred
/// from `~/Library/Containers`, which appears only after a first launch and
/// stays behind when the sandbox is turned off.
fn mac_container(
    ctx: &Context,
    app: &Path,
    bundle_id: &str,
    destination: &str,
    kind: ContainerKind,
) -> CommandResult {
    if !app.exists() {
        return Err(CliError::new(format!(
            "{} isn't built yet; build it with {}",
            app.display(),
            follow_up(ctx, "build", &["--on", "mac"])
        )));
    }
    let home = || {
        sweetpad_core::paths::home_dir()
            .ok_or_else(|| CliError::new("$HOME is not set; cannot locate the app's container"))
    };
    let found = match kind {
        ContainerKind::App => ContainerPaths::One(app.display().to_string()),
        ContainerKind::Data => {
            let path = mac_data_container(&home()?, bundle_id, &signed_entitlements(app))?;
            if !path.exists() {
                ctx.out.note(&format!(
                    "{} doesn't exist yet; macOS creates it the first time the app launches",
                    path.display()
                ));
            }
            ContainerPaths::One(path.display().to_string())
        }
        ContainerKind::Groups => {
            ContainerPaths::Groups(mac_group_containers(&home()?, &signed_entitlements(app)))
        }
    };
    Ok(Rendered::data(ContainerReport {
        kind,
        bundle_id: bundle_id.to_string(),
        destination: destination.to_string(),
        found,
    }))
}

/// What `app container` and [`private_logs`] read from a macOS product's signed
/// entitlements.
#[derive(Debug, Default, PartialEq, Eq)]
struct MacEntitlements {
    /// `com.apple.security.app-sandbox` is `<true/>`.
    sandboxed: bool,
    /// `com.apple.security.application-groups`, in declared order.
    groups: Vec<String>,
    /// `com.apple.security.get-task-allow` is `<true/>`: a development build
    /// a debugger may attach to.
    debuggable: bool,
}

/// The entitlements `codesign` reports for a signed product. An unsigned
/// bundle has none, which reads correctly as "not sandboxed": the sandbox
/// can't be granted without a signature.
fn signed_entitlements(app: &Path) -> MacEntitlements {
    let xml = std::process::Command::new("codesign")
        .args(["-d", "--entitlements", "-", "--xml"])
        .arg(app)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    parse_entitlements(&xml)
}

/// Read [`MacEntitlements`] from the XML plist `codesign --xml` prints: a
/// `<dict>` of `<key>` elements, each followed by its value. Anything that
/// doesn't parse grants nothing.
fn parse_entitlements(xml: &str) -> MacEntitlements {
    let mut found = MacEntitlements::default();
    let Ok(root) = sweetpad_lib::xcscheme::parse(xml) else {
        return found;
    };
    let Some(dict) = root.child("dict") else {
        return found;
    };
    let mut entries = dict.children.iter();
    while let Some(key) = entries.next() {
        if key.name != "key" {
            continue;
        }
        let Some(value) = entries.next() else {
            break;
        };
        match key.text.as_str() {
            "com.apple.security.app-sandbox" => found.sandboxed = value.name == "true",
            "com.apple.security.get-task-allow" => found.debuggable = value.name == "true",
            "com.apple.security.application-groups" => {
                found.groups = value
                    .children_named("string")
                    .map(|s| s.text.clone())
                    .collect();
            }
            _ => {}
        }
    }
    found
}

/// A sandboxed macOS app's data container, `~/Library/Containers/<bundle
/// id>/Data`. An app without the sandbox has none, since it reads and writes
/// the home directory directly, so that is an error rather than a guess at
/// Application Support.
fn mac_data_container(
    home: &Path,
    bundle_id: &str,
    entitlements: &MacEntitlements,
) -> Result<std::path::PathBuf, CliError> {
    if !entitlements.sandboxed {
        return Err(CliError::new(format!(
            "{bundle_id} isn't sandboxed (its signed entitlements don't grant \
             com.apple.security.app-sandbox), so it has no container"
        )));
    }
    Ok(home.join("Library/Containers").join(bundle_id).join("Data"))
}

/// A macOS app's App Group containers, `~/Library/Group Containers/<id>` for
/// each group it is entitled to. Groups don't need the sandbox, so this reads
/// the entitlement whether or not the app is sandboxed.
fn mac_group_containers(home: &Path, entitlements: &MacEntitlements) -> Vec<(String, String)> {
    entitlements
        .groups
        .iter()
        .map(|id| {
            let path = home.join("Library/Group Containers").join(id);
            (id.clone(), path.display().to_string())
        })
        .collect()
}

/// `app container` on a physical device: its containers live on the device,
/// not on this Mac, so there is no path to print. devicectl copies files in
/// and out of them.
fn device_container_error(device: Option<&str>, bundle_id: &str) -> CliError {
    let device = device.unwrap_or("<udid>");
    CliError::new(format!(
        "a physical device's containers aren't on this Mac, so there's no path to print; \
         copy files with 'xcrun devicectl device copy to' or 'copy from', passing \
         '--device {device} --domain-type appDataContainer --domain-identifier {bundle_id}'"
    ))
}

/// What `app container` found: one path, or every App Group as `(id, path)`.
enum ContainerPaths {
    One(String),
    Groups(Vec<(String, String)>),
}

/// The `app container` payload. Human mode prints only the path, so
/// `$(sweetpad app container)` captures exactly it, or one `id  path` line
/// per App Group. JSON is `{path, kind, bundleId, destination}`, with
/// `groups: [{id, path}]` in place of `path` for `--kind groups`.
struct ContainerReport {
    kind: ContainerKind,
    bundle_id: String,
    /// The `-destination` specifier of the simulator or Mac it belongs to.
    destination: String,
    found: ContainerPaths,
}

impl Render for ContainerReport {
    fn human(&self, out: &Output) {
        match &self.found {
            ContainerPaths::One(path) => out.line(path),
            ContainerPaths::Groups(groups) if groups.is_empty() => {
                out.note(&format!("{} has no App Group containers", self.bundle_id));
            }
            ContainerPaths::Groups(groups) => {
                let width = groups.iter().map(|(id, _)| id.len()).max().unwrap_or(0);
                for (id, path) in groups {
                    out.line(&format!("{id:<width$}  {path}"));
                }
            }
        }
    }

    fn json(&self) -> serde_json::Value {
        let mut data = serde_json::json!({
            "kind": self.kind.as_str(),
            "bundleId": self.bundle_id,
            "destination": self.destination,
        });
        match &self.found {
            ContainerPaths::One(path) => data["path"] = path.as_str().into(),
            ContainerPaths::Groups(groups) => {
                data["groups"] = groups
                    .iter()
                    .map(|(id, path)| serde_json::json!({ "id": id, "path": path }))
                    .collect();
            }
        }
        data
    }
}

/// The `app ui tree` payload: the app that was inspected and its element
/// tree.
struct UiTreeReport {
    app: String,
    pid: i32,
    root: ax::Node,
}

impl Render for UiTreeReport {
    fn human(&self, out: &Output) {
        for line in ax::outline(&self.root) {
            out.line(&line);
        }
        // A `--pid` run names the app "pid N" already; don't say it twice.
        let where_ = if self.app == format!("pid {}", self.pid) {
            self.app.clone()
        } else {
            format!("{} (pid {})", self.app, self.pid)
        };
        out.note(&format!("{} elements in {where_}", self.root.count()));
    }

    fn json(&self) -> serde_json::Value {
        serde_json::json!({
            "app": self.app,
            "pid": self.pid,
            "elements": self.root.count(),
            "tree": ax::to_json(&self.root),
        })
    }
}

/// The `app ui click` / `app ui type` payload: what was acted on, and how.
struct UiActReport {
    app: String,
    pid: i32,
    /// `click` or `type` — the verb, for the note and the JSON.
    verb: &'static str,
    element: String,
    path: Vec<usize>,
    /// The text written, for `type` only.
    text: Option<String>,
}

impl Render for UiActReport {
    fn human(&self, out: &Output) {
        match &self.text {
            Some(text) => out.note(&format!("set {} to {text:?} in {}", self.element, self.app)),
            None => out.note(&format!("clicked {} in {}", self.element, self.app)),
        }
    }

    fn json(&self) -> serde_json::Value {
        serde_json::json!({
            "app": self.app,
            "pid": self.pid,
            "action": self.verb,
            "element": self.element,
            "path": self.path,
            "text": self.text,
        })
    }
}

/// `app ui` — inspect or drive a running macOS app (CLI_DESIGN §9i). A bare
/// `app ui` reads as `app ui tree`, the one verb that only observes.
fn ui(ctx: &mut Context, action: Option<&UiAction>) -> CommandResult {
    let Some(action) = action else {
        ctx.targeting = crate::cli::Targeting::from_env();
        return ui_tree(ctx, None, 20);
    };
    match action {
        UiAction::Tree(args) => {
            ctx.targeting = args.app.target.clone().into();
            ui_tree(ctx, args.app.pid, args.depth)
        }
        UiAction::Click(args) => {
            ctx.targeting = args.app.target.clone().into();
            ui_act(ctx, &args.app, &args.query, None)
        }
        UiAction::Type(args) => {
            ctx.targeting = args.app.target.clone().into();
            ui_act(ctx, &args.app, &args.query, Some(&args.text))
        }
    }
}

/// `app ui tree` — snapshot and print the whole exposed hierarchy.
fn ui_tree(ctx: &mut Context, pid: Option<i32>, depth: usize) -> CommandResult {
    let shot = resolve_ui_app(ctx, pid)?;
    let pid = ui_preflight(ctx, &shot)?;
    let root = ax::snapshot(pid, depth)?;
    Ok(Rendered::data(UiTreeReport {
        app: shot.name,
        pid,
        root,
    }))
}

/// The shared body of `app ui click` and `app ui type`: resolve the app,
/// snapshot it, match one element, act. `text` decides which.
fn ui_act(
    ctx: &mut Context,
    app: &UiAppArgs,
    query: &UiQueryArgs,
    text: Option<&str>,
) -> CommandResult {
    let query = ax::Query {
        label: query.label.clone(),
        role: query.role.clone(),
        nth: query.nth,
    };
    let tree = ui_tree_command(ctx, app.pid);
    // An empty query would match the application element itself and press
    // something arbitrary; make the caller say what they meant.
    if query.is_empty() {
        return Err(CliError::new(format!(
            "name the element with --label, or --role for a lone control; {tree} shows what \
             the app exposes"
        ))
        .kind(ErrorKind::Usage));
    }
    if query.nth == Some(0) {
        return Err(CliError::new("--nth is 1-based (1 is the first)").kind(ErrorKind::Usage));
    }
    let shot = resolve_ui_app(ctx, app.pid)?;
    let pid = ui_preflight(ctx, &shot)?;
    let root = ax::snapshot(pid, usize::MAX)?;
    let target = ax::find(&root, &query, &tree).map_err(CliError::new)?;

    match text {
        Some(text) => ax::act(pid, target, &ax::Act::SetValue(text), &tree)?,
        None => ax::act(pid, target, &ax::Act::Perform("AXPress"), &tree)?,
    }
    Ok(Rendered::data(UiActReport {
        app: shot.name,
        pid,
        verb: if text.is_some() { "type" } else { "click" },
        element: target.describe(),
        path: target.path.clone(),
        text: text.map(str::to_string),
    }))
}

/// The `app ui tree` a `ui click`/`ui type` error sends the caller to, quoted
/// and spelled with the flags that found this app: its `--pid`, else the
/// destination it was named by, which [`follow_up`] leaves to `rest`.
fn ui_tree_command(ctx: &Context, pid: Option<i32>) -> String {
    let pid = pid.map(|p| p.to_string());
    let t = &ctx.targeting;
    let rest: Vec<&str> = match (&pid, &t.on, &t.destination) {
        (Some(pid), _, _) => vec!["--pid", pid],
        (None, Some(on), _) => vec!["--on", on],
        (None, None, Some(destination)) => vec!["--destination", destination],
        (None, None, None) => Vec::new(),
    };
    follow_up(ctx, "app ui tree", &rest)
}

/// Check the Accessibility grant and settle on one pid to drive.
///
/// An app with several live processes is ambiguous in a way a screenshot's
/// frontmost-window rule isn't — there is no "frontmost" element tree — so
/// this refuses rather than picking.
fn ui_preflight(ctx: &Context, shot: &MacShot) -> Result<i32, CliError> {
    if !ax::has_accessibility_access() {
        if ctx.out.is_interactive() {
            ax::request_accessibility_access();
        }
        return Err(ax::permission_error());
    }
    one_pid(shot)
}

/// The app's one live process, refusing to pick among several: `ui` has no
/// frontmost element tree to prefer, and `sample` no frontmost main thread.
fn one_pid(shot: &MacShot) -> Result<i32, CliError> {
    match shot.pids.as_slice() {
        [pid] => Ok(*pid),
        [] => Err(CliError::new(format!("{} isn't running", shot.name))),
        many => Err(CliError::new(format!(
            "{} has {} running processes ({}); pass --pid to say which",
            shot.name,
            many.len(),
            many.iter()
                .map(i32::to_string)
                .collect::<Vec<_>>()
                .join(", "),
        ))),
    }
}

/// Resolve which macOS app `app ui` drives, mirroring `screenshot`'s order:
/// an explicit `--pid` wins, then the recorded last launch, then the resolved
/// build target. Never builds.
fn resolve_ui_app(ctx: &mut Context, pid: Option<i32>) -> Result<MacShot, CliError> {
    if let Some(pid) = pid {
        if explicit_targeting(ctx) {
            return Err(CliError::new(
                "--pid drives a process directly; scheme/destination flags don't apply",
            )
            .kind(ErrorKind::Usage));
        }
        if pid <= 0 {
            return Err(CliError::new("--pid takes a positive process id").kind(ErrorKind::Usage));
        }
        if unsafe { libc::kill(pid, 0) } != 0
            && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH)
        {
            return Err(CliError::new(format!("no process with pid {pid}")));
        }
        return Ok(MacShot {
            pids: vec![pid],
            name: format!("pid {pid}"),
            bundle_id: None,
        });
    }

    if let Some(last) = matching_last_launch(ctx, &StageTargetArgs::default()) {
        match last.kind.as_str() {
            "macos" => {
                if let Some(exe) = mac_executable(&last) {
                    return mac_shot_for(ctx, &exe, &last.bundle_identifier);
                }
            }
            "simulator" | "device" => return Err(ui_not_mac(&last.kind)),
            _ => {}
        }
    }

    let opts = RunOpts {
        device: false,
        device_id: None,
        mac: false,
        no_logs: true,
        detach: false,
        hot: false,
        hot_explicit: false,
        hot_mode: Mode::Resolver,
        hot_selfcheck: None,
        keep_sandbox: false,
        hot_entitlements: None,
        launch: &LaunchArgs::default(),
        passthrough: &project_xcodebuild_args(ctx)?,
        uses: Uses::Nothing,
    };
    let plan = plan(ctx, &opts)?;
    match &plan.target {
        Target::Mac => {
            let app = plan.app_bundle()?;
            mac_shot_for(ctx, &app.executable, &app.bundle_id)
        }
        Target::Simulator(_) => Err(ui_not_mac("simulator")),
        Target::Device(_) => Err(ui_not_mac("device")),
        Target::SpmRun(_) => Err(CliError::new(
            "a Swift package executable has no app bundle to drive; use --pid for a \
             process it started",
        )),
    }
}

/// The one error every non-macOS destination gets, naming what does work
/// there instead.
fn ui_not_mac(kind: &str) -> CliError {
    CliError::new(format!(
        "'app ui' drives macOS apps through the Accessibility API, which doesn't reach a \
         {kind}. For a simulator, 'app screenshot' captures the screen and 'app open-url' \
         drives it by deep link; scripted taps need a UI test target run through \
         'sweetpad test'"
    ))
}

/// Follow a simulator's log for the app inline until Ctrl-C — the non-interactive
/// fallback (the interactive session backgrounds the same stream via [`spawn_logs`]).
/// Under `--json` each os_log event is passed through as the raw NDJSON object
/// `log stream --style ndjson` produced — one JSON event per line on stdout —
/// instead of the human-rendered text (a stream has no single success envelope
/// to wrap).
///
/// Interruption runs through the handler's forward-only mode: Ctrl-C/SIGTERM
/// forward SIGINT to the `simctl` child and *return*, so this function
/// finishes normally — which is what lets it `pkill` the `log` process the
/// simulator reparented to `launchd_sim` (a marker rides in the predicate;
/// without this reap every stopped `app logs` left one streaming forever) —
/// and a user-stopped follow exits 0.
#[allow(clippy::print_stdout)] // non-interactive inline log follow
fn stream_logs(
    ctx: &Context,
    source: &LogSource,
    app: &AppBundle,
    filters: &LogFilterArgs,
) -> CliResult {
    let is_mac = matches!(source, LogSource::Mac);
    // The captured stdout/stderr file only exists for macOS launches.
    if filters.source == LogChannel::Stdout && !is_mac {
        return Err(CliError::new(
            "--source stdout applies to macOS apps (the stdout/stderr a detached launch \
             captures); simulator and device logs are os_log only",
        ));
    }

    // --last: dump recent history and return, rather than following — for an
    // app that has gone quiet or already exited.
    if let Some(last) = filters.last.as_deref() {
        return backfill_logs(ctx, source, app, filters, last);
    }

    let color = ctx.out.use_color();
    let json = ctx.out.is_json() || ctx.out.is_ndjson();
    let limit = filters.timeout;
    let hit = Arc::new(AtomicBool::new(false));

    // On macOS, follow the captured stdout/stderr file whenever the channel
    // includes it: a Mac app that logs through `print` writes nothing to os_log,
    // so an os_log-only follow would sit empty while the app is talking.
    let console_file = (is_mac && filters.source != LogChannel::Oslog)
        .then(|| detached_log_path(&app.bundle_id))
        .flatten()
        .filter(|p| p.exists());

    ctx.out.note(&match (filters.until.as_deref(), limit) {
        (Some(text), _) => format!("Following {} until {text:?}", app.bundle_id),
        (None, Some(d)) => format!("Streaming logs for {} for {}s", app.bundle_id, d.as_secs()),
        (None, None) => format!("Streaming logs for {} (Ctrl-C to stop)", app.bundle_id),
    });

    // stdout-only: there's no os_log stream to run, so the file tail is the
    // whole job and owns this thread. A childless follow ends on Ctrl-C via the
    // signal handler's default (kill children, exit) — like `tail -f`.
    if filters.source == LogChannel::Stdout {
        let Some(path) = console_file else {
            return Err(CliError::new(format!(
                "no captured output for {} — a detached launch ('app run --detach', \
                 'app launch --mac', or 'app run --mac --no-logs') writes it; a foreground \
                 'app run --mac' streams stdout inline instead",
                app.bundle_id
            )));
        };
        follow_captured_only(&path, color, json, filters, &hit, limit);
        return until_result(ctx, filters, &hit, limit);
    }

    // os_log stream (the reap-on-exit machinery below), plus the file tail on a
    // background thread for `both`. `stop` ends that thread once the stream does.
    let stop = Arc::new(AtomicBool::new(false));
    let level = filters.level.as_deref().unwrap_or(log_level(&ctx.out));
    let marker = log_stream_marker();
    let (program, args) = log_command(source, app, level, Some(&marker), filters, Senders::App);
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let mut child = process::spawn_piped_forwarded(program, &refs)?;
    let stream_pid = child.id();

    // Both sources can satisfy `--until`, and either one matching ends the
    // stream child — which is also what unblocks the reader below.
    let watch = filters.until.as_deref().map(|text| UntilWatch {
        text: text.to_string(),
        hit: Arc::clone(&hit),
        stream_pid: Some(stream_pid),
    });
    if let Some(path) = console_file {
        let stop = Arc::clone(&stop);
        let watch = filters.until.as_deref().map(|text| UntilWatch {
            text: text.to_string(),
            hit: Arc::clone(&hit),
            stream_pid: Some(stream_pid),
        });
        std::thread::spawn(move || {
            follow_console_file(&path, color, json, &stop, watch.as_ref());
        });
    }
    // The deadline ends the same child a match would, so both exits leave the
    // reader through one path. It stands down early when the stream ends first.
    if let Some(d) = limit {
        let stop = Arc::clone(&stop);
        std::thread::spawn(move || {
            if expire(d, &stop) {
                process::terminate(stream_pid);
            }
        });
    }

    let reap_slot = crate::cli::signals::register_child(stream_pid);
    crate::cli::signals::set_forward_child(stream_pid);
    if let Some(stdout) = child.stdout.take() {
        process::read_lines_lossy(stdout, &mut |line: &str| {
            emit_log_line(line, color, json);
            if let Some(w) = watch.as_ref()
                && let Some(rendered) = oslog::render_ndjson_line(line, false)
            {
                w.sees(&rendered.text);
            }
        });
    }
    // The stream has ended (child exiting): disarm before the reap so the
    // handler can never signal a recycled pid, and stop the file tail.
    crate::cli::signals::clear_forward_child();
    crate::cli::signals::unregister_child(reap_slot);
    stop.store(true, Ordering::Relaxed);
    let status = child.wait();
    let _ = process::run("pkill", &["-f", &marker], None, true);
    if crate::cli::signals::take_forwarded() {
        ctx.out.note("log stream stopped");
        return Ok(());
    }
    // A `--until` match or a deadline ends the child by signal, so its status is
    // this command's outcome only when neither of those did it.
    if filters.until.is_some() || limit.is_some() {
        return until_result(ctx, filters, &hit, limit);
    }
    match status {
        Ok(s) if s.success() => Ok(()),
        _ => Err(CliError::new("log stream exited with a non-zero status")),
    }
}

/// Device logs share the renderer and bounded-follow semantics with host logs.
fn network_log_request(
    device: &str,
    app: &AppBundle,
    level: &str,
    filters: &LogFilterArgs,
) -> serde_json::Value {
    serde_json::json!({"action": "logs", "device": device, "bundle": app.bundle_id,
        "executable": process_name(app), "level": level,
        "subsystem": filters.subsystem, "category": filters.category})
}

#[allow(clippy::print_stdout)] // app logs emits an NDJSON stream
fn stream_network_device_logs(
    ctx: &Context,
    device: &str,
    app: &AppBundle,
    filters: &LogFilterArgs,
) -> CliResult {
    if filters.last.is_some() || filters.predicate.is_some() || filters.source == LogChannel::Stdout
    {
        return Err(CliError::new(
            "Linux device logs support live os_log with --level, --subsystem, --category, --until and --timeout; --last, --predicate and --source stdout are unavailable",
        ));
    }
    let request = network_log_request(
        device,
        app,
        filters.level.as_deref().unwrap_or(log_level(&ctx.out)),
        filters,
    );
    let mut child = crate::cli::device_network::spawn(&request)?;
    let pid = child.id();
    let hit = Arc::new(AtomicBool::new(false));
    let stop = Arc::new(AtomicBool::new(false));
    let expired = Arc::new(AtomicBool::new(false));
    let watch = filters.until.as_deref().map(|text| UntilWatch {
        text: text.to_string(),
        hit: Arc::clone(&hit),
        stream_pid: Some(pid),
    });
    if let Some(duration) = filters.timeout {
        let stop = Arc::clone(&stop);
        let expired = Arc::clone(&expired);
        std::thread::spawn(move || {
            if expire(duration, &stop) {
                expired.store(true, Ordering::Relaxed);
                process::terminate(pid);
            }
        });
    }
    let slot = crate::cli::signals::register_child(pid);
    crate::cli::signals::set_forward_child(pid);
    let json = ctx.out.is_json() || ctx.out.is_ndjson();
    if let Some(stdout) = child.stdout.take() {
        process::read_lines_lossy(stdout, &mut |line| {
            let value: serde_json::Value = serde_json::from_str(line).unwrap_or_default();
            if value.get("eventMessage").is_none() {
                if json && value["event"] == "device_logs_ready" {
                    println!("{line}");
                }
                return;
            }
            emit_log_line(line, ctx.out.use_color(), json);
            if let Some(watch) = &watch
                && let Some(rendered) = oslog::render_ndjson_line(line, false)
            {
                watch.sees(&rendered.text);
            }
        });
    }
    crate::cli::signals::clear_forward_child();
    crate::cli::signals::unregister_child(slot);
    stop.store(true, Ordering::Relaxed);
    let status = child.wait();
    if crate::cli::signals::take_forwarded() {
        return Ok(());
    }
    if !hit.load(Ordering::Relaxed)
        && !expired.load(Ordering::Relaxed)
        && !status.is_ok_and(|status| status.success())
    {
        return Err(CliError::new(
            "Linux device log stream failed before its deadline",
        ));
    }
    until_result(ctx, filters, &hit, filters.timeout)
}

/// `--source stdout`: the captured file is the only source, so the tail owns
/// this thread and a `--until` match simply returns from it. A deadline raises
/// the same `stop` the tail already watches.
fn follow_captured_only(
    path: &Path,
    color: bool,
    json: bool,
    filters: &LogFilterArgs,
    hit: &Arc<AtomicBool>,
    limit: Option<Duration>,
) {
    let stop = Arc::new(AtomicBool::new(false));
    let watch = filters.until.as_deref().map(|text| UntilWatch {
        text: text.to_string(),
        hit: Arc::clone(hit),
        stream_pid: None,
    });
    if let Some(d) = limit {
        let stop = Arc::clone(&stop);
        std::thread::spawn(move || {
            expire(d, &stop);
            stop.store(true, Ordering::Relaxed);
        });
    }
    follow_console_file(path, color, json, &stop, watch.as_ref());
}

/// Sleep out `limit` in short slices, returning whether it ran to the end —
/// `false` means `stop` was raised first (the stream ended on its own) and the
/// deadline should stand down rather than signal an unrelated pid.
fn expire(limit: Duration, stop: &AtomicBool) -> bool {
    const SLICE: Duration = Duration::from_millis(100);
    let deadline = Instant::now() + limit;
    while Instant::now() < deadline {
        if stop.load(Ordering::Relaxed) {
            return false;
        }
        std::thread::sleep(SLICE);
    }
    !stop.load(Ordering::Relaxed)
}

/// The outcome of a bounded follow. `--until` is a question — exit 0 only when
/// the text showed up, and report the deadline plainly when it didn't, since an
/// agent's next move differs entirely between "saw it" and "gave up". A bare
/// `--timeout` asks nothing, so reaching the deadline is success.
fn until_result(
    ctx: &Context,
    filters: &LogFilterArgs,
    hit: &AtomicBool,
    limit: Option<Duration>,
) -> CliResult {
    let Some(text) = filters.until.as_deref() else {
        return Ok(());
    };
    if hit.load(Ordering::Relaxed) {
        ctx.out.note(&format!("Matched {text:?}"));
        return Ok(());
    }
    Err(CliError::new(match limit {
        Some(d) => format!(
            "timed out after {}s without a log line containing {text:?}",
            d.as_secs()
        ),
        None => format!("log stream ended without a line containing {text:?}"),
    }))
}

/// Emit one `log stream` ndjson line: verbatim in json/ndjson mode (it is
/// already one object per line), or rendered as a colored `HH:MM:SS.sss L [cat]`
/// line otherwise. Shared by the live follow ([`stream_logs`]) and the backfill
/// ([`backfill_logs`]). The log tool's own lines, its banner and the summary
/// `log show` ends on, are dropped in both forms.
#[allow(clippy::print_stdout)] // the point of `app logs` is stdout
fn emit_log_line(line: &str, color: bool, json: bool) {
    if json {
        // Already one JSON object per line; emit the event verbatim.
        if line.trim_start().starts_with('{') && !oslog::is_query_summary(line) {
            println!("{line}");
        }
    } else if let Some(rendered) = oslog::render_ndjson_line(line, color) {
        println!("{}", rendered.text);
    }
}

/// Emit one line of a macOS app's captured stdout/stderr. In json mode it
/// becomes a `{"source":"stdout",…}` object — the `eventMessage`/`timestamp`
/// keys match the os_log ndjson schema, and `source` marks it apart from the
/// os_log events on the same stream. Otherwise it renders as a blue `[print]`
/// note ([`oslog::render_console_line`]), stamped with the local arrival time so
/// it lines up with the os_log lines. Input is bytes (the app owns its stdout,
/// which need not be UTF-8); a trailing newline is trimmed.
#[allow(clippy::print_stdout)] // the point of `app logs` is stdout
fn emit_console_line(buf: &[u8], color: bool, json: bool) {
    let mut line = buf;
    while matches!(line.last(), Some(b'\n' | b'\r')) {
        line = &line[..line.len() - 1];
    }
    let text = String::from_utf8_lossy(line);
    let now = oslog::now_clock();
    if json {
        let obj = serde_json::json!({
            "source": "stdout",
            "timestamp": now,
            "eventMessage": text,
        });
        println!("{obj}");
    } else {
        println!(
            "{}",
            oslog::render_console_line(Some(&now), &text, color).text
        );
    }
}

/// Follow a detached macOS app's captured stdout/stderr file
/// ([`detached_log_path`]) from the top, then keep reading as it grows — the
/// `tail -f` half of `app logs` on macOS. Reading from the top is safe because
/// [`open_detached_log`] truncates per launch, so the file holds only the
/// current run. Returns when `stop` is set (the os_log stream ended) or the file
/// becomes unreadable; a childless caller instead ends on Ctrl-C.
fn follow_console_file(
    path: &Path,
    color: bool,
    json: bool,
    stop: &AtomicBool,
    watch: Option<&UntilWatch>,
) {
    use std::io::{BufRead, BufReader};
    /// Cap an unterminated line so a newline-less binary dump can't grow the
    /// buffer without bound (mirrors [`process::read_lines_lossy`]).
    const MAX_LINE: usize = 1 << 20;
    let Ok(file) = std::fs::File::open(path) else {
        return;
    };
    // A captured line is its own message, so `--until` matches it directly
    // rather than through the os_log renderer.
    let matched = |buf: &[u8]| watch.is_some_and(|w| w.sees(&String::from_utf8_lossy(buf)));
    let mut log = CapturedLog::default();
    let mut reader = BufReader::new(file);
    let mut buf: Vec<u8> = Vec::new();
    loop {
        let available = match reader.fill_buf() {
            // At EOF: flush any pending partial line, then stop or wait for the
            // app to write more. A regular file keeps yielding new bytes past a
            // previous EOF, so re-polling is all `tail -f` needs.
            Ok([]) => {
                if stop.load(Ordering::Relaxed) {
                    if !buf.is_empty() {
                        log.emit(&buf, color, json);
                    }
                    return;
                }
                std::thread::sleep(Duration::from_millis(200));
                continue;
            }
            Ok(chunk) => chunk,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return,
        };
        let consumed = if let Some(pos) = available.iter().position(|&b| b == b'\n') {
            buf.extend_from_slice(&available[..=pos]);
            if log.emit(&buf, color, json) && matched(&buf) {
                return;
            }
            buf.clear();
            pos + 1
        } else {
            buf.extend_from_slice(available);
            available.len()
        };
        reader.consume(consumed);
        if buf.len() >= MAX_LINE {
            if log.emit(&buf, color, json) && matched(&buf) {
                return;
            }
            buf.clear();
        }
    }
}

/// `app logs --last <dur>`: dump recent history and return, instead of
/// following. os_log history comes from `log show --last` (`log stream` keeps no
/// history); on macOS the captured stdout/stderr file is dumped too. The channel
/// selects which. Physical devices never reach here — [`simple_logs`] refuses
/// them before this, and their syslog has no history query anyway.
fn backfill_logs(
    ctx: &Context,
    source: &LogSource,
    app: &AppBundle,
    filters: &LogFilterArgs,
    last: &str,
) -> CliResult {
    let color = ctx.out.use_color();
    let json = ctx.out.is_json() || ctx.out.is_ndjson();

    if filters.source != LogChannel::Stdout {
        let level = filters.level.as_deref().unwrap_or(log_level(&ctx.out));
        let (program, args) = log_show_command(source, app, filters, last, level);
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let run = process::run_captured(program, &refs, None)?;
        if !run.success {
            return Err(CliError::new(format!(
                "log show failed — {}",
                run.tail.trim()
            )));
        }
        for line in run.combined.lines() {
            emit_log_line(line, color, json);
        }
    }

    // The captured file is the whole current run (truncated per launch), so it's
    // dumped in full rather than sliced by `last` — its lines carry no os_log
    // timestamp to slice on.
    if matches!(source, LogSource::Mac)
        && filters.source != LogChannel::Oslog
        && let Some(path) = detached_log_path(&app.bundle_id).filter(|p| p.exists())
        && let Ok(bytes) = std::fs::read(&path)
    {
        let mut log = CapturedLog::default();
        for line in bytes.split(|&b| b == b'\n') {
            if !line.is_empty() {
                log.emit(line, color, json);
            }
        }
    }
    Ok(())
}

/// How far back `app logs --exits` looks when `--last` is not given.
const EXITS_WINDOW: &str = "10m";

/// The longest `app logs --exits` waits on its `log show`. An hour of history
/// takes 2 to 3s, so this bounds a wedged query rather than a slow one.
const EXITS_QUERY_TIMEOUT: Duration = Duration::from_secs(30);

/// `app logs --exits`: the app's terminations over the window, from every
/// account there is (see [`exits`]): launchd's exit lines, the crash reports
/// the system wrote, and, for a macOS app, sweetpad's record of the processes
/// it spawned for `project`. Each crash carries its report when there is one.
fn exits_report(
    ctx: &Context,
    source: &exits::Source,
    app: &AppBundle,
    project: Option<&str>,
    filters: &LogFilterArgs,
) -> CommandResult {
    let window = filters.last.as_deref().unwrap_or(EXITS_WINDOW);
    let launchd = exits::query(
        source,
        &[&app.bundle_id],
        &exits::Window::Last(window),
        EXITS_QUERY_TIMEOUT,
    )
    .context("reading the app's exits from the unified log")?;
    let not_before = parse_duration(window)
        .ok()
        .and_then(|d| std::time::SystemTime::now().checked_sub(d));
    let recorded = project.map_or_else(Vec::new, |project| {
        let since = not_before
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0.0, |d| d.as_secs_f64());
        crate::cli::state::ExitLog::load()
            .for_bundle(project, &app.bundle_id, since)
            .iter()
            .filter_map(exits::from_record)
            .collect()
    });
    let reports = exits::crash_reports(source, &[&app.bundle_id], not_before);
    let exits = exits::merge(launchd, recorded, reports);
    let destination: &[&str] = match source {
        exits::Source::Simulator(udid) => &["--on", udid],
        exits::Source::Mac => &["--mac"],
    };
    Ok(Rendered::data(ExitsReport {
        bundle_id: app.bundle_id.clone(),
        window: window.to_string(),
        mac: matches!(source, exits::Source::Mac),
        exits,
        diagnose: follow_up(ctx, "app diagnose", destination),
    }))
}

/// The result of `app logs --exits`: one line per termination in human mode,
/// `{bundleId, window, exits}` as JSON.
struct ExitsReport {
    bundle_id: String,
    window: String,
    mac: bool,
    exits: Vec<(exits::Exit, Option<std::path::PathBuf>)>,
    /// The `app diagnose` command an unreported crash points at, for the
    /// human note; not serialized.
    diagnose: String,
}

impl Render for ExitsReport {
    fn human(&self, out: &Output) {
        if self.exits.is_empty() {
            out.note(&format!(
                "no terminations of {} in the last {}",
                self.bundle_id, self.window
            ));
            if self.mac {
                out.note(
                    "a detached launch ('app launch --mac', 'app run --mac --detach') leaves a \
                     record only when it crashes; a clean exit or an outside kill goes unseen",
                );
            }
            return;
        }
        out.note(&format!(
            "{} termination{} of {} in the last {}",
            self.exits.len(),
            if self.exits.len() == 1 { "" } else { "s" },
            self.bundle_id,
            self.window
        ));
        let mut unreported_crash = false;
        for (exit, report) in &self.exits {
            let time = oslog::clock_time(&exit.time).unwrap_or_else(|| exit.time.clone());
            let pid = exit.pid.map_or_else(|| "?".to_string(), |p| p.to_string());
            let ran = exit
                .ran_for_ms
                .map_or_else(String::new, |ms| format!(", ran {}", ran_for(ms)));
            out.line(&format!("{time}  pid {pid}  {}{ran}", exit.summary()));
            if let Some(path) = report {
                out.line(&format!("    crash report: {}", path.display()));
            } else if exit.is_crash() {
                unreported_crash = true;
            }
        }
        if unreported_crash {
            out.note(&format!(
                "no crash report found for a crash above ({}); {} runs the app under lldb \
                 and stops at the fault",
                exits::REPORT_LIMIT,
                self.diagnose
            ));
        }
    }

    fn json(&self) -> serde_json::Value {
        let exits: Vec<serde_json::Value> = self
            .exits
            .iter()
            .map(|(exit, report)| exit.json(report.as_deref()))
            .collect();
        serde_json::json!({
            "bundleId": self.bundle_id,
            "window": self.window,
            "exits": exits,
        })
    }
}

/// A run time in the unit that reads naturally: `850ms`, `3.8s`, `12m`.
fn ran_for(ms: u64) -> String {
    match ms {
        0..1_000 => format!("{ms}ms"),
        1_000..60_000 => format!("{:.1}s", Duration::from_millis(ms).as_secs_f64()),
        _ => format!("{}m", ms / 60_000),
    }
}

/// Extract the simulator UDID from a `platform=…,id=<udid>` destination.
fn udid(destination: &str) -> Result<String, CliError> {
    DestinationSpec::parse(destination).id.ok_or_else(|| {
        CliError::new(format!(
            "app commands need a destination with an id= (got {destination:?})"
        ))
        .kind(ErrorKind::TargetResolution)
    })
}

/// The simulator a destination addresses: `id=` names it outright; a `name=`
/// specifier — the form the config examples use, valid for xcodebuild — is
/// resolved against `simctl list` on the destination's platform and `OS=`,
/// booted preferred (`simctl::find_named`), so `run` installs onto the
/// simulator `build` built for.
fn destination_udid(destination: &str) -> Result<String, CliError> {
    let spec = DestinationSpec::parse(destination);
    if let Some(id) = spec.id {
        return Ok(id);
    }
    let Some(name) = spec.name.as_deref() else {
        return Err(CliError::new(format!(
            "app commands need a destination with an id= or name= (got {destination:?})"
        ))
        .kind(ErrorKind::TargetResolution));
    };
    let sims = simctl::list()?;
    sweetpad_core::devices::simctl::find_named(&sims, &spec)
        .map(|s| s.udid.clone())
        .ok_or_else(|| {
            let os = spec
                .os
                .as_deref()
                .filter(|os| !os.eq_ignore_ascii_case("latest"))
                .map_or_else(String::new, |os| format!(" on OS {os}"));
            CliError::new(format!(
                "the destination names the simulator {name:?}{os}, but no such simulator exists"
            ))
            .kind(ErrorKind::TargetResolution)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::testdir::TempDir;

    #[test]
    fn the_pid_is_read_from_simctls_bundle_colon_pid_line() {
        assert_eq!(launched_pid("com.example.App: 84637\n"), Some(84637));
        // A bundle id contains dots, not colons, so the last field is the pid.
        assert_eq!(launched_pid("com.a.b.c: 1"), Some(1));
        // Never worth failing a launch that already succeeded.
        assert_eq!(launched_pid(""), None);
        assert_eq!(launched_pid("com.example.App: not-a-pid"), None);
    }

    #[test]
    fn a_detached_launch_narrates_itself_in_the_order_it_happened() {
        // The hint names the app the line above launched, so it has to come
        // after it. It read the other way around while it was printed as the
        // report was built and the report rendered afterwards.
        let notes = detached_mac_notes("com.example.App", 4242, Some(Path::new("/tmp/App.log")));
        let at = |needle: &str| {
            notes
                .iter()
                .position(|n| n.contains(needle))
                .unwrap_or_else(|| panic!("no {needle} line in {notes:?}"))
        };
        assert!(at("Launched") < at("output →"), "{notes:?}");
        assert!(at("output →") < at("app stop"), "{notes:?}");
        assert!(notes[0].contains("pid 4242"), "{notes:?}");
        // Backticks render literally in a terminal.
        assert!(!notes.iter().any(|n| n.contains('`')), "{notes:?}");

        // No captured output: that line drops out, the order of the rest holds.
        let notes = detached_mac_notes("com.example.App", 7, None);
        assert_eq!(notes.len(), 2);
        assert!(notes[0].starts_with("Launched"), "{notes:?}");
        assert!(notes[1].contains("app stop"), "{notes:?}");
    }

    #[test]
    fn only_the_streaming_forms_of_app_run_refuse_machine_output() {
        // The refusal is about what *this* invocation does, not about the verb:
        // `--no-logs`/`--detach` build, launch and exit, so they have a payload.
        let out = |mode| {
            Output::new(&crate::cli::GlobalArgs {
                chdir: None,
                developer_dir: None,
                output: mode,
                json: false,
                non_interactive: true,
                no_color: true,
                verbose: false,
                quiet: false,
                gh_annotations: false,
            })
        };
        let json = out(Some(crate::cli::OutputMode::Json));
        let ndjson = out(Some(crate::cli::OutputMode::Ndjson));
        let human = out(None);

        assert!(streaming_under_machine_output(&json, true).is_some());
        assert!(streaming_under_machine_output(&ndjson, true).is_some());
        assert!(streaming_under_machine_output(&json, false).is_none());
        // Human mode streams happily — the guard is only about machine output.
        assert!(streaming_under_machine_output(&human, true).is_none());
    }

    #[test]
    fn udid_extracted_from_destination() {
        assert_eq!(udid("platform=iOS Simulator,id=ABCD").unwrap(), "ABCD");
        assert_eq!(udid("id=XYZ,platform=iOS Simulator").unwrap(), "XYZ");
        assert!(udid("platform=iOS Simulator,name=iPhone 15").is_err());
    }

    /// A flag a typed '--hot' can't honor is a usage error that says why.
    #[test]
    fn a_typed_hot_refuses_what_it_cant_honor() {
        let typed = refuse_under_hot("--no-logs", "the reason");
        assert_eq!(typed.error_kind(), ErrorKind::Usage);
        assert_eq!(
            typed.to_string(),
            "--no-logs isn't supported with --hot; the reason"
        );
    }

    /// The sweetpad.toml default gives way to '--no-logs', '--detach' and
    /// '--wait-for-debugger' with a note naming what it yielded to, so the
    /// agent-facing forms work in a project that turns hot reload on.
    #[test]
    fn the_hot_default_yields_to_the_runs_own_flags() {
        assert_eq!(hot_default_yields_to(false, false, false), None);
        assert_eq!(
            hot_default_yields_to(true, false, false).as_deref(),
            Some(
                "hot reload off for this run: the '[run] hot = true' default yields to '--no-logs'"
            )
        );
        assert_eq!(
            hot_default_yields_to(false, true, false).as_deref(),
            Some(
                "hot reload off for this run: the '[run] hot = true' default yields to '--detach'"
            )
        );
        assert_eq!(
            hot_default_yields_to(true, false, true).as_deref(),
            Some(
                "hot reload off for this run: the '[run] hot = true' default yields to \
                 '--no-logs' and '--wait-for-debugger'"
            )
        );
    }

    #[test]
    fn a_config_default_turns_hot_on_for_simulators_only() {
        let sim = Target::Simulator("UDID".into());
        // A typed `--hot` holds for every target; refusing devices and SPM
        // executables is `run_hot_session`'s job, with a reason.
        assert!(session_hot(true, true, &sim));
        assert!(session_hot(true, true, &Target::Mac));
        assert!(session_hot(true, true, &Target::Device("UDID".into())));

        // The `[run] hot = true` default yields on everything but a simulator,
        // so a committed file can't break those runs.
        assert!(session_hot(true, false, &sim));
        assert!(
            !session_hot(true, false, &Target::Mac),
            "a committed default must not send a mac run down the hot path"
        );
        assert!(!session_hot(true, false, &Target::Device("UDID".into())));
        assert!(!session_hot(true, false, &Target::SpmRun("cli".into())));

        // No hot at all (or `--no-hot`, already folded in by the caller) wins.
        assert!(!session_hot(false, true, &sim));
    }

    /// `o` brings a macOS app forward only while it runs, since `open` on a
    /// stopped bundle launches it outside the session. The plain session and
    /// the `--hot` one both ask this.
    #[test]
    fn o_brings_forward_only_a_mac_app_that_is_still_running() {
        let ctx = project_ctx(Path::new("/nonexistent/App.xcodeproj"));
        // Before any launch, and after a rebuild that failed.
        assert!(!mac_app_still_running(&ctx, None));

        // The kind decides only what an exit records; a simulator one records
        // nothing, so the test writes no state.
        let running = |child: std::process::Child| Running {
            stream: Some(child),
            kind: RunningKind::Simulator {
                udid: "UDID".into(),
                bundle_id: "dev.sweetpad.app".into(),
            },
            name: "dev.sweetpad.app".into(),
            reported_exit: false,
            reap_slot: None,
        };
        let spawn = |program: &str, args: &[&str]| {
            std::process::Command::new(program)
                .args(args)
                .spawn()
                .unwrap()
        };

        let mut done = spawn("true", &[]);
        done.wait().unwrap();
        let mut exited = running(done);
        assert!(!mac_app_still_running(&ctx, Some(&mut exited)));
        assert!(exited.reported_exit, "the exit is reported on the way");

        let mut live = running(spawn("sleep", &["30"]));
        assert!(mac_app_still_running(&ctx, Some(&mut live)));
        assert!(!live.reported_exit);
        crate::cli::signals::unregister_child(live.reap_slot.take());
        let mut child = live.stream.take().unwrap();
        let _ = child.kill();
        let _ = child.wait();
    }

    #[test]
    fn bg_boot_is_a_noop_for_non_simulator_targets() {
        // No simulator → no thread is spawned and waiting just succeeds; a second
        // wait (handle already taken) is still Ok. The simulator path spawns a real
        // `simctl boot`, so it's covered by the run e2e rather than here.
        let mut boot = BgBoot::start(&Target::Mac);
        assert!(boot.wait().is_ok());
        assert!(boot.wait().is_ok());
    }

    /// Ctrl-C during a build exits 6 however the session went before it. A
    /// quit exits 0 once the app has run, and otherwise with the code the
    /// last build earned.
    #[test]
    fn a_session_exits_by_how_it_ended() {
        let code = |launched, last| {
            session_result(launched, last)
                .err()
                .map(|e| e.error_kind().exit_code())
        };
        assert_eq!(code(false, LastBuild::Cancelled), Some(6));
        assert_eq!(code(true, LastBuild::Cancelled), Some(6));
        assert_eq!(code(false, LastBuild::Failed), Some(3));
        assert_eq!(code(false, LastBuild::Succeeded), Some(1));
        assert_eq!(code(true, LastBuild::Failed), None);
        assert_eq!(code(true, LastBuild::Succeeded), None);
    }

    /// A quit whose terminate a wedged simulator never answers exits 1 and
    /// says the app may still be running, keeping the restart tip. A session
    /// already failing keeps its own code and reports that stop error ahead
    /// of it, and a stop that worked changes nothing.
    #[test]
    fn a_quit_whose_stop_fails_exits_1_saying_the_app_may_still_run() {
        use std::os::unix::fs::PermissionsExt;
        let dir = crate::cli::testdir::TempDir::new("sweetpad-test-quit-stuck");
        let xcrun = dir.join("xcrun");
        std::fs::write(&xcrun, "#!/bin/sh\nexec sleep 30\n").unwrap();
        std::fs::set_permissions(&xcrun, std::fs::Permissions::from_mode(0o755)).unwrap();
        let stuck = || {
            simctl::terminate_within(
                &xcrun.display().to_string(),
                "UDID",
                "dev.app",
                Duration::from_secs(1),
            )
        };
        let assert_stop_error = |err: &CliError| {
            assert_eq!(err.error_kind().exit_code(), 1);
            assert_eq!(
                err.headline(),
                Some("couldn't stop dev.app, so it may still be running")
            );
            assert_eq!(
                err.detail(),
                "terminating the app on the simulator: 'xcrun simctl terminate' didn't finish \
                 within 1s, so the simulator looks stuck"
            );
            assert!(
                err.tip_text()
                    .unwrap()
                    .contains("sweetpad simulator shutdown UDID")
            );
        };
        let unreported = |e: &CliError| panic!("reported {e}, which the result carries");

        let err = quit_result(Ok(()), "dev.app", stuck(), unreported).unwrap_err();
        assert_stop_error(&err);

        let built = CliError::new("the last build failed").kind(ErrorKind::BuildFailure);
        let mut reported = false;
        let err = quit_result(Err(built), "dev.app", stuck(), |e| {
            assert_stop_error(e);
            reported = true;
        })
        .unwrap_err();
        assert!(reported, "the stop error goes to the report");
        assert_eq!(err.error_kind().exit_code(), 3);
        assert_eq!(err.to_string(), "the last build failed");

        assert!(quit_result(Ok(()), "dev.app", Ok(()), unreported).is_ok());
        let built = CliError::new("the last build failed").kind(ErrorKind::BuildFailure);
        let err = quit_result(Err(built), "dev.app", Ok(()), unreported).unwrap_err();
        assert_eq!(err.error_kind().exit_code(), 3);
    }

    #[test]
    fn session_keys_map_to_actions() {
        // `r` rebuilds (either case).
        assert_eq!(classify_key('r'), SessionKey::Rebuild);
        assert_eq!(classify_key('R'), SessionKey::Rebuild);
        // `q`, Ctrl-C, and Ctrl-D all quit.
        assert_eq!(classify_key('q'), SessionKey::Quit);
        assert_eq!(classify_key('Q'), SessionKey::Quit);
        assert_eq!(classify_key('\u{3}'), SessionKey::Quit);
        assert_eq!(classify_key('\u{4}'), SessionKey::Quit);
        // 1–4 set the log filter to debug/info/error/off.
        assert_eq!(classify_key('1'), SessionKey::Filter(LogFilter::Debug));
        assert_eq!(classify_key('2'), SessionKey::Filter(LogFilter::Info));
        assert_eq!(classify_key('3'), SessionKey::Filter(LogFilter::Error));
        assert_eq!(classify_key('4'), SessionKey::Filter(LogFilter::Off));
        // Ctrl-Z suspends (raw mode eats the real one).
        assert_eq!(classify_key('\u{1a}'), SessionKey::Suspend);
        // Anything else is ignored — the session keeps streaming output.
        assert_eq!(classify_key('x'), SessionKey::Ignore);
        assert_eq!(classify_key('\n'), SessionKey::Ignore);
    }

    /// `h` lists `s` and `o` only where they act, and names what `o` brings
    /// forward: the Simulator window, or the macOS app itself.
    #[test]
    fn the_key_list_matches_the_target() {
        let sim = session_keys(&Target::Simulator("UDID".into()));
        assert!(sim.contains("s screenshot · o focus simulator"), "{sim}");
        let mac = session_keys(&Target::Mac);
        assert!(mac.contains("s screenshot · o focus app"), "{mac}");
        assert!(!mac.contains("simulator"), "{mac}");
        let device = session_keys(&Target::Device("UDID".into()));
        assert!(!device.contains("o focus"), "{device}");
        assert!(!device.contains("screenshot"), "{device}");
        for keys in [sim, mac, device] {
            assert!(keys.starts_with("r rebuild+relaunch"), "{keys}");
            assert!(keys.ends_with("q quit (terminate the app)"), "{keys}");
        }
    }

    #[test]
    fn cyrillic_layout_keys_map_to_the_same_actions() {
        // The R and Q physical keys on the ЙЦУКЕН layout type к and й.
        assert_eq!(classify_key('к'), SessionKey::Rebuild);
        assert_eq!(classify_key('К'), SessionKey::Rebuild);
        assert_eq!(classify_key('й'), SessionKey::Quit);
        assert_eq!(classify_key('Й'), SessionKey::Quit);
    }

    #[test]
    fn key_mapping_is_by_position_not_appearance() {
        // Cyrillic р sits on the QWERTY h key — mapped by position, not its
        // look-alike `p`. Latin input and unmapped chars pass through.
        assert_eq!(map_key_to_latin('р'), 'h');
        assert_eq!(map_key_to_latin('к'), 'r');
        assert_eq!(map_key_to_latin('й'), 'q');
        assert_eq!(map_key_to_latin('r'), 'r');
        assert_eq!(map_key_to_latin('1'), '1');
        // The S key types ы on Russian, і on Ukrainian/Belarusian — both → s.
        assert_eq!(map_key_to_latin('ы'), 's');
        assert_eq!(map_key_to_latin('і'), 's');
        assert_eq!(map_key_to_latin('І'), 'S');
    }

    #[test]
    fn drops_getpwuid_boot_noise_but_keeps_real_diagnostics() {
        // The libSystem uid-lookup warning the simulator's `log` prints on every
        // launch — dropped, for any uid.
        assert!(is_boot_noise("getpwuid_r did not find a match for uid 503"));
        assert!(is_boot_noise("getpwuid_r did not find a match for uid 0"));
        // A genuine `log`/`simctl` diagnostic survives, to render as `E [system]`.
        assert!(!is_boot_noise("log: Invalid predicate"));
        assert!(!is_boot_noise(""));
    }

    #[test]
    fn log_stream_markers_are_unique_and_regex_safe() {
        let (a, b) = (log_stream_marker(), log_stream_marker());
        assert_ne!(a, b);
        // Only ASCII alphanumerics and hyphens, so `pkill -f` matches it literally
        // (no regex metacharacters) — see [`LogStream`].
        assert!(a.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-'));
    }

    #[test]
    fn filter_descriptions_are_unambiguous() {
        assert_eq!(LogFilter::Debug.description(), "all logs");
        assert_eq!(LogFilter::Info.description(), "info and above");
        assert_eq!(LogFilter::Error.description(), "errors only");
        assert_eq!(LogFilter::Off.description(), "muted");
        // `Off` sits above every real level, so nothing passes the filter.
        assert!(LogFilter::Off.threshold() > LogFilter::Error.threshold());
    }

    fn test_app() -> AppBundle {
        AppBundle {
            path: std::path::PathBuf::from("/tmp/MyApp.app"),
            bundle_id: "com.example.MyApp".to_string(),
            executable: std::path::PathBuf::from("/tmp/MyApp.app/Contents/MacOS/MyApp"),
        }
    }

    #[test]
    fn log_command_simulator_wraps_simctl_spawn_with_marker() {
        let app = test_app();
        let (program, args) = log_command(
            &LogSource::Simulator("UDID-1"),
            &app,
            "info",
            Some("tag-7"),
            &LogFilterArgs::default(),
            Senders::App,
        );
        assert_eq!(program, "xcrun");
        assert_eq!(&args[..5], &["simctl", "spawn", "UDID-1", "log", "stream"]);
        let predicate = args.last().unwrap();
        // Matches the app's process and both its bare + `.debug.dylib` senders.
        assert!(predicate.contains(r#"process == "MyApp""#));
        assert!(predicate.contains(r#"sender == "MyApp.debug.dylib""#));
        // The marker rides in the predicate so the reparented `log` process is reapable.
        assert!(predicate.contains("tag-7"));
    }

    #[test]
    fn log_command_mac_runs_host_log_without_marker() {
        let app = test_app();
        let (program, args) = log_command(
            &LogSource::Mac,
            &app,
            "debug",
            None,
            &LogFilterArgs::default(),
            Senders::App,
        );
        // The host `log` binary directly — no `simctl spawn` wrapper.
        assert_eq!(program, "log");
        assert_eq!(&args[..2], &["stream", "--level"]);
        assert!(!args.contains(&"spawn".to_string()));
        let predicate = args.last().unwrap();
        assert!(predicate.contains(r#"process == "MyApp""#));
        // A direct child needs no reaping tag, so no marker clause is appended.
        assert!(!predicate.contains("CONTAINS"));
    }

    #[test]
    fn a_debug_session_stream_also_matches_nslog() {
        let app = test_app();
        let predicate = |senders| {
            let (_, args) = log_command(
                &LogSource::Mac,
                &app,
                "debug",
                None,
                &LogFilterArgs::default(),
                senders,
            );
            args.last().unwrap().clone()
        };
        let nslog = r#"(sender == "Foundation" AND NOT subsystem CONTAINS ".")"#;
        assert!(!predicate(Senders::App).contains(nslog));
        let debugged = predicate(Senders::AppAndNSLog);
        assert_eq!(
            debugged,
            format!(
                r#"process == "MyApp" AND (sender == "MyApp" OR sender == "MyApp.debug.dylib" OR {nslog})"#
            )
        );
    }

    #[test]
    fn log_show_command_wraps_simctl_and_maps_level_to_flags() {
        let app = test_app();
        // macOS at debug: the host `log show`, `--last`, and both verbosity flags.
        let (program, args) = log_show_command(
            &LogSource::Mac,
            &app,
            &LogFilterArgs::default(),
            "2m",
            "debug",
        );
        assert_eq!(program, "log");
        assert_eq!(&args[..5], &["show", "--style", "ndjson", "--last", "2m"]);
        assert!(args.contains(&"--info".to_string()) && args.contains(&"--debug".to_string()));
        // Simulator at info: wrapped in `simctl spawn`, only `--info` (no `--debug`).
        let (program, args) = log_show_command(
            &LogSource::Simulator("UDID-1"),
            &app,
            &LogFilterArgs::default(),
            "90s",
            "info",
        );
        assert_eq!(program, "xcrun");
        assert_eq!(&args[..5], &["simctl", "spawn", "UDID-1", "log", "show"]);
        assert!(args.contains(&"--info".to_string()) && !args.contains(&"--debug".to_string()));
    }

    #[test]
    fn log_channel_defaults_to_both() {
        assert_eq!(LogFilterArgs::default().source, LogChannel::Both);
    }

    #[test]
    fn diagnose_args_mac_owns_launch_sim_attaches() {
        let args = plan_args("mac");
        // macOS: lldb owns the launch — `run`, and the executable after `--`.
        assert!(args.windows(2).any(|w| w == ["-o", "run"]));
        assert!(
            args.windows(2)
                .any(|w| w == ["--", "/tmp/MyApp.app/Contents/MacOS/MyApp"])
        );
        assert!(!args.iter().any(|a| a == "-p"));

        let args = plan_args("sim");
        // Simulator: attach to the suspended pid — `-p 4242`, and `continue`.
        assert!(args.windows(2).any(|w| w == ["-p", "4242"]));
        assert!(args.windows(2).any(|w| w == ["-o", "continue"]));
        assert!(!args.iter().any(|a| a == "run"));
        assert!(!args.iter().any(|a| a == "--"));
    }

    fn plan_args(kind: &str) -> Vec<String> {
        let target = if kind == "mac" {
            LldbTarget::Mac {
                exe: "/tmp/MyApp.app/Contents/MacOS/MyApp",
                args: &[],
            }
        } else {
            LldbTarget::AttachPid(4242)
        };
        diagnose_lldb_args(&target)
    }

    #[test]
    fn durations_take_a_unit_or_default_to_seconds() {
        assert_eq!(parse_duration("30s").unwrap(), Duration::from_secs(30));
        assert_eq!(parse_duration("2m").unwrap(), Duration::from_secs(120));
        assert_eq!(parse_duration("1h").unwrap(), Duration::from_secs(3600));
        assert_eq!(parse_duration(" 45 ").unwrap(), Duration::from_secs(45));
        for bad in ["", "0s", "s", "-5s", "2d", "1.5m", "abc"] {
            assert!(parse_duration(bad).is_err(), "{bad:?} should not parse");
        }
    }

    #[test]
    fn until_matches_once_and_records_the_sighting() {
        let hit = Arc::new(AtomicBool::new(false));
        let watch = UntilWatch {
            text: "ready to serve".to_string(),
            hit: Arc::clone(&hit),
            stream_pid: None,
        };
        assert!(!watch.sees("12:00:00.000 I [net] starting up"));
        assert!(!hit.load(Ordering::Relaxed));
        assert!(watch.sees("12:00:01.000 I [net] ready to serve on :8080"));
        assert!(hit.load(Ordering::Relaxed));
        // Already satisfied: a later line must not re-fire the stop.
        assert!(!watch.sees("12:00:02.000 I [net] ready to serve again"));
    }

    #[test]
    fn captured_tail_ends_on_an_until_match_without_waiting_for_stop() {
        let dir = TempDir::new("sweetpad-until");
        let path = dir.join("captured.log");
        std::fs::write(&path, b"booting\nlistening on 8080\nstill going\n").unwrap();

        let hit = Arc::new(AtomicBool::new(false));
        let watch = UntilWatch {
            text: "listening on 8080".to_string(),
            hit: Arc::clone(&hit),
            stream_pid: None,
        };
        // `stop` stays false throughout: only the match may end this, and the
        // test would hang rather than pass if the tail ignored it.
        follow_console_file(&path, false, false, &AtomicBool::new(false), Some(&watch));
        assert!(hit.load(Ordering::Relaxed));
    }

    #[test]
    fn a_deadline_stands_down_when_the_stream_ends_first() {
        let stop = Arc::new(AtomicBool::new(false));
        {
            let stop = Arc::clone(&stop);
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(50));
                stop.store(true, Ordering::Relaxed);
            });
        }
        // An hour-long deadline must still return promptly, and report that it
        // did not expire — otherwise it would signal a pid it no longer owns.
        assert!(!expire(Duration::from_secs(3600), &stop));
    }

    #[test]
    fn batch_args_forward_cmds_and_on_crash_verbatim() {
        let args = batch_lldb_args(
            &LldbTarget::AttachPid(7),
            &["b main".to_string(), "run".to_string()],
            &["bt".to_string()],
        );
        assert_eq!(&args[..3], &["-b", "-p", "7"]);
        assert!(args.windows(2).any(|w| w == ["-o", "b main"]));
        assert!(args.windows(2).any(|w| w == ["-o", "run"]));
        assert!(args.windows(2).any(|w| w == ["-k", "bt"]));
    }

    #[test]
    fn parse_objc_exception_transcript() {
        // Captured verbatim from `lldb -b -Q` against a raising binary.
        let t = "Process 67090 stopped\n\
* thread #1, queue = 'com.apple.main-thread', stop reason = hit Objective-C exception\n\
@@SWEETPAD_EXC@@\nMyExc\n\n@@SWEETPAD_REASON@@\nboom 42\n\n@@SWEETPAD_BT@@\n\
* thread #1, stop reason = hit Objective-C exception\n  \
* frame #0: 0x0001 libobjc.A.dylib`objc_exception_throw\n    \
frame #1: 0x0002 CoreFoundation`+[NSException raise:format:] + 128\n\
@@SWEETPAD_END@@\nProcess 67090 exited with status = 9 (0x00000009) killed\n";
        let o = parse_diagnose(t, false);
        assert_eq!(o.pid, Some(67090));
        assert!(o.stopped());
        assert_eq!(o.stop_reason.as_deref(), Some("hit Objective-C exception"));
        assert_eq!(o.exception_name.as_deref(), Some("MyExc"));
        assert_eq!(o.exception_reason.as_deref(), Some("boom 42"));
        assert_eq!(o.signal, None);
        assert_eq!(o.exit_status, None); // killed by us, not a real exit
        assert_eq!(o.backtrace.len(), 2);
        assert!(o.backtrace[0].contains("objc_exception_throw"));
        assert!(o.chain_complete);
    }

    #[test]
    fn a_run_still_going_names_no_pid_from_the_apps_own_log() {
        // Captured from a `diagnose --mac` that timed out: lldb had not
        // returned from `run`, and the app's log lines carry its pid in their
        // own prefix.
        let t = "Current executable set to '/dd/App.app/Contents/MacOS/App' (arm64).\n\
Breakpoint 1: where = libobjc.A.dylib`objc_exception_throw, address = 0x01\n\
2026-09-26 20:19:01.084636+0200 App[67475:20392328] [Connection] Unable to re-register with \
Process Instance Registry, error: Error Domain=NSCocoaErrorDomain Code=4097\r\n";
        assert_eq!(parse_diagnose(t, false).pid, None);
    }

    /// A real `app diagnose` lldb transcript from `fixtures/diagnose`: the CI
    /// fixture app, given launch-argument crash hooks, on macOS and on the
    /// iPhone 17 simulator, and a Swift probe built with `-O`, with the
    /// machine's paths globbed.
    fn diagnose_fixture(name: &str) -> String {
        let path = format!(
            "{}/fixtures/diagnose/{name}.txt",
            env!("CARGO_MANIFEST_DIR")
        );
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
    }

    #[test]
    fn the_crash_path_runs_as_on_crash_commands() {
        let on = |flag: &str, args: &[String]| -> Vec<String> {
            args.windows(2)
                .filter(|w| w[0] == flag)
                .map(|w| w[1].clone())
                .collect()
        };
        let tail = [
            "script print('@@SWEETPAD_BT@@')",
            "bt",
            "script print('@@SWEETPAD_END@@')",
            "process kill",
            "quit",
        ];
        for kind in ["mac", "sim"] {
            let args = plan_args(kind);
            // A crash ends the `-o` chain after the start verb, so the
            // backtrace and the kill it needs are the `-k` commands.
            assert_eq!(on("-k", &args), tail, "{kind}");
            // An Objective-C throw is a breakpoint, which the chain goes on
            // from: the exception, then the same backtrace and kill, each
            // command that needs a process guarded for a clean exit.
            let one_line = on("-o", &args);
            assert_eq!(
                one_line,
                [
                    "breakpoint set -n objc_exception_throw",
                    if kind == "mac" { "run" } else { "continue" },
                    "script print('@@SWEETPAD_EXC@@')",
                    &when_stopped("po (id)[(id)$arg1 name]"),
                    "script print('@@SWEETPAD_REASON@@')",
                    &when_stopped("po (id)[(id)$arg1 reason]"),
                    "script print('@@SWEETPAD_BT@@')",
                    &when_stopped("bt"),
                    "script print('@@SWEETPAD_END@@')",
                    &when_stopped("process kill"),
                    "quit",
                ],
                "{kind}"
            );
        }
    }

    #[test]
    fn a_guarded_command_runs_only_on_a_stopped_process() {
        assert_eq!(
            when_stopped("bt"),
            "script lldb.debugger.HandleCommand(\"bt\") \
             if lldb.process.GetState() == lldb.eStateStopped else None"
        );
    }

    #[test]
    fn a_crash_reports_the_backtrace_the_on_crash_commands_print() {
        let cases = [
            (
                "mac-segv",
                false,
                "EXC_BAD_ACCESS (code=1, address=0x10)",
                "crashed with SIGSEGV: a bad memory access at 0x10 (EXC_BAD_ACCESS)",
                "sweetpadCrashHook() at SweetpadCIApp.swift:10:19",
            ),
            (
                "sim-segv",
                true,
                "EXC_BAD_ACCESS (code=1, address=0x10)",
                "crashed with SIGSEGV: a bad memory access at 0x10 (EXC_BAD_ACCESS)",
                "sweetpadCrashHook() at SweetpadCIApp.swift:10:19",
            ),
            (
                "mac-swift-fatal",
                false,
                "Fatal error: diagnose probe",
                "crashed with SIGTRAP: Swift fatal error \"diagnose probe\"",
                "_swift_runtime_on_report",
            ),
            (
                "sim-swift-fatal",
                true,
                "Fatal error: diagnose probe",
                "crashed with SIGTRAP: Swift fatal error \"diagnose probe\"",
                "_swift_runtime_on_report",
            ),
            (
                "mac-swift-trap-optimized",
                false,
                "Swift runtime failure: Index out of range",
                "crashed with SIGTRAP: Swift fatal error \"Index out of range\"",
                "Swift runtime failure: Index out of range",
            ),
        ];
        for (name, attached, stop, verdict, first_frame) in cases {
            let t = diagnose_fixture(name);
            // Nothing after the start verb in the `-o` chain ran.
            assert!(!t.contains(SENTINEL_EXC), "{name}");
            let o = parse_diagnose(&t, attached);
            assert!(o.stopped(), "{name}");
            assert_eq!(o.stop_reason.as_deref(), Some(stop), "{name}");
            assert_eq!(o.exit_status, None, "{name}: killed by us, not an exit");
            assert_eq!(o.exception_name, None, "{name}");
            assert!(
                o.backtrace[0].contains(first_frame),
                "{name}: {:?}",
                o.backtrace
            );
            assert!(
                o.backtrace.last().unwrap().contains("dyld`start"),
                "{name}: {:?}",
                o.backtrace
            );
            let json = diagnose_report(o, &t).json();
            assert_eq!(json["verdict"], verdict, "{name}");
        }
    }

    #[test]
    fn the_simulator_attach_stop_is_not_the_result() {
        // Attaching to the suspended app stops it with SIGSTOP before the
        // `continue`, and lldb reports that stop like any other.
        let t = diagnose_fixture("sim-segv");
        assert!(t.starts_with("Process 42569 stopped\n* thread #1, stop reason = signal SIGSTOP"));
        let o = parse_diagnose(&t, true);
        assert_eq!(o.pid, Some(42569));
        assert_eq!(o.signal.as_deref(), Some("SIGSEGV"));

        // A launch lldb owns has no attach stop to skip.
        let o = parse_diagnose(&t, false);
        assert_eq!(o.stop_reason.as_deref(), Some("signal SIGSTOP"));
    }

    #[test]
    fn a_clean_exit_skips_the_commands_that_need_a_process() {
        // After a clean exit the guarded commands do nothing, so the chain
        // runs to its end with only the sentinels and no lldb error.
        for (name, attached, pid) in [
            ("mac-clean-exit", false, 70991),
            ("sim-clean-exit", true, 71718),
        ] {
            let t = diagnose_fixture(name);
            assert!(t.contains(SENTINEL_END), "{name}");
            assert!(!t.contains("error:"), "{name}");
            let o = parse_diagnose(&t, attached);
            assert_eq!(o.pid, Some(pid), "{name}");
            assert!(!o.stopped(), "{name}");
            assert_eq!(o.exit_status, Some(0), "{name}");
            assert_eq!(o.exception_name, None, "{name}");
            assert!(o.backtrace.is_empty(), "{name}");
            assert_eq!(
                diagnose_report(o, &t).verdict(),
                "exited cleanly (status 0) — no exception or crash observed",
                "{name}"
            );
        }
    }

    #[test]
    fn a_timed_out_run_reports_no_stop() {
        // lldb is killed while `run` or `continue` still blocks: the
        // transcript ends before any stop of the app's own.
        for (name, attached, pid) in [
            ("mac-timeout", false, None),
            ("sim-timeout", true, Some(42942)),
        ] {
            let t = diagnose_fixture(name);
            let o = parse_diagnose(&t, attached);
            assert_eq!(o.pid, pid, "{name}");
            assert!(!o.stopped(), "{name}");
            assert_eq!(o.signal, None, "{name}");
            assert_eq!(o.exit_status, None, "{name}");
            let report = DiagnoseReport {
                timed_out: true,
                lldb_status: None,
                ..diagnose_report(o, &t)
            };
            let json = report.json();
            assert_eq!(json["stopped"], false, "{name}");
            assert_eq!(
                json["verdict"],
                "no exception or crash within 30s — the app was still running and has been killed",
                "{name}"
            );
        }
    }

    /// The head of a transcript `app diagnose`'s lldb chain printed for a C
    /// program on arm64 that stops with `stop_line`, captured verbatim but
    /// for the program's path.
    fn mach_stop_transcript(stop_line: &str) -> String {
        format!(
            "Current executable set to '/tmp/crash' (arm64).\n\
Breakpoint 1: no locations (pending).\n\
WARNING:  Unable to resolve breakpoint to any actual locations.\n\
1 location added to breakpoint 1\n\
Process 43073 launched: '/tmp/crash' (arm64)\n\
Process 43073 stopped\n\
* thread #1, queue = 'com.apple.main-thread', stop reason = {stop_line}\n      \
frame #0: 0x00000001000004d0 crash`main(argc=2, argv=0x000000016fdfea20) at crash.c:11:56\n\
Target 0: (crash) stopped.\n"
        )
    }

    fn diagnose_report(outcome: DiagnoseOutcome, transcript: &str) -> DiagnoseReport {
        DiagnoseReport {
            target: "macos",
            bundle_id: "com.example.App".into(),
            pid: outcome.pid,
            timed_out: false,
            timeout_secs: 30,
            lldb_status: Some(0),
            outcome,
            transcript: transcript.into(),
        }
    }

    /// lldb's exit code and whether its chain reached the closing sentinel
    /// are in the JSON beside the transcript. A crash, an Objective-C throw
    /// and a clean exit all run the chain to its end; a timeout kills lldb
    /// first, and a failed attach ends the chain before it starts, which the
    /// verdict says instead of "no stop observed".
    #[test]
    fn the_report_says_whether_lldbs_chain_ran_to_its_end() {
        for name in [
            "mac-segv",
            "sim-segv",
            "mac-swift-fatal",
            "sim-swift-fatal",
            "mac-swift-trap-optimized",
            "mac-clean-exit",
            "sim-clean-exit",
        ] {
            let t = diagnose_fixture(name);
            let json = diagnose_report(parse_diagnose(&t, name.starts_with("sim")), &t).json();
            assert_eq!(json["chainComplete"], true, "{name}");
            assert_eq!(json["lldbStatus"], 0, "{name}");
        }

        for name in ["mac-timeout", "sim-timeout"] {
            let t = diagnose_fixture(name);
            let report = DiagnoseReport {
                timed_out: true,
                lldb_status: None,
                ..diagnose_report(parse_diagnose(&t, name.starts_with("sim")), &t)
            };
            let json = report.json();
            assert_eq!(json["chainComplete"], false, "{name}");
            assert_eq!(json["lldbStatus"], serde_json::Value::Null, "{name}");
        }

        // Captured from the simulator chain attaching to a pid that had gone.
        let t = diagnose_fixture("sim-attach-failed");
        let report = DiagnoseReport {
            lldb_status: Some(1),
            ..diagnose_report(parse_diagnose(&t, true), &t)
        };
        let json = report.json();
        assert_eq!(json["chainComplete"], false);
        assert_eq!(json["lldbStatus"], 1);
        assert_eq!(json["stopped"], false);
        assert_eq!(
            json["verdict"],
            "lldb stopped partway with status 1: attach failed: no such process"
        );

        // A chain that stopped with no error line still says so.
        let report = DiagnoseReport {
            lldb_status: Some(1),
            ..diagnose_report(parse_diagnose("", true), "")
        };
        assert_eq!(report.verdict(), "lldb stopped partway with status 1");
    }

    /// lldb reports a crash on Apple platforms as the Mach exception, before
    /// the kernel turns it into a signal, so the stop reads `EXC_BAD_ACCESS
    /// (code=1, address=0x10)` rather than `signal SIGSEGV`. The report names
    /// the signal the app dies of and says what happened in words, and the
    /// raw stop reason stays beside them.
    #[test]
    fn a_mach_exception_stop_reads_as_its_signal() {
        // Captured with `*(volatile int *)0x10 = 1`, a write to read-only
        // memory, `__builtin_trap()`, and `.inst 0x00000000`.
        let cases = [
            (
                "EXC_BAD_ACCESS (code=1, address=0x10)",
                "SIGSEGV",
                "crashed with SIGSEGV: a bad memory access at 0x10 (EXC_BAD_ACCESS)",
            ),
            (
                "EXC_BAD_ACCESS (code=2, address=0x10001c000)",
                "SIGBUS",
                "crashed with SIGBUS: a bad memory access at 0x10001c000 (EXC_BAD_ACCESS)",
            ),
            (
                "EXC_BREAKPOINT (code=1, subcode=0x100000538)",
                "SIGTRAP",
                "crashed with SIGTRAP: a trap instruction, the way a failed Swift check or \
                 fatalError stops the app (EXC_BREAKPOINT)",
            ),
            (
                "EXC_BAD_INSTRUCTION (code=1, subcode=0x0)",
                "SIGILL",
                "crashed with SIGILL: an illegal instruction (EXC_BAD_INSTRUCTION)",
            ),
        ];
        for (stop, signal, verdict) in cases {
            let t = mach_stop_transcript(stop);
            let o = parse_diagnose(&t, false);
            assert_eq!(o.pid, Some(43073), "{stop}");
            assert!(o.stopped(), "{stop}");
            assert_eq!(o.stop_reason.as_deref(), Some(stop));
            assert_eq!(o.signal.as_deref(), Some(signal), "{stop}");
            assert_eq!(o.exception_name, None, "{stop}");
            let json = diagnose_report(o, &t).json();
            assert_eq!(json["signal"], signal, "{stop}");
            assert_eq!(json["verdict"], verdict, "{stop}");
            assert_eq!(json["stopReason"], stop, "{stop}");
            assert_eq!(json["transcript"], t.as_str(), "{stop}");
        }

        // Intel names its codes: a general protection fault is SIGSEGV, and
        // a divide error is SIGFPE.
        let gp = mach_fault("EXC_BAD_ACCESS (code=EXC_I386_GPFLT)").unwrap();
        assert_eq!(gp.signal, Some("SIGSEGV"));
        assert_eq!(gp.what, "a bad memory access");
        let div = mach_fault("EXC_ARITHMETIC (code=EXC_I386_DIV, subcode=0x0)").unwrap();
        assert_eq!(div.signal, Some("SIGFPE"));

        // A signal lldb stopped on is not a Mach exception, and an exception
        // with no settled reading keeps its raw text as the verdict.
        assert_eq!(mach_fault("signal SIGABRT"), None);
        assert_eq!(mach_fault("hit Objective-C exception"), None);
        let t = mach_stop_transcript("EXC_GUARD (code=0x1, subcode=0x2)");
        let o = parse_diagnose(&t, false);
        assert_eq!(o.signal, None);
        assert_eq!(
            diagnose_report(o, &t).verdict(),
            "EXC_GUARD (code=0x1, subcode=0x2)"
        );
    }

    // `codesign -d --entitlements - --xml` on a `project new --platform macos`
    // build as scaffolded, with the App Sandbox turned on, and re-signed with
    // an App Group.
    const STOCK_ENTITLEMENTS: &str = r#"<?xml version="1.0" encoding="UTF-8"?><!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "https://www.apple.com/DTDs/PropertyList-1.0.dtd"><plist version="1.0"><dict><key>com.apple.security.get-task-allow</key><true/></dict></plist>"#;
    const SANDBOXED_ENTITLEMENTS: &str = r#"<?xml version="1.0" encoding="UTF-8"?><!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "https://www.apple.com/DTDs/PropertyList-1.0.dtd"><plist version="1.0"><dict><key>com.apple.security.app-sandbox</key><true/><key>com.apple.security.get-task-allow</key><true/></dict></plist>"#;
    const GROUP_ENTITLEMENTS: &str = r#"<?xml version="1.0" encoding="UTF-8"?><!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "https://www.apple.com/DTDs/PropertyList-1.0.dtd"><plist version="1.0"><dict><key>com.apple.security.app-sandbox</key><true/><key>com.apple.security.application-groups</key><array><string>group.com.example.ContainerProbe.shared</string></array></dict></plist>"#;

    #[test]
    fn entitlements_read_the_sandbox_app_groups_and_debuggability_codesign_reports() {
        assert_eq!(
            parse_entitlements(STOCK_ENTITLEMENTS),
            MacEntitlements {
                debuggable: true,
                ..MacEntitlements::default()
            }
        );
        assert_eq!(
            parse_entitlements(SANDBOXED_ENTITLEMENTS),
            MacEntitlements {
                sandboxed: true,
                groups: Vec::new(),
                debuggable: true,
            }
        );
        assert_eq!(
            parse_entitlements(GROUP_ENTITLEMENTS),
            MacEntitlements {
                sandboxed: true,
                groups: vec!["group.com.example.ContainerProbe.shared".to_string()],
                debuggable: false,
            }
        );
        // An unsigned product prints nothing, and '<false/>' grants nothing.
        assert_eq!(parse_entitlements(""), MacEntitlements::default());
        assert!(
            !parse_entitlements(
                "<plist><dict><key>com.apple.security.app-sandbox</key><false/></dict></plist>"
            )
            .sandboxed
        );
    }

    #[test]
    fn a_sandboxed_mac_apps_data_container_is_under_library_containers() {
        let sandboxed = parse_entitlements(SANDBOXED_ENTITLEMENTS);
        assert_eq!(
            mac_data_container(Path::new("/Users/someone"), "com.example.App", &sandboxed).unwrap(),
            Path::new("/Users/someone/Library/Containers/com.example.App/Data")
        );
    }

    #[test]
    fn an_unsandboxed_mac_app_has_no_data_container() {
        let err = mac_data_container(
            Path::new("/Users/someone"),
            "com.example.App",
            &parse_entitlements(STOCK_ENTITLEMENTS),
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("com.example.App isn't sandboxed"), "{err}");
        assert!(err.contains("com.apple.security.app-sandbox"), "{err}");
        // No guess at where an unsandboxed app might keep its files.
        assert!(!err.contains("Application Support"), "{err}");
    }

    #[test]
    fn mac_app_groups_map_to_group_containers_without_needing_the_sandbox() {
        let entitlements = MacEntitlements {
            sandboxed: false,
            groups: vec![
                "group.com.example.shared".to_string(),
                "ABCDE12345.com.example.team".to_string(),
            ],
            debuggable: false,
        };
        assert_eq!(
            mac_group_containers(Path::new("/Users/someone"), &entitlements),
            vec![
                (
                    "group.com.example.shared".to_string(),
                    "/Users/someone/Library/Group Containers/group.com.example.shared".to_string()
                ),
                (
                    "ABCDE12345.com.example.team".to_string(),
                    "/Users/someone/Library/Group Containers/ABCDE12345.com.example.team"
                        .to_string()
                ),
            ]
        );
        assert!(
            mac_group_containers(Path::new("/Users/someone"), &MacEntitlements::default())
                .is_empty()
        );
    }

    #[test]
    fn a_device_container_error_names_the_devicectl_copy() {
        let err = device_container_error(Some("00008110-000A1B2C3D4E5F60"), "com.example.App")
            .to_string();
        assert!(err.contains("aren't on this Mac"), "{err}");
        assert!(err.contains("xcrun devicectl device copy to"), "{err}");
        assert!(err.contains("--device 00008110-000A1B2C3D4E5F60"), "{err}");
        assert!(err.contains("--domain-identifier com.example.App"), "{err}");
        // Backticks render literally in a terminal.
        assert!(!err.contains('`'), "{err}");
    }

    #[test]
    fn container_json_carries_the_path_or_the_groups() {
        let data = ContainerReport {
            kind: ContainerKind::Data,
            bundle_id: "dev.sweetpad.ci.app".to_string(),
            destination: "platform=iOS Simulator,id=AAAA".to_string(),
            found: ContainerPaths::One("/sim/Data/Application/1234".to_string()),
        };
        assert_eq!(
            data.json(),
            serde_json::json!({
                "path": "/sim/Data/Application/1234",
                "kind": "data",
                "bundleId": "dev.sweetpad.ci.app",
                "destination": "platform=iOS Simulator,id=AAAA",
            })
        );

        let groups = ContainerReport {
            kind: ContainerKind::Groups,
            bundle_id: "dev.sweetpad.ci.app".to_string(),
            destination: "platform=iOS Simulator,id=AAAA".to_string(),
            found: ContainerPaths::Groups(vec![(
                "group.dev.sweetpad.ci.shared".to_string(),
                "/sim/Shared/AppGroup/5678".to_string(),
            )]),
        };
        assert_eq!(
            groups.json(),
            serde_json::json!({
                "groups": [{ "id": "group.dev.sweetpad.ci.shared", "path": "/sim/Shared/AppGroup/5678" }],
                "kind": "groups",
                "bundleId": "dev.sweetpad.ci.app",
                "destination": "platform=iOS Simulator,id=AAAA",
            })
        );
    }

    /// A context aimed at `project` by `--project`, with no config and no
    /// recorded state, so every verb falls through to the resolved build target.
    fn project_ctx(project: &Path) -> Context {
        let global = crate::cli::GlobalArgs {
            chdir: None,
            developer_dir: None,
            output: None,
            json: false,
            non_interactive: true,
            no_color: true,
            verbose: false,
            quiet: false,
            gh_annotations: false,
        };
        let out = Output::new(&global);
        Context {
            global,
            targeting: crate::cli::Targeting {
                project: Some(project.to_path_buf()),
                ..crate::cli::Targeting::default()
            },
            config: crate::cli::config::Config::default(),
            state: crate::cli::state::State::default(),
            out,
            project_toml: std::cell::OnceCell::new(),
            root_toml: std::cell::OnceCell::new(),
            stale_checked: std::cell::OnceCell::new(),
            derived_data_path: std::cell::RefCell::new(None),
        }
    }

    /// The verbs that find an already-built product read the project's
    /// `[xcodebuild] args` before they plan, as `build` does. A file `build`
    /// refuses is refused here too, rather than these verbs quietly looking in
    /// the default DerivedData for a product the build would put elsewhere.
    #[test]
    fn the_verbs_that_find_a_built_product_read_the_projects_xcodebuild_args() {
        let dir = TempDir::new("sweetpad-app-configured");
        let project = dir.join("App.xcodeproj");
        std::fs::create_dir_all(&project).unwrap();
        std::fs::write(
            dir.join("sweetpad.toml"),
            "[xcodebuild]\nargs = [\"-derivedDataPath\", \"dd\"]\n",
        )
        .unwrap();

        let refused = |verb: &str, err: Option<CliError>| {
            let err = err.unwrap_or_else(|| panic!("{verb} planned past a refused sweetpad.toml"));
            assert!(
                err.to_string()
                    .contains("sweetpad.toml: '-derivedDataPath' in [xcodebuild] args"),
                "{verb}: {err}"
            );
        };
        let stage = StageTargetArgs::default();
        let launch = LaunchArgs::default();
        for (verb, kind) in [
            ("launch", Stage::Launch),
            ("uninstall", Stage::Uninstall),
            ("stop", Stage::Stop),
        ] {
            let result = simple(&mut project_ctx(&project), kind, &launch, &stage, &[]);
            refused(verb, result.err());
        }
        let result = simple_logs(
            &mut project_ctx(&project),
            &stage,
            &LogFilterArgs::default(),
        );
        refused("logs", result.err());
        let result = container(&mut project_ctx(&project), &stage, ContainerKind::Data);
        refused("container", result.err());
        let result = screenshot(
            &mut project_ctx(&project),
            &ScreenshotArgs {
                target: crate::cli::BuildTargetArgs::default(),
                output_file: None,
                window: None,
                pid: None,
                clipboard: false,
            },
        );
        refused("screenshot", result.err());
        let result = sample(
            &mut project_ctx(&project),
            &SampleArgs {
                target: crate::cli::BuildTargetArgs::default(),
                seconds: 3,
                output_file: None,
                pid: None,
            },
        );
        refused("sample", result.err());
        let result = resolve_ui_app(&mut project_ctx(&project), None);
        refused("ui", result.err());
    }

    /// Targeting flags that name the recorded launch keep it: after 'app
    /// launch --mac --derived-data-path dd', 'app ui click --scheme AppMac
    /// --on mac' has to find the app that launch started, which a fresh resolve
    /// would look for in the default DerivedData. Flags that name anything
    /// else yield to the resolve.
    #[test]
    fn targeting_flags_that_agree_with_the_recorded_launch_keep_it() {
        let dir = TempDir::new("sweetpad-app-record");
        let project = dir.join("App.xcodeproj");
        std::fs::create_dir_all(&project).unwrap();
        let mac = LastLaunchedApp {
            kind: "macos".into(),
            app_path: "/work/dd/Build/Products/Debug/AppMac.app".into(),
            bundle_identifier: "com.example.mac".into(),
            executable_name: Some("AppMac".into()),
            scheme: Some("AppMac".into()),
            configuration: Some("Debug".into()),
            destination: Some("platform=macOS".into()),
            ..LastLaunchedApp::default()
        };
        let sim = LastLaunchedApp {
            kind: "simulator".into(),
            app_path: "/dd/App.app".into(),
            bundle_identifier: "com.example.app".into(),
            simulator_udid: Some("AAAA-1111".into()),
            scheme: Some("App".into()),
            configuration: Some("Debug".into()),
            destination: Some("platform=iOS Simulator,id=AAAA-1111".into()),
            ..LastLaunchedApp::default()
        };
        let matches = |record: &LastLaunchedApp,
                       targeting: crate::cli::Targeting,
                       stage: &StageTargetArgs| {
            let mut ctx = project_ctx(&project);
            let key = resolve::container(&ctx).unwrap().key();
            ctx.state.project_mut(&key).last_launched_app = Some(record.clone());
            ctx.targeting = crate::cli::Targeting {
                project: Some(project.clone()),
                ..targeting
            };
            matching_last_launch(&ctx, stage).is_some()
        };
        let flags = |scheme: Option<&str>, on: Option<&str>| crate::cli::Targeting {
            scheme: scheme.map(str::to_string),
            on: on.map(str::to_string),
            ..crate::cli::Targeting::default()
        };
        let none = StageTargetArgs::default();
        let mac_flag = StageTargetArgs {
            mac: true,
            ..StageTargetArgs::default()
        };

        // No flags, and flags that name the recorded launch, keep it.
        assert!(matches(&mac, flags(None, None), &none));
        assert!(matches(&mac, flags(Some("AppMac"), Some("mac")), &none));
        assert!(matches(&mac, flags(Some("AppMac"), None), &mac_flag));
        assert!(matches(
            &mac,
            crate::cli::Targeting {
                configuration: Some("Debug".into()),
                destination: Some("platform=macOS".into()),
                ..crate::cli::Targeting::default()
            },
            &none
        ));
        // A simulator named by its UDID needs no simulator list.
        assert!(matches(&sim, flags(Some("App"), Some("aaaa-1111")), &none));

        // Another scheme, configuration, or kind of destination is another app.
        assert!(!matches(&mac, flags(Some("Other"), Some("mac")), &none));
        assert!(!matches(
            &mac,
            crate::cli::Targeting {
                configuration: Some("Release".into()),
                ..crate::cli::Targeting::default()
            },
            &none
        ));
        assert!(!matches(&sim, flags(None, Some("mac")), &none));
        assert!(!matches(&sim, flags(None, None), &mac_flag));
        assert!(!matches(
            &mac,
            flags(None, None),
            &StageTargetArgs {
                device: true,
                ..StageTargetArgs::default()
            }
        ));
        // A record kept before the scheme was can't answer a typed one.
        let unscoped = LastLaunchedApp {
            scheme: None,
            ..mac.clone()
        };
        assert!(matches(&unscoped, flags(None, Some("mac")), &none));
        assert!(!matches(
            &unscoped,
            flags(Some("AppMac"), Some("mac")),
            &none
        ));
    }

    /// A hint's command carries the project and target flags that found the
    /// app, so running it as printed reaches the same one. The destination is
    /// the hint's own, and a value the shell would split is quoted without
    /// closing the single quotes around the whole command.
    #[test]
    fn a_follow_up_command_carries_the_flags_that_found_the_app() {
        let mut ctx = project_ctx(Path::new("ios/App.xcodeproj"));
        assert_eq!(
            follow_up(&ctx, "app install", &["--on", "AAAA-1111"]),
            "'sweetpad app install --project ios/App.xcodeproj --on AAAA-1111'"
        );

        ctx.global.chdir = Some("My Apps".into());
        ctx.targeting.scheme = Some("My App".into());
        ctx.targeting.configuration = Some("Release".into());
        ctx.targeting.sdk = Some("iphonesimulator".into());
        ctx.targeting.on = Some("iPhone 17".into());
        ctx.targeting.destination = Some("platform=iOS Simulator,name=iPhone 17".into());
        assert_eq!(
            follow_up(&ctx, "build", &["--on", "mac"]),
            "'sweetpad -C \"My Apps\" build --project ios/App.xcodeproj --scheme \"My App\" \
             --configuration Release --sdk iphonesimulator --on mac'"
        );
        // A verb that reads the last run back takes the project, which picks
        // the result bundle, and refuses the rest.
        assert_eq!(
            read_back_follow_up(&ctx, "test attachments", &["--only-testing", "T/C/t(n:)"]),
            "'sweetpad -C \"My Apps\" test attachments --project ios/App.xcodeproj \
             --only-testing \"T/C/t(n:)\"'"
        );

        ctx.targeting = crate::cli::Targeting::default();
        ctx.global.chdir = None;
        assert_eq!(
            follow_up(&ctx, "app diagnose", &["--mac"]),
            "'sweetpad app diagnose --mac'"
        );
        assert_eq!(hint_quote("a\"b$c"), "\"a\\\"b\\$c\"");
        assert_eq!(hint_quote(""), "\"\"");
    }

    /// `app ui`'s re-run hint names the app the failing verb drove: the pid it
    /// was given, else the project, target and destination flags.
    #[test]
    fn a_ui_rerun_hint_keeps_the_pid_and_the_targeting_flags() {
        let mut ctx = project_ctx(Path::new("App.xcodeproj"));
        assert_eq!(
            ui_tree_command(&ctx, Some(4242)),
            "'sweetpad app ui tree --project App.xcodeproj --pid 4242'"
        );
        ctx.targeting.scheme = Some("AppMac".into());
        ctx.targeting.on = Some("mac".into());
        assert_eq!(
            ui_tree_command(&ctx, None),
            "'sweetpad app ui tree --project App.xcodeproj --scheme AppMac --on mac'"
        );
        ctx.targeting.on = None;
        ctx.targeting.destination = Some("platform=macOS".into());
        assert_eq!(
            ui_tree_command(&ctx, None),
            "'sweetpad app ui tree --project App.xcodeproj --scheme AppMac --destination \
             platform=macOS'"
        );
    }

    /// AppKit's note opens the message after the log prefix; the same words
    /// anywhere else in a line are the app's.
    #[test]
    fn the_persistence_note_is_recognized_by_its_opening() {
        assert!(is_persistence_note(
            "2026-09-27 00:01:39.396 SweetpadCIMac[34229:21532494] ApplePersistenceIgnoreState: \
             Existing state will not be touched. New state will be written to \
             /var/folders/wq/T/dev.sweetpad.ci.mac.savedState"
        ));
        assert!(is_persistence_note(
            "ApplePersistenceIgnoreState: Existing state will not be touched."
        ));
        assert!(!is_persistence_note(
            "2026-09-27 00:01:39.396 App[1:2] saw 'ApplePersistenceIgnoreState: Existing \
             state will not be touched' in the log"
        ));
        assert!(!is_persistence_note("hello from print()"));
    }

    /// The injection client's line when the hot session's server closes,
    /// captured from 'run --hot --mac' then 'q'. Only a read that got
    /// nothing is the connection ending.
    #[test]
    fn the_injection_clients_disconnect_line_is_sweetpads() {
        let quit = "2026-09-27 02:01:17.509 SweetpadB6RunMac[31397:22121620] [<InjectionNext: \
                    0x103323380> readInt:0x16d50dd94 length:4] error: 0 Operation not supported";
        assert!(is_injection_disconnect(quit));
        let own = OwnLines {
            injection_disconnect: true,
            ..OwnLines::default()
        };
        assert!(own.covers(quit));
        assert!(!OwnLines::default().covers(quit));

        assert!(!is_injection_disconnect(
            "2026-09-27 02:01:17.509 App[1:2] [<InjectionNext: 0x1> readInt:0x2 length:4] \
             error: 2 Operation not supported"
        ));
        assert!(!is_injection_disconnect(
            "2026-09-27 02:01:13.084 App[1:2] 🔥 Connecting to INJECTION_HOST setting 127.0.0.1"
        ));
        assert!(!is_injection_disconnect("hello from print()"));
    }

    /// A detached launch's header names the arguments the caller gave, and
    /// in a clause of its own the pair sweetpad added.
    #[test]
    fn a_captured_files_header_says_who_added_the_persistence_key() {
        let argv = |args: &[&str]| args.iter().map(|s| (*s).to_string()).collect::<Vec<_>>();
        assert_eq!(
            launch_header(
                "App",
                "12:00:00.000",
                &argv(&["-ApplePersistenceIgnoreState", "YES", "--flag"]),
                true
            ),
            "=== sweetpad launched App at 12:00:00.000 · args: --flag · sweetpad added: \
             -ApplePersistenceIgnoreState YES ==="
        );
        assert_eq!(
            launch_header(
                "App",
                "12:00:00.000",
                &argv(&["-ApplePersistenceIgnoreState", "YES"]),
                true
            ),
            "=== sweetpad launched App at 12:00:00.000 · sweetpad added: \
             -ApplePersistenceIgnoreState YES ==="
        );
        assert_eq!(
            launch_header(
                "App",
                "12:00:00.000",
                &argv(&["-ApplePersistenceIgnoreState", "YES"]),
                false
            ),
            "=== sweetpad launched App at 12:00:00.000 · args: -ApplePersistenceIgnoreState YES ==="
        );
        assert_eq!(
            launch_header("App", "12:00:00.000", &[], false),
            "=== sweetpad launched App at 12:00:00.000 ==="
        );
    }

    /// Reading a captured file back: the header is a separator, not one of
    /// the app's lines, and AppKit's note goes only when the header says
    /// sweetpad added the key.
    #[test]
    fn a_captured_file_reads_its_header_as_a_separator() {
        let note = "2026-09-27 00:01:39.396 App[1:2] ApplePersistenceIgnoreState: Existing state \
                    will not be touched. New state will be written to /tmp/x.savedState";
        let ours = launch_header(
            "App",
            "12:00:00.000",
            &IGNORE_PERSISTENCE.map(String::from),
            true,
        );
        let mut log = CapturedLog::default();
        assert_eq!(
            log.read(&ours),
            CapturedLine::Header(
                "── sweetpad launched App at 12:00:00.000 · sweetpad added: \
                 -ApplePersistenceIgnoreState YES ──"
                    .into()
            )
        );
        assert_eq!(log.read(note), CapturedLine::Own);
        assert_eq!(log.read("hello from print()"), CapturedLine::App);

        let theirs = launch_header(
            "App",
            "12:00:00.000",
            &IGNORE_PERSISTENCE.map(String::from),
            false,
        );
        let mut log = CapturedLog::default();
        assert!(matches!(log.read(&theirs), CapturedLine::Header(_)));
        assert_eq!(log.read(note), CapturedLine::App);

        // A file written before the header named sweetpad's clause.
        let mut log = CapturedLog::default();
        assert_eq!(
            log.read("=== sweetpad launched App at 12:00:00.000 — args: -ApplePersistenceIgnoreState YES ==="),
            CapturedLine::Header(
                "── sweetpad launched App at 12:00:00.000 — args: -ApplePersistenceIgnoreState YES ──"
                    .into()
            )
        );
        assert_eq!(log.read(note), CapturedLine::App);
    }

    /// An '--until' for the app's name matches the app's lines, not the
    /// header that names it.
    #[test]
    fn until_skips_the_captured_files_header() {
        let dir = crate::cli::testdir::TempDir::new("sweetpad-captured-header");
        let path = dir.join("captured.log");
        let header = launch_header("MyApp", "12:00:00.000", &[], false);
        for (body, sees) in [
            (format!("{header}\n"), false),
            (format!("{header}\nMyApp is ready\n"), true),
        ] {
            std::fs::write(&path, body).unwrap();
            let hit = Arc::new(AtomicBool::new(false));
            let watch = UntilWatch {
                text: "MyApp".to_string(),
                hit: Arc::clone(&hit),
                stream_pid: None,
            };
            // `stop` is already raised, so the tail reads to the end and returns.
            follow_console_file(&path, false, false, &AtomicBool::new(true), Some(&watch));
            assert_eq!(hit.load(Ordering::Relaxed), sees);
        }
    }

    /// A macOS launch skips AppKit's window restoration unless asked not to,
    /// and never sets the key twice or over a value someone else chose.
    #[test]
    fn a_mac_launch_ignores_persistent_state_unless_told_otherwise() {
        let argv = |args: &[&str]| args.iter().map(|s| (*s).to_string()).collect::<Vec<_>>();

        assert_eq!(
            mac_launch_args(&argv(&["-MyFlag", "YES"]), false),
            ["-ApplePersistenceIgnoreState", "YES", "-MyFlag", "YES"]
        );
        assert_eq!(
            mac_launch_args(&[], false),
            ["-ApplePersistenceIgnoreState", "YES"]
        );
        // '--restore-state' leaves the app to its own behavior.
        assert_eq!(
            mac_launch_args(&argv(&["-MyFlag", "YES"]), true),
            ["-MyFlag", "YES"]
        );
        // A value the scheme or the caller chose wins, whatever it is.
        let own = argv(&["-MyFlag", "YES", "-ApplePersistenceIgnoreState", "NO"]);
        assert_eq!(mac_launch_args(&own, false), own);
    }

    /// The scheme's launch rows go ahead of what this run typed, so a typed
    /// '--arg' comes last and a typed '--env' replaces the scheme's value.
    #[test]
    fn scheme_launch_settings_go_ahead_of_the_typed_ones() {
        let mut launch = LaunchArgs {
            args: vec!["-Typed".into(), "1".into()],
            env: vec!["SHARED=typed".into(), "OWN=1".into()],
            ..LaunchArgs::default()
        };
        merge_scheme_launch(
            &mut launch,
            sweetpad_lib::scheme::LaunchSettings {
                args: vec!["-Scheme".into(), "a b".into()],
                env: vec![
                    ("SHARED".into(), "scheme".into()),
                    ("URL".into(), "a=b".into()),
                ],
            },
        );
        assert_eq!(launch.args, ["-Scheme", "a b", "-Typed", "1"]);
        let env = launch.env_pairs("SIMCTL_CHILD_").unwrap();
        let resolved: std::collections::HashMap<_, _> = env.iter().cloned().collect();
        assert_eq!(resolved["SIMCTL_CHILD_SHARED"], "typed");
        assert_eq!(resolved["SIMCTL_CHILD_URL"], "a=b");
        assert_eq!(resolved["SIMCTL_CHILD_OWN"], "1");
    }

    /// Every launch leaves the app's stdout unbuffered, as Xcode's do, unless
    /// the scheme or an '--env' says otherwise.
    #[test]
    fn launches_leave_stdout_unbuffered_unless_told_otherwise() {
        let resolved = |env: &[&str]| {
            let mut launch = LaunchArgs {
                env: env.iter().map(|e| (*e).to_string()).collect(),
                ..LaunchArgs::default()
            };
            add_xcode_launch_env(&mut launch);
            let pairs = launch.env_pairs("").unwrap();
            pairs
                .into_iter()
                .collect::<std::collections::HashMap<_, _>>()
        };
        assert_eq!(resolved(&[])["NSUnbufferedIO"], "YES");
        assert_eq!(resolved(&["NSUnbufferedIO=NO"])["NSUnbufferedIO"], "NO");
    }

    /// '--restore-state' belongs to every verb that launches the app.
    #[test]
    fn restore_state_is_a_flag_of_the_verbs_that_launch() {
        use clap::Parser;

        let launch = |argv: &[&str]| -> Option<LaunchArgs> {
            let cli = crate::cli::Cli::try_parse_from(argv).ok()?;
            match cli.resource? {
                crate::cli::Resource::Run(args) => Some(args.launch),
                crate::cli::Resource::App { action } => match action? {
                    Action::Run(args) => Some(args.launch),
                    Action::Launch { launch, .. }
                    | Action::Debug { launch, .. }
                    | Action::Diagnose { launch, .. } => Some(launch),
                    _ => None,
                },
                _ => None,
            }
        };
        for verb in [
            &["run"][..],
            &["app", "run"],
            &["app", "launch"],
            &["app", "debug"],
            &["app", "diagnose"],
        ] {
            let argv: Vec<&str> = ["sweetpad"]
                .iter()
                .chain(verb)
                .chain(&["--mac", "--restore-state"])
                .copied()
                .collect();
            let parsed = launch(&argv).unwrap_or_else(|| panic!("{argv:?} rejected"));
            assert!(parsed.restore_state, "{argv:?}");
        }
        assert!(
            crate::cli::Cli::try_parse_from(["sweetpad", "app", "stop", "--restore-state"])
                .is_err()
        );
    }
}
