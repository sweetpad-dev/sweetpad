//! Which checkout is using which simulator (CLI_DESIGN §9z).
//!
//! Two coding agents, each in its own git worktree, used to land on the same
//! simulator: the second run replaced the first one's app halfway through. So
//! a command that puts something on a simulator records the checkout it runs
//! for, and a command from another checkout stops, waits or makes a second
//! simulator, as `--if-busy` says.
//!
//! There is no service. Each command reads and rewrites one file under the
//! state directory, serialized by a file lock. A running command is known by a
//! lock it holds until its process ends, however it ends, and an open app by
//! its process on this Mac. Nothing has to be given back for either to clear.

use std::collections::BTreeSet;
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::cli::resolve::Container;
use crate::cli::simctl::{self, Simulator};
use crate::cli::{CliError, Context, ErrorKind};

/// How long an open app's checkout has to go without a `sweetpad` command
/// before another may take its simulator over.
const QUIET_SECS: f64 = 10.0 * 60.0;

/// How long `--if-busy wait` waits.
const WAIT_LIMIT: Duration = Duration::from_secs(10 * 60);

/// How often a waiting command looks again.
const WAIT_POLL: Duration = Duration::from_secs(2);

/// How long a simulator sweetpad created may sit unused before the next
/// command that claims a simulator shuts it down, to free its memory.
const IDLE_SHUTDOWN_SECS: f64 = 60.0 * 60.0;

/// What to do when another checkout is using the simulator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum IfBusy {
    /// Wait until it's free, up to 10 minutes, then run
    Wait,
    /// Make a second simulator of the same model for this checkout, and keep using it
    Create,
    /// Use it anyway, once its checkout has been quiet for 10 minutes
    Take,
}

impl IfBusy {
    fn name(self) -> &'static str {
        match self {
            IfBusy::Wait => "wait",
            IfBusy::Create => "create",
            IfBusy::Take => "take",
        }
    }
}

/// `--if-busy`, on the verbs that put something on a simulator.
#[derive(Debug, Clone, Copy, Default, clap::Args)]
pub struct IfBusyArgs {
    /// When another checkout is using the simulator: 'wait' until it's free,
    /// 'create' a second one for this checkout, or 'take' it over. Without it,
    /// sweetpad asks in a terminal and stops with the choices elsewhere.
    #[arg(
        long = "if-busy",
        value_enum,
        value_name = "ACTION",
        env = "SWEETPAD_IF_BUSY",
        global = true
    )]
    pub if_busy: Option<IfBusy>,
}

/// `SWEETPAD_IF_BUSY`, where no flag is parsed to fold it in. A value the flag
/// would refuse reads as unset.
pub(crate) fn from_env() -> Option<IfBusy> {
    let value = std::env::var("SWEETPAD_IF_BUSY").ok()?;
    <IfBusy as clap::ValueEnum>::from_str(&value, false).ok()
}

/// What the flag, the environment and `sweetpad.toml` add up to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Policy {
    /// Nothing chosen: ask in a terminal, stop anywhere else.
    Ask,
    Do(IfBusy),
    /// `if_busy = "off"`: keep no track of who uses what.
    Off,
}

/// `container` is the command's project, `None` for a command that found none.
/// A verb without the flag still follows the environment, so `app logs` looks
/// where `run` went.
fn policy(ctx: &Context, container: Option<&Container>) -> Policy {
    if let Some(choice) = ctx.targeting.if_busy.or_else(from_env) {
        return Policy::Do(choice);
    }
    match container.and_then(|c| ctx.project_file(c).simulator.if_busy.as_deref()) {
        Some("wait") => Policy::Do(IfBusy::Wait),
        Some("create") => Policy::Do(IfBusy::Create),
        Some("take") => Policy::Do(IfBusy::Take),
        Some("off") => Policy::Off,
        // Any other value was warned about when the file loaded.
        _ => Policy::Ask,
    }
}

/// Whether this command goes to the usual simulator even where its checkout had
/// one created: by `take`, or because nothing is tracked.
fn on_the_usual_one(ctx: &Context) -> bool {
    matches!(
        policy(ctx, crate::cli::resolve::container_silently(ctx).as_ref()),
        Policy::Off | Policy::Do(IfBusy::Take)
    )
}

/// The values `[simulator] if_busy` takes.
pub(crate) const CONFIG_VALUES: [&str; 4] = ["wait", "create", "take", "off"];

/// One checkout's use of one simulator.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Use {
    udid: String,
    /// The simulator's name, for the messages.
    name: String,
    checkout: PathBuf,
    /// When this checkout's last `sweetpad` command ended, in epoch seconds,
    /// or started, for one still running.
    last_used: f64,
    /// Whether one of its commands opens an app, which then holds the
    /// simulator for as long as it stays open.
    app: bool,
    /// Its commands that put something on the simulator, which hold it.
    commands: Vec<Running>,
    /// The locks of its other running commands, like a build. They don't hold
    /// the simulator, but its checkout isn't quiet while one runs.
    active: Vec<String>,
}

/// A `sweetpad` command, alive for as long as it holds `lock`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Running {
    /// The name of its lock file in the store's directory.
    lock: String,
    /// What it is, e.g. `sweetpad test`.
    what: String,
    started: f64,
}

/// A simulator sweetpad created for a checkout, deleted once that is gone.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Created {
    udid: String,
    name: String,
    checkout: PathBuf,
    device_type: String,
    runtime: String,
    last_used: f64,
}

/// A command waiting for a simulator.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Waiter {
    udid: String,
    checkout: PathBuf,
    lock: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Records {
    uses: Vec<Use>,
    created: Vec<Created>,
    waiting: Vec<Waiter>,
}

/// Who has the simulator a command wants.
#[derive(Debug, Clone, PartialEq)]
struct Holder {
    checkout: PathBuf,
    last_used: f64,
    /// Its running command; `None` when only its app is open.
    command: Option<Running>,
    /// Whether it is running a command that doesn't use the simulator.
    active: bool,
}

impl Holder {
    /// The seconds until this may be taken over, 0 when it may be now, `None`
    /// while a command is running on it.
    fn takeable_in(&self, now: f64) -> Option<f64> {
        (self.command.is_none() && !self.active)
            .then(|| (self.last_used + QUIET_SECS - now).max(0.0))
    }

    fn takeable(&self, now: f64) -> bool {
        self.takeable_in(now) == Some(0.0)
    }

    /// Who is using the simulator `name` and since when, in one line.
    fn state(&self, name: &str, now: f64) -> String {
        let who = label(&self.checkout);
        let path = self.checkout.display();
        match &self.command {
            Some(c) => format!(
                "{name} is in use by {who}: '{}' started there {} ago ({path})",
                c.what,
                span(now - c.started)
            ),
            None if self.active => format!(
                "{name} is in use by {who}: its app is open, and a sweetpad command is running \
                 there ({path})"
            ),
            None => format!(
                "{name} is in use by {who}: its app is open, and its last sweetpad command was \
                 {} ago ({path})",
                span(now - self.last_used)
            ),
        }
    }

    /// The `holder` field of an error about a busy simulator.
    fn json(&self, now: f64) -> serde_json::Value {
        let idle = if self.active {
            0.0
        } else {
            now - self.last_used
        };
        serde_json::json!({
            "checkout": self.checkout,
            "command": self.command.as_ref().map(|c| &c.what),
            "idleSeconds": idle.max(0.0).floor(),
        })
    }
}

/// What a command asks to use.
#[derive(Debug, Clone)]
struct Claim<'a> {
    udid: &'a str,
    name: &'a str,
    checkout: &'a Path,
    app: bool,
    command: Running,
}

impl<'a> Claim<'a> {
    fn new(
        sim: &'a Simulator,
        checkout: &'a Path,
        request: &Request,
        lock: String,
        now: f64,
    ) -> Self {
        Self {
            udid: &sim.udid,
            name: &sim.name,
            checkout,
            app: request.app,
            command: Running {
                lock,
                what: request.what.to_string(),
                started: now,
            },
        }
    }
}

impl Records {
    /// Forget what has ended: commands whose process is gone, and uses with
    /// neither a command nor an open app left. `app_open` is `None` when the
    /// processes couldn't be listed, which ends nothing. An app whose checkout
    /// is `gone` holds nothing: nobody is left there to stop it. A command that
    /// was killed couldn't say when it [`ended`](Self::ended), so it counts as
    /// ending `now`.
    fn prune(
        &mut self,
        alive: &dyn Fn(&str) -> bool,
        app_open: &dyn Fn(&str) -> Option<bool>,
        gone: &dyn Fn(&Path) -> bool,
        now: f64,
    ) {
        let locks: BTreeSet<String> = self
            .uses
            .iter()
            .flat_map(|u| u.commands.iter().map(|c| &c.lock).chain(&u.active))
            .cloned()
            .collect();
        for lock in locks.iter().filter(|lock| !alive(lock)) {
            self.ended(lock, now);
        }
        for u in &mut self.uses {
            // A running command may not have opened its app yet.
            if u.app
                && u.commands.is_empty()
                && (gone(&u.checkout) || app_open(&u.udid) == Some(false))
            {
                u.app = false;
            }
        }
        self.uses.retain(|u| u.app || !u.commands.is_empty());
        self.waiting.retain(|w| alive(&w.lock));
    }

    /// Record that the command holding `lock` ended at `now`, which is when
    /// its checkout starts being quiet.
    fn ended(&mut self, lock: &str, now: f64) {
        for u in &mut self.uses {
            let before = u.commands.len() + u.active.len();
            u.commands.retain(|c| c.lock != lock);
            u.active.retain(|l| l != lock);
            if u.commands.len() + u.active.len() == before {
                continue;
            }
            u.last_used = now;
            for c in self.created.iter_mut().filter(|c| c.udid == u.udid) {
                c.last_used = now;
            }
        }
        self.waiting.retain(|w| w.lock != lock);
        self.uses.retain(|u| u.app || !u.commands.is_empty());
    }

    /// The other checkout using `udid`, one with a running command first.
    fn holder(&self, udid: &str, me: &Path) -> Option<Holder> {
        let others = || {
            self.uses
                .iter()
                .filter(|u| u.udid.eq_ignore_ascii_case(udid) && u.checkout != me)
        };
        others()
            .find(|u| !u.commands.is_empty())
            .or_else(|| others().max_by(|a, b| a.last_used.total_cmp(&b.last_used)))
            .map(|u| Holder {
                checkout: u.checkout.clone(),
                last_used: u.last_used,
                command: u.commands.last().cloned(),
                active: !u.active.is_empty(),
            })
    }

    /// Record `claim` as a use of its simulator.
    fn hold(&mut self, claim: &Claim, now: f64) {
        self.waiting.retain(|w| w.lock != claim.command.lock);
        for c in &mut self.created {
            if c.udid == claim.udid {
                c.last_used = now;
            }
        }
        let at = self
            .uses
            .iter()
            .position(|u| u.udid == claim.udid && u.checkout == claim.checkout)
            .unwrap_or_else(|| {
                self.uses.push(Use {
                    udid: claim.udid.to_string(),
                    checkout: claim.checkout.to_path_buf(),
                    ..Use::default()
                });
                self.uses.len() - 1
            });
        let u = &mut self.uses[at];
        u.name = claim.name.to_string();
        u.last_used = now;
        u.app |= claim.app;
        // `test --watch` claims again on every save.
        if !u.commands.iter().any(|c| c.lock == claim.command.lock) {
            u.commands.push(claim.command.clone());
        }
    }

    /// The simulator created for `me` of the same model and OS as `base`.
    fn created_for(&self, me: &Path, base: &Simulator) -> Option<&Created> {
        self.created.iter().find(|c| {
            c.checkout == me && c.device_type == base.device_type && c.runtime == base.runtime
        })
    }

    /// Created simulators whose checkout is gone and that nothing uses.
    fn orphans(&self, gone: &dyn Fn(&Path) -> bool) -> Vec<Created> {
        self.created
            .iter()
            .filter(|c| gone(&c.checkout) && !self.uses.iter().any(|u| u.udid == c.udid))
            .cloned()
            .collect()
    }

    /// Created simulators nothing has used for [`IDLE_SHUTDOWN_SECS`].
    fn idle(&self, now: f64) -> Vec<&Created> {
        self.created
            .iter()
            .filter(|c| now - c.last_used >= IDLE_SHUTDOWN_SECS)
            .filter(|c| !self.uses.iter().any(|u| u.udid == c.udid))
            .collect()
    }
}

/// The records on disk, in `<state>/sweetpad/simulators`.
struct Store {
    dir: PathBuf,
}

impl Store {
    fn open() -> Option<Self> {
        sweetpad_core::paths::sweetpad_state_dir().map(|d| Self {
            dir: d.join("simulators"),
        })
    }

    fn file(&self) -> PathBuf {
        self.dir.join("records.json")
    }

    /// The records as they are now. Every write replaces the file whole, so
    /// reading needs no lock.
    fn read(&self) -> std::io::Result<Records> {
        match std::fs::read_to_string(self.file()) {
            Ok(text) => Ok(serde_json::from_str(&text).unwrap_or_else(|_| {
                // Kept beside the new one: it names simulators to delete.
                let _ = std::fs::rename(self.file(), self.dir.join("records.json.bad"));
                Records::default()
            })),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Records::default()),
            Err(e) => Err(e),
        }
    }

    /// Run `f` on the records with every other `sweetpad` kept out, and write
    /// back what it changed.
    fn update<T>(&self, f: impl FnOnce(&mut Records) -> T) -> std::io::Result<T> {
        std::fs::create_dir_all(&self.dir)?;
        let lock = open_lock(&self.dir.join("lock"))?;
        // SAFETY: flock on a descriptor this function owns.
        while unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX) } != 0 {
            let e = std::io::Error::last_os_error();
            if e.kind() != std::io::ErrorKind::Interrupted {
                return Err(e);
            }
        }
        let before = self.read()?;
        let mut records = before.clone();
        let result = f(&mut records);
        if records != before {
            let tmp = self.dir.join("records.json.tmp");
            std::fs::write(&tmp, serde_json::to_vec_pretty(&records)?)?;
            std::fs::rename(&tmp, self.file())?;
        }
        Ok(result)
    }

    /// Whether the command that took the lock file `name` is still running.
    fn alive(&self, name: &str) -> bool {
        let path = self.dir.join(name);
        let Ok(file) = std::fs::File::open(&path) else {
            return false;
        };
        // SAFETY: flock on a descriptor this function owns.
        if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
            return true;
        }
        let _ = std::fs::remove_file(&path);
        false
    }

    /// Remove the lock files of commands that ended without recording a use,
    /// as one that stopped at a busy simulator does.
    fn sweep(&self) {
        for entry in std::fs::read_dir(&self.dir).into_iter().flatten().flatten() {
            let name = entry.file_name();
            if let Some(name) = name.to_str().filter(|n| n.starts_with("command-")) {
                self.alive(name);
            }
        }
    }

    /// A lock file only this process holds, and its name. Taken inside
    /// [`update`](Self::update), so nobody finds it unlocked.
    fn lock_command(&self) -> std::io::Result<(String, std::fs::File)> {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let name = format!(
            "command-{}-{}.lock",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        );
        let file = open_lock(&self.dir.join(&name))?;
        // SAFETY: flock on a descriptor this function owns.
        if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok((name, file))
    }
}

fn open_lock(path: &Path) -> std::io::Result<std::fs::File> {
    std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
}

/// This process's lock, kept open until it exits, when the system lets go of
/// it: on a normal end, a Ctrl-C and a crash alike.
static COMMAND: Mutex<Option<(String, std::fs::File)>> = Mutex::new(None);

fn command_lock(store: &Store) -> std::io::Result<String> {
    let mut held = COMMAND
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((name, _)) = held.as_ref() {
        return Ok(name.clone());
    }
    let (name, file) = store.lock_command()?;
    *held = Some((name.clone(), file));
    Ok(name)
}

fn now() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

/// The checkout `path` belongs to: the nearest directory above it with a
/// `.git`, which a worktree has as a file.
fn git_root(path: &Path) -> Option<PathBuf> {
    path.ancestors()
        .find(|dir| dir.join(".git").exists())
        .map(Path::to_path_buf)
}

/// The checkout of the project at `key`, or its directory outside git.
fn checkout_of(key: &str) -> PathBuf {
    let path = Path::new(key);
    git_root(path).unwrap_or_else(|| path.parent().unwrap_or(path).to_path_buf())
}

/// Whether a checkout has been deleted. One on a volume that isn't mounted is
/// only away.
fn is_gone(checkout: &Path) -> bool {
    let mut parts = checkout.components().skip(1);
    if parts.next().is_some_and(|c| c.as_os_str() == "Volumes")
        && let Some(volume) = parts.next()
        && !Path::new("/Volumes").join(volume).exists()
    {
        return false;
    }
    matches!(checkout.try_exists(), Ok(false))
}

/// A checkout as the messages name it.
fn label(checkout: &Path) -> String {
    checkout.file_name().map_or_else(
        || checkout.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

/// "under a minute", "14 min", "2 h".
fn span(secs: f64) -> String {
    let minutes = (secs / 60.0).floor();
    if minutes < 1.0 {
        "under a minute".to_string()
    } else if minutes < 120.0 {
        format!("{minutes:.0} min")
    } else {
        format!("{:.0} h", (minutes / 60.0).floor())
    }
}

/// Whether the system shows an app open on a simulator, from one `ps`.
fn open_apps() -> impl Fn(&str) -> Option<bool> {
    let ps = simctl::processes();
    move |udid| {
        ps.as_deref()
            .map(|ps| sweetpad_core::devices::simctl::app_is_open(ps, udid))
    }
}

/// What a command needs a simulator for.
pub(crate) struct Request<'a> {
    pub container: &'a Container,
    pub udid: &'a str,
    /// What the messages to other checkouts call this command.
    pub what: &'a str,
    /// Whether it opens an app that may outlive it.
    pub app: bool,
}

/// Claim the simulator `request` names for its checkout, or the one this
/// checkout already had created in its place. `None` when sweetpad keeps no
/// track: off macOS, with `if_busy = "off"`, or for a simulator it can't find,
/// which the command itself then reports.
///
/// # Errors
/// [`ErrorKind::SimulatorBusy`] when another checkout is using it and nobody
/// said to go on, and whatever creating a second simulator failed with.
#[allow(clippy::too_many_lines)] // one linear claim: find, ask, wait, take or create
pub(crate) fn claim(ctx: &Context, request: &Request) -> Result<Option<Simulator>, CliError> {
    if !cfg!(target_os = "macos") {
        return Ok(None);
    }
    let policy = policy(ctx, Some(request.container));
    if policy == Policy::Off {
        return Ok(None);
    }
    let Some(store) = Store::open() else {
        return Ok(None);
    };
    let sims = simctl::list()?;
    let Some(base) = sims
        .iter()
        .find(|s| s.udid.eq_ignore_ascii_case(request.udid))
    else {
        return Ok(None);
    };
    let key = request.container.key();
    let me = checkout_of(&key);
    let exact = named_exactly(ctx, &key, &base.udid);
    // A simulator named by its UDID is the one the caller wants, so only a
    // typed `--if-busy` stands between them.
    let warn_only = exact && !crate::cli::flag_typed("--if-busy");
    let kept_out = |e: std::io::Error| {
        ctx.out.debug(&format!(
            "not tracking which checkout uses the simulator: {e}"
        ));
    };

    let records = match store.read() {
        Ok(r) => r,
        Err(e) => {
            kept_out(e);
            return Ok(None);
        }
    };
    let own = (!exact && policy != Policy::Do(IfBusy::Take))
        .then(|| own_in(&records, &me, &sims, base))
        .flatten();
    let sim = own.as_ref().unwrap_or(base).clone();
    // A checkout's own second simulator is never in its way.
    let mine = records
        .created
        .iter()
        .any(|c| c.udid == sim.udid && c.checkout == me);

    let mut step = if warn_only || mine {
        Step::Share
    } else {
        match policy {
            Policy::Do(IfBusy::Wait) => Step::Wait,
            Policy::Do(IfBusy::Take) => Step::Take,
            _ => Step::Try,
        }
    };
    let waiting_since = Instant::now();
    let mut said_waiting = false;
    let claimed = loop {
        let attempt = attempt(&store, &sim, &me, request, step);
        let (holder, now) = match attempt {
            Ok(r) => r,
            Err(e) => {
                kept_out(e);
                return Ok(None);
            }
        };
        let Some(holder) = holder else {
            break sim;
        };
        let busy = Busy {
            sim: &sim,
            holder: &holder,
            now,
        };
        match step {
            Step::Share => {
                if !mine {
                    ctx.out.warn(&format!(
                        "{}; using it anyway, since its UDID was given",
                        busy.state()
                    ));
                }
                break sim;
            }
            Step::Take => return Err(busy.too_early()),
            Step::Wait if waiting_since.elapsed() >= WAIT_LIMIT => {
                stop_waiting(&store);
                return Err(busy.timed_out());
            }
            Step::Wait => {
                if !said_waiting {
                    ctx.out.note(&format!(
                        "{}; waiting up to {} until it's free",
                        busy.state(),
                        span(WAIT_LIMIT.as_secs_f64())
                    ));
                    said_waiting = true;
                }
                std::thread::sleep(WAIT_POLL);
            }
            Step::Try => {
                let choice = match policy {
                    Policy::Do(choice) => choice,
                    _ if ctx.out.is_interactive() => ask(ctx, &busy)?,
                    _ => return Err(busy.stopped()),
                };
                match choice {
                    IfBusy::Wait => step = Step::Wait,
                    IfBusy::Take => step = Step::Take,
                    IfBusy::Create => break create(ctx, &store, &me, &sim, request, &busy)?,
                }
            }
        }
    };
    shut_down_idle(ctx, &store, &sims);
    Ok(Some(claimed))
}

/// Take `sim` for `me` if nobody else is using it, or as `step` allows. Returns
/// the checkout still using it, with the time it was asked at.
fn attempt(
    store: &Store,
    sim: &Simulator,
    me: &Path,
    request: &Request,
    step: Step,
) -> std::io::Result<(Option<Holder>, f64)> {
    let apps = open_apps();
    store.update(|records| {
        let now = now();
        let lock = command_lock(store)?;
        records.prune(&|name| store.alive(name), &apps, &is_gone, now);
        store.sweep();
        let claim = Claim::new(sim, me, request, lock, now);
        let holder = records.holder(&sim.udid, me);
        match (&holder, step) {
            (None, _) | (Some(_), Step::Share) => records.hold(&claim, now),
            (Some(h), Step::Take) if h.takeable(now) => {
                records
                    .uses
                    .retain(|u| u.udid != sim.udid || u.checkout == me);
                records.hold(&claim, now);
                return Ok((None, now));
            }
            (Some(_), Step::Wait) => {
                let lock = claim.command.lock;
                if !records.waiting.iter().any(|w| w.lock == lock) {
                    records.waiting.push(Waiter {
                        udid: sim.udid.clone(),
                        checkout: me.to_path_buf(),
                        lock,
                    });
                }
            }
            (Some(_), Step::Try | Step::Take) => {}
        }
        Ok((holder, now))
    })?
}

/// How a claim treats a simulator another checkout is using.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    /// Stop and choose.
    Try,
    Wait,
    Take,
    /// Use it beside the other checkout.
    Share,
}

/// Whether the command line or the environment names this simulator by its
/// UDID, or by an alias for it in the project at `key`.
pub(crate) fn named_exactly(ctx: &Context, key: &str, udid: &str) -> bool {
    let t = &ctx.targeting;
    let alias = |on: &str| {
        ctx.state
            .projects
            .get(key)
            .and_then(|p| p.destination_aliases.get(on))
            .cloned()
    };
    t.on.as_deref().is_some_and(|on| {
        on.eq_ignore_ascii_case(udid) || alias(on).is_some_and(|a| a.eq_ignore_ascii_case(udid))
    }) || t.destination.as_deref().is_some_and(|d| {
        sweetpad_lib::destination::DestinationSpec::parse(d)
            .id
            .is_some_and(|id| id.eq_ignore_ascii_case(udid))
    })
}

/// The live simulator created for `me` in place of `base`. Nothing stands in
/// for one that was itself created.
fn own_in(records: &Records, me: &Path, sims: &[Simulator], base: &Simulator) -> Option<Simulator> {
    if records.created.iter().any(|c| c.udid == base.udid) {
        return None;
    }
    let created = records.created_for(me, base)?;
    sims.iter().find(|s| s.udid == created.udid).cloned()
}

/// The simulator this project's checkout uses in place of `base`, when one was
/// created for it. Every verb that names a simulator goes through this, so
/// `app logs --on "iPhone 17"` reads the one `run --on "iPhone 17"` used.
pub(crate) fn own_copy(
    ctx: &Context,
    key: &str,
    sims: &[Simulator],
    base: &Simulator,
) -> Option<Simulator> {
    let records = Store::open()?.read().ok()?;
    own_in(&records, &checkout_of(key), sims, base).filter(|_| !on_the_usual_one(ctx))
}

/// The simulators sweetpad created, which a name or a platform word never
/// means: only their own checkout uses them, through [`own_copy`].
pub(crate) fn created() -> BTreeSet<String> {
    Store::open()
        .and_then(|s| s.read().ok())
        .map(|r| r.created.into_iter().map(|c| c.udid).collect())
        .unwrap_or_default()
}

/// The simulators created for the checkout of the project at `key`, when this
/// command uses them.
pub(crate) fn created_for_checkout(ctx: &Context, key: &str) -> BTreeSet<String> {
    let me = checkout_of(key);
    let created: BTreeSet<String> = Store::open()
        .and_then(|s| s.read().ok())
        .map(|r| {
            r.created
                .into_iter()
                .filter(|c| c.checkout == me)
                .map(|c| c.udid)
                .collect()
        })
        .unwrap_or_default();
    if created.is_empty() || on_the_usual_one(ctx) {
        return BTreeSet::new();
    }
    created
}

/// Another checkout's use of a simulator this one isn't using.
pub(crate) struct Elsewhere {
    name: String,
    holder: Holder,
    now: f64,
}

impl Elsewhere {
    pub(crate) fn state(&self) -> String {
        self.holder.state(&self.name, self.now)
    }

    /// Why `app uninstall` didn't touch it. There is nothing to choose: a
    /// second simulator has nothing to uninstall.
    pub(crate) fn not_uninstalled(&self, udid: &str) -> CliError {
        CliError::new(self.state())
            .kind(ErrorKind::SimulatorBusy)
            .tip(Some(format!(
                "nothing was uninstalled, since checkouts of one project share the app. Run this \
                 again once {} is finished with it, or name the simulator to uninstall it \
                 anyway: sweetpad app uninstall --on {udid}",
                label(&self.holder.checkout)
            )))
            .details(
                [
                    ("choices", serde_json::json!([])),
                    ("commands", serde_json::json!({})),
                    (
                        "simulator",
                        serde_json::json!({ "udid": udid, "name": self.name }),
                    ),
                    ("holder", self.holder.json(self.now)),
                ]
                .map(|(k, v)| (k.to_string(), v))
                .into_iter()
                .collect(),
            )
    }
}

/// The checkout using `udid`, when this project's isn't. Checkouts of one
/// project share the app's bundle identifier, so stopping or uninstalling it
/// there would end the other one's. `None` for a simulator named by its UDID,
/// which is the one the caller means.
pub(crate) fn elsewhere(ctx: &Context, container: &Container, udid: &str) -> Option<Elsewhere> {
    let key = container.key();
    if !cfg!(target_os = "macos")
        || policy(ctx, Some(container)) == Policy::Off
        || named_exactly(ctx, &key, udid)
    {
        return None;
    }
    let store = Store::open()?;
    let mut records = store.read().ok()?;
    let now = now();
    records.prune(&|name| store.alive(name), &open_apps(), &is_gone, now);
    let me = checkout_of(&key);
    let on_it = |u: &&Use| u.udid.eq_ignore_ascii_case(udid);
    if records.uses.iter().filter(on_it).any(|u| u.checkout == me) {
        return None;
    }
    let holder = records.holder(udid, &me)?;
    let name = records.uses.iter().find(on_it)?.name.clone();
    Some(Elsewhere { name, holder, now })
}

/// Create this checkout's second simulator and claim it.
fn create(
    ctx: &Context,
    store: &Store,
    me: &Path,
    base: &Simulator,
    request: &Request,
    busy: &Busy,
) -> Result<Simulator, CliError> {
    let name = format!("{} ({})", base.name, label(me));
    let mut made_now = None;
    let made = ctx.out.step(&format!("Creating {name}"), || {
        store.update(|records| {
            // Another command of this checkout may have just made it. A list
            // that failed doesn't say it's gone, and its record is what gets
            // it deleted one day.
            if let Some(c) = records.created_for(me, base).cloned()
                && simctl::list()?.iter().any(|s| s.udid == c.udid)
            {
                return Ok((c.udid, c.name, false));
            }
            let udid = simctl::create(&name, &base.device_type, Some(&base.runtime))?;
            made_now = Some(udid.clone());
            records.created.retain(|c| {
                c.checkout != me || c.device_type != base.device_type || c.runtime != base.runtime
            });
            records.created.push(Created {
                udid: udid.clone(),
                name: name.clone(),
                checkout: me.to_path_buf(),
                device_type: base.device_type.clone(),
                runtime: base.runtime.clone(),
                last_used: now(),
            });
            Ok((udid, name.clone(), true))
        })
    });
    let (udid, name, new) = made
        .map_err(|e| {
            // One without a record would never be deleted.
            let left = made_now.filter(|udid| simctl::delete(udid).is_err());
            CliError::new(match left {
                Some(udid) => format!(
                    "couldn't record it in {}: {e}. It is left behind; delete it with \
                     'sweetpad simulator delete {udid}'",
                    store.dir.display()
                ),
                None => format!("couldn't record it in {}: {e}", store.dir.display()),
            })
        })
        .and_then(|r| r)
        .map_err(|e| busy.create_failed(e))?;
    let sim = Simulator {
        udid,
        name,
        state: "Shutdown".to_string(),
        ..base.clone()
    };
    let held = store.update(|records| {
        let now = now();
        let lock = command_lock(store)?;
        records.hold(&Claim::new(&sim, me, request, lock, now), now);
        Ok::<_, std::io::Error>(())
    });
    if let Err(e) = held.and_then(|r| r) {
        ctx.out
            .debug(&format!("couldn't record the new simulator's use: {e}"));
    }
    if new {
        ctx.out.note(&format!(
            "created {:?} for this checkout; its first start is slower, and it's deleted once \
             {} is gone",
            sim.name,
            me.display()
        ));
    }
    Ok(sim)
}

fn stop_waiting(store: &Store) {
    let _ = store.update(|records| {
        if let Ok(lock) = command_lock(store) {
            records.waiting.retain(|w| w.lock != lock);
        }
    });
}

/// Ask which way to go, in a terminal.
fn ask(ctx: &Context, busy: &Busy) -> Result<IfBusy, CliError> {
    use dialoguer::theme::{ColorfulTheme, SimpleTheme, Theme};
    let colorful = ColorfulTheme::default();
    let theme: &dyn Theme = if ctx.out.use_color_stderr() {
        &colorful
    } else {
        &SimpleTheme
    };
    let choices = busy.choices();
    let items: Vec<String> = choices
        .iter()
        .map(|c| match c {
            IfBusy::Wait => "Wait until it's free".to_string(),
            IfBusy::Create => format!("Create a second {} for this checkout", busy.sim.name),
            IfBusy::Take => format!(
                "Take it over ({} may still be using it)",
                label(&busy.holder.checkout)
            ),
        })
        .collect();
    ctx.out.warn(&busy.state());
    let picked = dialoguer::Select::with_theme(theme)
        .with_prompt("What next?")
        .items(&items)
        .default(0)
        .interact_opt()
        .map_err(|e| {
            CliError::new(format!("selection cancelled: {e}")).kind(ErrorKind::UserCancel)
        })?;
    // `None` is Esc, which plain `interact` ignores.
    picked.map(|i| choices[i]).ok_or_else(|| {
        CliError::new("cancelled; nothing was built or run").kind(ErrorKind::UserCancel)
    })
}

/// A simulator another checkout is using, and what to say about it.
struct Busy<'a> {
    sim: &'a Simulator,
    holder: &'a Holder,
    now: f64,
}

impl Busy<'_> {
    fn state(&self) -> String {
        self.holder.state(&self.sim.name, self.now)
    }

    /// The ways on, likeliest first: a command ends by itself, while an open
    /// app may not.
    fn choices(&self) -> Vec<IfBusy> {
        let mut choices = if self.holder.command.is_some() {
            vec![IfBusy::Wait, IfBusy::Create]
        } else {
            vec![IfBusy::Create, IfBusy::Wait]
        };
        if self.holder.takeable(self.now) {
            choices.push(IfBusy::Take);
        }
        choices
    }

    /// What to run next, a line per choice.
    fn next_steps(&self, argv: &[String]) -> String {
        let mut lines = vec!["nothing was built or run. Run one of these instead:".to_string()];
        for choice in self.choices() {
            let about = match choice {
                IfBusy::Create => format!(
                    "make a second {} for this checkout, and keep using it",
                    self.sim.name
                ),
                IfBusy::Wait => format!(
                    "wait up to {} until it's free, then run (start it in the background, or with \
                     your longest timeout, rather than checking repeatedly)",
                    span(WAIT_LIMIT.as_secs_f64())
                ),
                IfBusy::Take => format!(
                    "take it over; {} may still be using it",
                    label(&self.holder.checkout)
                ),
            };
            lines.push(format!("  {}", rerun(argv, choice)));
            lines.push(format!("      {about}"));
        }
        lines.join("\n")
    }

    fn error(&self, message: String) -> CliError {
        let argv: Vec<String> = std::env::args().skip(1).collect();
        let choices = self.choices();
        let commands: serde_json::Map<String, serde_json::Value> = choices
            .iter()
            .map(|c| (c.name().to_string(), rerun(&argv, *c).into()))
            .collect();
        let fields = [
            (
                "choices",
                choices.iter().map(|c| c.name()).collect::<Vec<_>>().into(),
            ),
            ("commands", commands.into()),
            (
                "simulator",
                serde_json::json!({ "udid": self.sim.udid, "name": self.sim.name }),
            ),
            ("holder", self.holder.json(self.now)),
        ];
        CliError::new(message)
            .kind(ErrorKind::SimulatorBusy)
            .tip(Some(self.next_steps(&argv)))
            .details(
                fields
                    .map(|(k, v)| (k.to_string(), v))
                    .into_iter()
                    .collect(),
            )
    }

    fn stopped(&self) -> CliError {
        self.error(self.state())
    }

    fn timed_out(&self) -> CliError {
        self.error(format!(
            "waited {}, and {}",
            span(WAIT_LIMIT.as_secs_f64()),
            self.state()
        ))
    }

    fn too_early(&self) -> CliError {
        let name = &self.sim.name;
        let who = label(&self.holder.checkout);
        self.error(if self.holder.command.is_some() {
            format!(
                "can't take it over: a command is running on it. {}",
                self.state()
            )
        } else if let Some(left) = self.holder.takeable_in(self.now) {
            format!(
                "can't take {name} over yet: {who} has its app open there, and ran a sweetpad \
                 command {} ago. Try again in {}",
                span(self.now - self.holder.last_used),
                span(left + 60.0)
            )
        } else {
            format!(
                "can't take {name} over yet: {who} has its app open there, and is running a \
                 sweetpad command. Try again {} after that ends",
                span(QUIET_SECS)
            )
        })
    }

    fn create_failed(&self, e: CliError) -> CliError {
        let argv: Vec<String> = std::env::args().skip(1).collect();
        e.context(format!("creating a second {}", self.sim.name))
            .tip(Some(format!(
                "check that the disk has free space and that 'xcrun simctl list runtimes' lists \
                 {}, or wait for the one in use: {}",
                self.sim.runtime,
                rerun(&argv, IfBusy::Wait)
            )))
    }
}

/// The command line `argv` with `--if-busy choice`, ready to paste.
fn rerun(argv: &[String], choice: IfBusy) -> String {
    let tail = argv.iter().position(|a| a == "--").unwrap_or(argv.len());
    let mut words: Vec<String> = vec!["sweetpad".to_string()];
    let mut head = argv[..tail].iter();
    while let Some(word) = head.next() {
        if word == "--if-busy" {
            head.next();
        } else if !word.starts_with("--if-busy=") {
            words.push(word.clone());
        }
    }
    let flag = ["--if-busy".to_string(), choice.name().to_string()];
    // A bare `sweetpad app` runs the app and takes no flags of its own, so
    // there the flag needs the `run` it stands for.
    let parses = |words: &[String]| {
        <crate::cli::Cli as clap::Parser>::try_parse_from(words.iter().chain(&flag)).is_ok()
    };
    if !parses(&words) {
        let spelled_out = (1..words.len())
            .filter(|&i| words[i] == "app")
            .map(|i| {
                let mut words = words.clone();
                words.insert(i + 1, "run".to_string());
                words
            })
            .find(|words| parses(words));
        words = spelled_out.unwrap_or(words);
    }
    words.extend(flag);
    words.extend(argv[tail..].iter().cloned());
    words
        .iter()
        .map(|w| crate::cli::xcodebuild::shell_quote(w))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Restate a busy simulator for a debug session an editor started, which has
/// no command line to run again.
pub(crate) fn in_editor_terms(err: CliError) -> CliError {
    if err.error_kind() != ErrorKind::SimulatorBusy {
        return err;
    }
    err.tip(Some(
        "stop the app there, or pick another simulator in the launch configuration. To settle it \
         every time, set 'if_busy' under [simulator] in sweetpad.toml to \"create\" or \"wait\""
            .to_string(),
    ))
}

/// Let go of `udid` for this project's checkout after `app stop`.
pub(crate) fn release(key: &str, udid: &str) {
    if !cfg!(target_os = "macos") {
        return;
    }
    let me = checkout_of(key);
    if let Some(store) = Store::open().filter(|s| s.file().exists()) {
        let _ = store.update(|records| {
            for u in &mut records.uses {
                if u.udid.eq_ignore_ascii_case(udid) && u.checkout == me {
                    u.app = false;
                }
            }
            records.uses.retain(|u| u.app || !u.commands.is_empty());
        });
    }
}

/// What every command does on its way in: note that this checkout is still at
/// work, tell it when another is waiting for the simulator its app holds
/// (unless `stopping`), and delete the simulators of checkouts that are gone.
/// It costs one small file read when there is nothing to do.
pub(crate) fn on_command(ctx: &Context, stopping: bool) {
    if !cfg!(target_os = "macos") {
        return;
    }
    let Some(store) = Store::open() else { return };
    let Ok(records) = store.read() else { return };
    if records == Records::default() {
        return;
    }
    let me = std::env::current_dir()
        .and_then(std::fs::canonicalize)
        .ok()
        .and_then(|cwd| {
            git_root(&cwd).or_else(|| {
                records
                    .uses
                    .iter()
                    .map(|u| &u.checkout)
                    .filter(|c| cwd.starts_with(c))
                    .max_by_key(|c| c.components().count())
                    .cloned()
            })
        });
    // Whether anything still uses them is settled below, once the commands
    // that ended are cleared.
    let orphans = records.created.iter().any(|c| is_gone(&c.checkout));
    let working = me
        .as_ref()
        .is_some_and(|me| records.uses.iter().any(|u| &u.checkout == me));
    if !orphans && !working {
        return;
    }
    let apps = open_apps();
    let Ok((waiters, orphans)) = store.update(|records| {
        let now = now();
        records.prune(&|name| store.alive(name), &apps, &is_gone, now);
        let waiters = me
            .as_deref()
            .filter(|me| records.uses.iter().any(|u| &u.checkout == me))
            .and_then(|me| Some((me, command_lock(&store).ok()?)))
            .map(|(me, lock)| touch(records, me, &lock, now))
            .unwrap_or_default();
        (waiters, records.orphans(&is_gone))
    }) else {
        return;
    };
    if !stopping {
        for (waiter, sim) in waiters {
            ctx.out.warn(&format!(
                "{} is waiting for {sim}. If you're finished with it, run: sweetpad app stop",
                label(&waiter)
            ));
        }
    }
    for c in orphans {
        let _ = simctl::shutdown(&c.udid);
        match simctl::delete(&c.udid) {
            Ok(()) => ctx.out.note(&format!(
                "deleted the simulator {:?}: its checkout {} is gone",
                c.name,
                c.checkout.display()
            )),
            Err(e) => {
                ctx.out
                    .debug(&format!("couldn't delete the simulator {:?}: {e}", c.name));
                // Its record stays for the next command to try again, unless
                // the simulator is known to be gone already.
                if !simctl::list().is_ok_and(|sims| sims.iter().all(|s| s.udid != c.udid)) {
                    continue;
                }
            }
        }
        let _ = store.update(|records| records.created.retain(|r| r.udid != c.udid));
    }
}

/// What a command does on its way out: its checkout is quiet from here on. One
/// that is killed doesn't get to this, and [`Records::prune`] finds it ended.
pub(crate) fn on_finish() {
    let held = COMMAND
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .take();
    if let Some((name, _file)) = held
        && let Some(store) = Store::open()
    {
        let _ = store.update(|records| records.ended(&name, now()));
        let _ = std::fs::remove_file(store.dir.join(&name));
    }
}

/// Record that `me` is at work with the command holding `lock`, and list who
/// waits for a simulator it holds with an open app, with that simulator's name.
fn touch(records: &mut Records, me: &Path, lock: &str, now: f64) -> Vec<(PathBuf, String)> {
    let mut waiters = Vec::new();
    for u in records.uses.iter_mut().filter(|u| u.checkout == me) {
        u.last_used = now;
        if !u.active.iter().any(|l| l == lock) {
            u.active.push(lock.to_string());
        }
        if u.app && u.commands.is_empty() {
            waiters.extend(
                records
                    .waiting
                    .iter()
                    .filter(|w| w.udid == u.udid && w.checkout != me)
                    .map(|w| (w.checkout.clone(), u.name.clone())),
            );
        }
    }
    for c in records.created.iter_mut().filter(|c| c.checkout == me) {
        if records.uses.iter().any(|u| u.udid == c.udid) {
            c.last_used = now;
        }
    }
    waiters.dedup();
    waiters
}

/// Shut down the simulators sweetpad created that have sat unused, which
/// frees their memory. They start again on their checkout's next run.
fn shut_down_idle(ctx: &Context, store: &Store, sims: &[Simulator]) {
    let Ok(records) = store.read() else { return };
    for c in records.idle(now()) {
        if sims.iter().any(|s| s.udid == c.udid && s.is_booted()) {
            let _ = ctx.out.step(&format!("Shutting down idle {}", c.name), || {
                simctl::shutdown(&c.udid)
            });
        }
    }
}

/// What a launch that leaves its app open tells the caller about the
/// simulator it holds.
pub(crate) struct LeftOpen {
    /// The simulator's name.
    pub simulator: String,
    pub checkout: String,
}

/// The command that gives the simulator back.
const RELEASE: &str = "sweetpad app stop";

impl LeftOpen {
    pub(crate) fn new(key: &str, sim: &Simulator) -> Self {
        Self {
            simulator: sim.name.clone(),
            checkout: label(&checkout_of(key)),
        }
    }

    pub(crate) fn lines(&self) -> Vec<String> {
        vec![
            format!(
                "{} is held for {} while the app is open.",
                self.simulator, self.checkout
            ),
            format!("When you no longer need it, run: {RELEASE}"),
        ]
    }

    pub(crate) fn json(&self) -> serde_json::Value {
        serde_json::json!({
            "simulator": self.simulator,
            "heldFor": self.checkout,
            "releaseCommand": RELEASE,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::testdir::TempDir;

    const A: &str = "/work/app-login";
    const B: &str = "/work/app-search";

    fn sim(name: &str, udid: &str) -> Simulator {
        Simulator {
            udid: udid.to_string(),
            name: name.to_string(),
            state: "Booted".to_string(),
            available: true,
            os: "iOS".to_string(),
            os_version: "27.0".to_string(),
            runtime: "iOS-27-0".to_string(),
            device_type: "iPhone-17".to_string(),
        }
    }

    fn claim_by<'a>(checkout: &'a str, lock: &str, app: bool, started: f64) -> Claim<'a> {
        Claim {
            udid: "S1",
            name: "iPhone 17",
            checkout: Path::new(checkout),
            app,
            command: Running {
                lock: lock.to_string(),
                what: "sweetpad test".to_string(),
                started,
            },
        }
    }

    fn created(udid: &str, checkout: &str, last_used: f64) -> Created {
        Created {
            udid: udid.to_string(),
            name: "iPhone 17 (x)".to_string(),
            checkout: PathBuf::from(checkout),
            device_type: "iPhone-17".to_string(),
            runtime: "iOS-27-0".to_string(),
            last_used,
        }
    }

    #[test]
    fn a_test_run_holds_the_simulator_until_its_process_ends() {
        let mut r = Records::default();
        r.hold(&claim_by(A, "a", false, 0.0), 0.0);
        r.prune(&|_| true, &|_| Some(false), &|_| false, 0.0);
        let holder = r.holder("s1", Path::new(B)).unwrap();
        assert_eq!(holder.checkout, Path::new(A));
        assert_eq!(holder.takeable_in(1e9), None, "never under a command");
        assert!(r.holder("S1", Path::new(A)).is_none(), "not in its own way");

        // An app left open by something else doesn't extend a test run.
        r.prune(&|_| false, &|_| Some(true), &|_| false, 0.0);
        assert!(r.holder("S1", Path::new(B)).is_none());
    }

    #[test]
    fn an_open_app_holds_it_after_the_command_and_can_be_taken_once_quiet() {
        let mut r = Records::default();
        r.hold(&claim_by(A, "a", true, 0.0), 0.0);
        // Still building: the app isn't open yet.
        r.prune(&|_| true, &|_| Some(false), &|_| false, 0.0);
        assert_eq!(r.uses.len(), 1);

        r.prune(&|_| false, &|_| Some(true), &|_| false, 0.0);
        let holder = r.holder("S1", Path::new(B)).unwrap();
        assert!(holder.command.is_none());
        assert!(!holder.takeable(QUIET_SECS - 1.0));
        assert!(holder.takeable(QUIET_SECS));

        // A command from its checkout, like a build, starts the ten minutes
        // again once it ends.
        touch(&mut r, Path::new(A), "t", 300.0);
        r.prune(&|_| true, &|_| Some(true), &|_| false, 2000.0);
        let holder = r.holder("S1", Path::new(B)).unwrap();
        assert!(holder.command.is_none());
        assert_eq!(holder.takeable_in(2000.0), None);
        r.ended("t", 2000.0);
        let holder = r.holder("S1", Path::new(B)).unwrap();
        assert!(!holder.takeable(1999.0 + QUIET_SECS));
        assert!(holder.takeable(2000.0 + QUIET_SECS));

        // Processes that couldn't be listed prove nothing closed.
        r.prune(&|_| false, &|_| None, &|_| false, 0.0);
        assert_eq!(r.uses.len(), 1);
        r.prune(&|_| false, &|_| Some(false), &|_| false, 0.0);
        assert!(r.uses.is_empty());
    }

    #[test]
    fn the_quiet_minutes_count_from_the_end_of_a_long_command() {
        let mut r = Records {
            created: vec![created("S1", A, 0.0)],
            ..Records::default()
        };
        r.hold(&claim_by(A, "a", true, 0.0), 0.0);
        let mut killed = r.clone();
        let quiet_from = |r: &Records| r.holder("S1", Path::new(B)).unwrap().last_used;

        r.ended("a", 720.0);
        assert!((quiet_from(&r) - 720.0).abs() < f64::EPSILON);
        assert!(r.idle(IDLE_SHUTDOWN_SECS).is_empty());
        // Seeing it again later changes nothing.
        r.prune(&|_| false, &|_| Some(true), &|_| false, 900.0);
        assert!((quiet_from(&r) - 720.0).abs() < f64::EPSILON);

        // A killed one counts as ending when it is first found gone.
        killed.prune(&|_| false, &|_| Some(true), &|_| false, 800.0);
        killed.prune(&|_| false, &|_| Some(true), &|_| false, 900.0);
        assert!((quiet_from(&killed) - 800.0).abs() < f64::EPSILON);
    }

    #[test]
    fn a_waiter_is_named_only_to_the_checkout_whose_app_is_in_the_way() {
        let mut r = Records::default();
        r.hold(&claim_by(A, "a", true, 0.0), 0.0);
        r.waiting.push(Waiter {
            udid: "S1".to_string(),
            checkout: PathBuf::from(B),
            lock: "b".to_string(),
        });
        // A's own command is still running there.
        assert!(touch(&mut r, Path::new(A), "t", 1.0).is_empty());
        r.prune(&|lock| lock == "b", &|_| Some(true), &|_| false, 0.0);
        assert_eq!(
            touch(&mut r, Path::new(A), "t", 2.0),
            [(PathBuf::from(B), "iPhone 17".to_string())]
        );
        assert!(touch(&mut r, Path::new(B), "t", 3.0).is_empty());
        // Getting the simulator ends the wait.
        r.hold(&claim_by(B, "b", false, 4.0), 4.0);
        assert!(r.waiting.is_empty());
    }

    #[test]
    fn watching_tests_records_its_command_once() {
        let mut r = Records::default();
        r.hold(&claim_by(A, "a", false, 0.0), 0.0);
        r.hold(&claim_by(A, "a", false, 60.0), 60.0);
        assert_eq!(r.uses.len(), 1);
        assert_eq!(r.uses[0].commands.len(), 1);
        assert!((r.uses[0].last_used - 60.0).abs() < f64::EPSILON);
    }

    #[test]
    fn a_created_simulator_stands_in_for_its_own_model_and_checkout_only() {
        let base = sim("iPhone 17", "S1");
        let second = sim("iPhone 17 (app-search)", "S2");
        let sims = [base.clone(), second];
        let r = Records {
            created: vec![created("S2", B, 0.0)],
            ..Records::default()
        };
        let own = |checkout: &str, base: &Simulator| {
            own_in(&r, Path::new(checkout), &sims, base).map(|s| s.udid)
        };
        assert_eq!(own(B, &base).as_deref(), Some("S2"));
        assert_eq!(own(A, &base), None);
        let other_os = Simulator {
            runtime: "iOS-26-0".to_string(),
            ..base.clone()
        };
        assert_eq!(own(B, &other_os), None);
        // One that was created is already the one that was meant.
        assert_eq!(own(B, &sims[1]), None);
        // Deleted by hand in Xcode: back to the usual one.
        assert!(own_in(&r, Path::new(B), &sims[..1], &base).is_none());
    }

    #[test]
    fn an_app_left_open_by_a_deleted_checkout_holds_nothing() {
        let mut r = Records {
            created: vec![created("S1", A, 0.0)],
            ..Records::default()
        };
        r.hold(&claim_by(A, "a", true, 0.0), 0.0);
        let open = |_: &str| Some(true);
        r.prune(&|_| true, &open, &|_| true, 0.0);
        assert!(r.orphans(&|_| true).is_empty(), "its command still runs");
        r.prune(&|_| false, &open, &|_| false, 0.0);
        assert!(r.holder("S1", Path::new(B)).is_some());
        r.prune(&|_| false, &open, &|_| true, 0.0);
        assert!(r.holder("S1", Path::new(B)).is_none());
        assert_eq!(r.orphans(&|_| true).len(), 1);
    }

    #[test]
    fn cleanup_spares_simulators_in_use() {
        let mut r = Records {
            created: vec![created("S1", A, 0.0), created("S2", B, 0.0)],
            ..Records::default()
        };
        r.hold(&claim_by(A, "a", false, 0.0), 0.0);
        let udids = |cs: Vec<Created>| cs.into_iter().map(|c| c.udid).collect::<Vec<_>>();
        assert_eq!(udids(r.orphans(&|_| true)), ["S2"]);
        assert!(r.orphans(&|_| false).is_empty());
        assert!(r.idle(IDLE_SHUTDOWN_SECS - 1.0).is_empty());
        let idle = r.idle(IDLE_SHUTDOWN_SECS).into_iter().cloned().collect();
        assert_eq!(udids(idle), ["S2"]);
    }

    #[test]
    fn a_checkout_is_its_nearest_git_directory() {
        let dir = TempDir::new("sweetpad-sim-hold-root");
        let worktree = dir.join(".worktrees/login");
        std::fs::create_dir_all(dir.join(".git")).unwrap();
        std::fs::create_dir_all(worktree.join("ios")).unwrap();
        std::fs::write(worktree.join(".git"), "gitdir: x").unwrap();
        let key = worktree.join("ios/App.xcodeproj");
        assert_eq!(checkout_of(&key.to_string_lossy()), worktree);
        assert!(!is_gone(&worktree));
        assert!(is_gone(&dir.join("deleted")));
        assert!(!is_gone(Path::new("/Volumes/not-mounted-here/app")));
    }

    #[test]
    fn a_lock_file_tells_a_running_command_from_an_ended_one() {
        let dir = TempDir::new("sweetpad-sim-hold-store");
        let store = Store {
            dir: dir.to_path_buf(),
        };
        let (name, file) = store
            .update(|r| {
                let (name, file) = store.lock_command().unwrap();
                r.hold(&claim_by(A, &name, false, 0.0), 0.0);
                (name, file)
            })
            .unwrap();
        assert!(store.alive(&name));
        assert_eq!(store.read().unwrap().uses[0].commands[0].lock, name);
        drop(file);
        assert!(!store.alive(&name));
        assert!(!dir.join(&name).exists(), "an ended command leaves no file");

        // A file that can't be read starts over, and is kept to look at.
        std::fs::write(store.file(), "{").unwrap();
        assert_eq!(store.read().unwrap(), Records::default());
        assert!(dir.join("records.json.bad").exists());
    }

    fn holder(command: bool, last_used: f64) -> Holder {
        Holder {
            checkout: PathBuf::from(A),
            last_used,
            command: command.then(|| claim_by(A, "a", false, 0.0).command),
            active: false,
        }
    }

    #[test]
    fn a_busy_simulator_says_who_why_and_what_to_run() {
        let sim = sim("iPhone 17", "S1");
        let argv = ["test", "--on", "iPhone 17", "--", "-quiet"].map(String::from);
        let running = holder(true, 0.0);
        let busy = Busy {
            sim: &sim,
            holder: &running,
            now: 180.0,
        };
        assert_eq!(
            busy.state(),
            "iPhone 17 is in use by app-login: 'sweetpad test' started there 3 min ago \
             (/work/app-login)"
        );
        assert_eq!(busy.choices(), [IfBusy::Wait, IfBusy::Create]);
        let steps = busy.next_steps(&argv);
        assert!(steps.starts_with("nothing was built or run."), "{steps}");
        assert!(
            steps.contains("sweetpad test --on 'iPhone 17' --if-busy wait -- -quiet"),
            "{steps}"
        );
        assert!(
            busy.too_early().to_string().contains("is running on it"),
            "{}",
            busy.too_early()
        );

        let open = holder(false, 0.0);
        let busy = Busy {
            sim: &sim,
            holder: &open,
            now: 240.0,
        };
        assert_eq!(busy.choices(), [IfBusy::Create, IfBusy::Wait]);
        let early = busy.too_early().to_string();
        assert!(early.contains("Try again in 7 min"), "{early}");
        let busy = Busy {
            now: QUIET_SECS,
            ..busy
        };
        assert_eq!(busy.choices(), [IfBusy::Create, IfBusy::Wait, IfBusy::Take]);

        let json = busy.timed_out().json();
        assert_eq!(json["code"], "simulator_busy");
        assert_eq!(
            json["choices"],
            serde_json::json!(["create", "wait", "take"])
        );
        assert_eq!(json["holder"]["checkout"], A);
        assert!(
            json["message"]
                .as_str()
                .unwrap()
                .starts_with("waited 10 min")
        );
        assert!(
            json["commands"]["take"]
                .as_str()
                .unwrap()
                .ends_with("--if-busy take"),
            "{json}"
        );
    }

    #[test]
    fn the_command_to_run_replaces_an_earlier_choice() {
        let run = |argv: &[&str]| {
            let argv: Vec<String> = argv.iter().map(ToString::to_string).collect();
            rerun(&argv, IfBusy::Create)
        };
        assert_eq!(
            run(&["run", "--if-busy", "wait", "--no-logs"]),
            "sweetpad run --no-logs --if-busy create"
        );
        assert_eq!(
            run(&["test", "--if-busy=take"]),
            "sweetpad test --if-busy create"
        );
        assert_eq!(run(&["app"]), "sweetpad app run --if-busy create");
        assert_eq!(
            run(&["-C", "app", "app", "--quiet"]),
            "sweetpad -C app app run --quiet --if-busy create"
        );
    }
}
