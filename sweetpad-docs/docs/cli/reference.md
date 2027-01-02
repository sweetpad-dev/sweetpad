---
sidebar_position: 3
sidebar_label: Reference
---

# CLI reference

A map of the `sweetpad` command-line tool: the commands you'll reach for, the global flags, the
configuration files, destination specifiers, and exit codes. For a guided tour, start with
[Get started with the CLI](./getting-started.md) or the [overview](./overview.md).

Commands follow a resource-then-action grammar (`sweetpad scheme list`, `sweetpad simulator boot`),
and the everyday actions have top-level shortcuts (`sweetpad build`, `sweetpad test`, `sweetpad run`).
The CLI describes itself, and that is the authority: `sweetpad --help` lists the full command tree,
`sweetpad <command> --help` covers the flags and subcommands this page doesn't repeat, and
`sweetpad help <topic>` explains config, environment, exit codes, destinations, hot reload, and
feedback reports.

## Commands

### Everyday

| Command            | What it does                                                                     |
| ------------------- | ---------------------------------------------------------------------------------- |
| `sweetpad run`      | The flagship loop: build, install, launch, and follow logs. Press `r` to rebuild. |
| `sweetpad build`    | Compile the resolved scheme. `--watch` rebuilds on every Swift save; `--clean` first cleans. |
| `sweetpad test`     | Run the tests. Supports `--only-testing`, `--skip-testing`, `--check-names`, `--strict-names`, `--no-strict-names`, `--failed`, `--retry-flaky`, `--coverage`, `--junit`, `--watch`. `sweetpad test build` compiles them without running. |
| `sweetpad clean`    | Clean build artifacts; `--purge` also deletes DerivedData.                        |
| `sweetpad archive`  | Archive and export an `.ipa`, `.pkg` or `.app` (`--export-method`, `--output-file`). See [Distribution](#distribution). |
| `sweetpad format`   | Format Swift sources (`--check` to verify only; `--tool swiftlint` to lint). Alias: `fmt`. |
| `sweetpad devices`  | List everything runnable (macOS, simulators, connected devices), most-used first. |
| `sweetpad status`   | Show the effective build context and where each value comes from.                 |
| `sweetpad doctor`   | Diagnose the host toolchain. On Linux, select `--target ios` or `--target macos`. `--network` also checks that Apple's delivery services answer. |

### Distribution

These commands sign in with an App Store Connect API key. See
[Archive and distribute](archive.md#the-api-key) for setting it up.

| Command | What it does |
| --- | --- |
| `sweetpad archive --upload` | Archive, export for App Store Connect, and upload the result. |
| `sweetpad archive --notarize` | Archive, export with Developer ID, notarize and staple the app and package. |
| `sweetpad archive export ARCHIVE` | Export an existing `.xcarchive` again, with `--export-method`, `--upload` or `--notarize`. |
| `sweetpad upload FILE` | Upload an `.ipa` or `.pkg` and wait until Apple accepts or rejects it. `--wait` follows processing too. |
| `sweetpad upload status ID` | Show where an earlier upload stands. |
| `sweetpad notarize FILE` | Notarize an `.app`, `.zip`, `.pkg` or `.dmg` and staple the ticket. Needs a team key. |
| `sweetpad notarize status ID` | Show where an earlier submission stands; `--wait` waits for the verdict. |
| `sweetpad notarize log ID` | Show what Apple checked and the issues it found. |
| `sweetpad notarize staple FILE` | Staple the ticket of an app, package or signed disk image Apple has accepted. |

### Linux setup

These commands require CLI 0.1.19 or later.

| Command | What it does |
| --- | --- |
| `sweetpad sdk export --output-file PATH` | Export private Apple SDK inputs on a Mac. |
| `sweetpad sdk import ARCHIVE` | Import verified SDK inputs on ARM64 or x86_64 Linux. |
| `sweetpad setup --sdk ARCHIVE` | Install the pinned tools, import the SDK, and build the sample. |
| `sweetpad device install PATH --device UDID` | Install an existing signed app or IPA. |
| `sweetpad device pair-network UDID --out PATH` | Create private Wi-Fi pairing configuration with trusted USB available. |

For projects that compile Metal shaders, `sweetpad setup metal` installs the optional shader tools through Wine on x86-64 Linux. See [Set up the Apple toolchain](linux/sdk-transfer.md) and [Connect an iPhone](linux/ubuntu-usb.md).

### Project inspection

| Command                    | What it does                                                       |
| --------------------------- | -------------------------------------------------------------------- |
| `sweetpad project info`     | Show targets, configurations, and schemes.                          |
| `sweetpad project new`      | Scaffold a minimal SwiftUI app (see [options](#sweetpad-project-new)). |
| `sweetpad scheme list`      | List the schemes SweetPad found.                                     |
| `sweetpad settings show`    | Show resolved build settings. `--key NAME` prints one bare value for scripts; a `--` tail previews xcodebuild arguments. |
| `sweetpad dependency list`  | List SPM dependencies and their locked versions. Alias: `dep`.       |
| `sweetpad dependency add`   | Add a package by URL and link a product to a target.                 |
| `sweetpad dependency remove`| Remove a package, or unlink one product from one target.             |
| `sweetpad dependency update`| Update resolved versions, or change a requirement.                   |
| `sweetpad dependency resolve` | Resolve dependencies into the lockfile.                            |

### App lifecycle

`sweetpad run` is shorthand for `sweetpad app run`; the rest of the lifecycle lives under `app`:

| Command                  | What it does                                              |
| ------------------------- | ----------------------------------------------------------- |
| `sweetpad app install`    | Build and install without launching.                       |
| `sweetpad app launch`     | Launch an already-installed app.                           |
| `sweetpad app debug`      | Run under lldb, attached to a suspended simulator launch, or owning the launch on macOS. `--batch` with `--cmd` drives lldb from a script. |
| `sweetpad app diagnose`   | Run under lldb, catch the first crash or Objective-C exception, print a structured report, and quit. Bounded by `--timeout`; `-o json` for the machine-readable form. |
| `sweetpad app logs`       | Follow the running app's logs on a simulator, device, or macOS, where os_log and a detached launch's captured stdout arrive on one stream. `--last <dur>` prints history instead; `--until <text>` stops at a match; `--exits` lists when the app's processes ended and why. |
| `sweetpad app stop`       | Terminate the running app.                                 |
| `sweetpad app uninstall`  | Remove the app from a simulator or device.                 |
| `sweetpad app open-url`   | Open a URL on a simulator, including deep links and universal links. |
| `sweetpad app container`  | Print the path of the app's data container, installed `.app`, or App Group containers, on a simulator or for a sandboxed macOS app. |
| `sweetpad app screenshot` | Save a PNG of the running app: a macOS app's window, or the simulator it launched on. |
| `sweetpad app sample`     | Sample the running app for a few seconds and say whether its main thread is idle, blocked, or busy. The full report is saved too. |
| `sweetpad app ui`         | Read or drive a macOS app's UI through accessibility: `ui tree`, `ui click`, `ui type`. |

### Extra xcodebuild arguments

Anything after `--` goes to `xcodebuild` verbatim: its own flags, or `KEY=VALUE` build-setting
overrides:

For Swift Build, use build settings, `-derivedDataPath`, `-xcconfig`, or `-testPlan`.
Xcode-only flags in either the command or `[xcodebuild].args` in `sweetpad.toml` require removal or a Mac build.
Select an engine with `build --engine swift-build` or `SWEETPAD_ENGINE=swift-build`.

```bash
# xcodebuild flags
sweetpad app install -- -allowProvisioningUpdates
sweetpad build -- -parallelizeTargets
sweetpad archive -- -allowProvisioningUpdates

# build-setting overrides
sweetpad build -- SWIFT_ACTIVE_COMPILATION_CONDITIONS="DEBUG STAGING"
sweetpad app install --device -- DEVELOPMENT_TEAM=ABCDE12345

# both at once, and combined with SweetPad's own flags
sweetpad app install --on "iPhone 16 Pro" -- -derivedDataPath ./build ENABLE_TESTABILITY=YES
```

The commands that run a build accept it: `build`, `test`, `archive`, and `app run`, `app install`,
`app debug`, `app diagnose`. The `app` commands that only act on an already-installed app
(`launch`, `uninstall`, `logs`, `stop`) reject it rather than accept arguments that would reach no
`xcodebuild`.

The tail can't repeat what SweetPad already passes, because `xcodebuild` fails on a second copy.
SweetPad refuses these before it builds and names its own flag to use:

| In the tail              | Use instead                                  |
| ------------------------ | -------------------------------------------- |
| `-scheme`                | `--scheme`                                   |
| `-configuration`         | `--configuration`                            |
| `-sdk`                   | `--sdk`                                      |
| `-workspace`, `-project` | `--workspace`, `--project`                   |
| `-resultBundlePath`      | `--result-bundle`, on `test` only            |
| `-archivePath`, `-exportPath` | `--output-file`, on `archive` only      |
| `-exportOptionsPlist`    | `--export-options`, on `archive` only        |
| `-enableCodeCoverage`    | nothing, when `test` has `--coverage`        |
| `-test-iterations`       | nothing, when `test` has `--retry-flaky`     |

The tail also can't end with a flag that still needs its value, such as a bare `-xcconfig` or
`-enableCodeCoverage`. SweetPad refuses it before it builds, and it refuses a `sweetpad.toml` list
that ends the same way.

A Swift package's tail goes to `swift build` or `swift test` instead, so none of these checks apply
to it. A compiler flag you forward there can look like an `xcodebuild` flag, as in
`sweetpad build -- -Xswiftc -sdk -Xswiftc <path>`.

`-destination` is allowed, since `xcodebuild` builds or tests for each one it gets. A build takes a
typed `-resultBundlePath` in place of its own, and keeps the bundle there. `xcodebuild` won't write
into a bundle that already exists, so remove it before the next build. Rounds of `build --watch`
and rebuilds in a run session replace it for you.

A `-derivedDataPath` in the tail is honored when locating the built `.app`, so the bundle SweetPad
installs is the one the build just wrote:

```bash
sweetpad app install -- -derivedDataPath /tmp/dd   # builds and installs from /tmp/dd
```

A relative path is taken from the project's directory, because that's where SweetPad runs
`xcodebuild`. For a project reached through a symlink, `xcodebuild` sees the directory the link points to, so `../dd`
lands beside the real project. `app launch` builds nothing and has no tail, so it takes the same location as a flag:

```bash
sweetpad build --on mac -- -derivedDataPath build/dd
sweetpad app launch --mac --derived-data-path build/dd
```

`KEY=VALUE` overrides count too, so `-- PRODUCT_BUNDLE_IDENTIFIER=com.example.beta` changes the
bundle id SweetPad installs and launches, the same as it changes the build. So does an `-xcconfig`,
including one that moves the product with its own `SYMROOT`. As in `xcodebuild`, a setting in the
`-xcconfig` file wins over the same setting typed as `KEY=VALUE`. Hot reload recompiles with the same
arguments. `settings show` includes the ones in `sweetpad.toml` and takes a `--` tail of its own, so
`sweetpad settings show -- PRODUCT_NAME=Beta` previews a one-off before you build with it.

Settings that move the product are followed the same way. `-- SYMROOT=build` puts the app in
`build/Debug-iphonesimulator` beside the project, and SweetPad installs it from there. Like
`xcodebuild`, SweetPad reads a relative `SYMROOT`, `OBJROOT`, or `CONFIGURATION_BUILD_DIR` against the
project's directory and folds away `..` and `.` without following symlinks. `SYMROOT=../out` names
the `out` folder next to the project's folder, and `settings show` prints that path. Commands that
don't build, such as `app launch`, see these settings only when they come from `sweetpad.toml`, so
put a setting there when every command should find the moved product:

```bash
sweetpad app install -- SYMROOT=/tmp/out   # builds into /tmp/out, installs from there
```

#### Writing them down for the whole repo

An argument every build in a project needs belongs in `sweetpad.toml`, not in your shell history.
The `[xcodebuild] args` list is added to every command that builds, so it reaches the builds inside
`app run`/`install`/`debug`/`diagnose` as well as `build`, `test`, and `archive`. `clean` takes it too.
Each command leaves out the flags its `xcodebuild` action refuses, so a test-only flag such as
`-enableCodeCoverage` or `-testPlan` reaches `test` and `test build` and stays out of the rest.
`-v` names each flag left out:

```toml
# sweetpad.toml (committed)
scheme = "MyApp"

[xcodebuild]
args = ["-skipMacroValidation", "-disablePackageRepositoryCache"]
```

A `--` tail is appended after the file's arguments, so typing one wins, because `xcodebuild` takes the last
value for a repeated flag or setting:

```bash
sweetpad build -- SWIFT_ACTIVE_COMPILATION_CONDITIONS=DEBUG   # beats the file's value
```

Most flags that take a value, such as `-xcconfig`, `-jobs`, and `-enableCodeCoverage`, fail when
`xcodebuild` gets them twice. When you type one of those after `--`, SweetPad leaves the file's copy
out, and `-v` says so.

`sweetpad status` prints the effective list, so a build shaped by a file you didn't write still says
where it came from.

Arguments SweetPad settles itself are refused in the file, naming the key to use instead: `-scheme`,
`-configuration`, `-destination`, `-sdk`, `-workspace`, and `-project`. So are the paths SweetPad
names itself: `-resultBundlePath`, which `test` writes and reads back, and `archive`'s
`-archivePath`, `-exportPath`, and `-exportOptionsPlist`. `-derivedDataPath` is refused too: `clean --purge`, `derived-data`,
and the editor's index would keep using the DerivedData location Xcode's settings name, and a relative value would resolve against
the project's directory rather than the file. Pass it per command instead. Swift packages ignore the
table entirely: they build with `swift build`, which knows none of `xcodebuild`'s flags.

:::tip

For `KEY=VALUE` build settings, an `.xcconfig` is usually the better committed home, because Xcode honors it
too, so ⌘B and `sweetpad build` stay in agreement. Put flags in `[xcodebuild] args`; put build
settings in an xcconfig unless you specifically want them only when building through SweetPad.

:::

### Simulators

Alias: `sim`. Most take an optional target (name or UDID) and default to the booted simulator.

| Command                        | What it does                                                 |
| ------------------------------- | --------------------------------------------------------------- |
| `sweetpad simulator list`       | List available simulators.                                     |
| `sweetpad simulator boot`       | Boot a simulator (prompts when omitted; `--wait` blocks until ready). |
| `sweetpad simulator shutdown`   | Shut down a simulator.                                         |
| `sweetpad simulator open`       | Open the simulator window.                                     |
| `sweetpad simulator screenshot` | Save a PNG (`--clipboard` copies instead).                     |
| `sweetpad simulator record`     | Record the screen to an mp4. Ctrl-C stops and finalizes.       |
| `sweetpad simulator appearance` | Switch light/dark appearance.                                  |
| `sweetpad simulator status-bar` | Set a clean status bar for screenshots (9:41, full bars); `--clear` resets. |
| `sweetpad simulator location`   | Set the simulated GPS location.                                |
| `sweetpad simulator push`       | Deliver an APNs push payload from a JSON file.                 |
| `sweetpad simulator privacy`    | Grant, revoke, or reset a privacy permission for an app.       |
| `sweetpad simulator media-add`  | Add photos and videos to the media library.                    |
| `sweetpad simulator create`     | Create a new simulator.                                        |
| `sweetpad simulator clone`      | Clone a shut-down simulator under a new name.                  |
| `sweetpad simulator erase`      | Erase contents and settings (simulator must be shut down).     |
| `sweetpad simulator delete`     | Delete a simulator. There is no undo (`--yes` skips the prompt).       |

### Physical devices

| Command                | What it does                                                                 |
| ----------------------- | ------------------------------------------------------------------------------ |
| `sweetpad device list`  | List the physical devices paired with this Mac, and whether each is on USB or Wi-Fi. |
| `sweetpad device info`  | Connect to a device and report whether it's ready to build to and run on, and what to fix if it isn't. Exits 1 when it isn't ready. |

### Context and configuration

| Command                     | What it does                                                              |
| ---------------------------- | ---------------------------------------------------------------------------- |
| `sweetpad context show`      | Show the remembered scheme, configuration, and destination.                 |
| `sweetpad context select`    | Change a remembered value interactively (`--testing` for the test context). |
| `sweetpad context set`       | Set a value without prompting, for scripts and CI.                          |
| `sweetpad context remove`    | Clear one remembered value, or `--all` for the whole context.               |
| `sweetpad context alias`     | Name a destination (`context alias work-phone <UDID>`), then use `--on work-phone` anywhere. |
| `sweetpad open <what>`       | Open the project in `xcode`, the `sim` window, the `dd` (DerivedData) folder, or your `config` file. |

### Maintenance and integration

| Command                        | What it does                                                        |
| ------------------------------- | ---------------------------------------------------------------------- |
| `sweetpad derived-data path`    | Print this project's DerivedData folder (`--all` for the whole store). Alias: `dd`. |
| `sweetpad derived-data size`    | Report DerivedData's on-disk size.                                    |
| `sweetpad derived-data purge`   | Delete this project's DerivedData folder, or the whole store with `--all` (`--yes` skips the prompt). |
| `sweetpad merge install`        | Register git merge drivers that resolve `.pbxproj` and `Package.resolved` conflicts semantically (`--global` for all repos). |
| `sweetpad merge run`            | Resolve conflicted project files in the current merge by hand.        |
| `sweetpad bsp init`             | Write `buildServer.json` so SourceKit-LSP autocomplete works in any editor. For a Swift package that lists no macOS, name its SDK in `.sourcekit-lsp/config.json`. |
| `sweetpad bsp doctor`           | Check the autocomplete wiring.                                        |
| `sweetpad dap init`             | Write Neovim's or Zed's debug adapter entry, so the editor's debugger builds and runs the app. See [Editor debugging](./editor-debugging.md). |
| `sweetpad dap doctor`           | Check that Xcode's lldb-dap can serve a debug session.                |
| `sweetpad hot status`           | Report whether the hot-reload port is free, and which process holds it. |
| `sweetpad hot reset`            | End a hot-reload listener a dead `--hot` session left behind (`--force` for a non-sweetpad holder). |
| `sweetpad completions <shell>`  | Generate completions for bash, zsh, fish, elvish, or PowerShell.      |
| `sweetpad self-update`          | Update sweetpad. Runs brew upgrade for a Homebrew install, and prints the mise upgrade command for a mise one. |
| `sweetpad feedback submit`      | Send the maintainer a problem report an agent wrote, once you approve it. `--dry-run` prints the exact payload and a digest; `--approve <digest>` sends it. See [Feedback reports](./feedback.md). |
| `sweetpad feedback off`         | Turn feedback reports off (`on` turns them back on, `status` says which is in effect). |
| `sweetpad help [topic]`         | Built-in guides: `config`, `environment`, `exit-codes`, `destinations`, `hot-reload`, `feedback`. |
| `sweetpad vscode <method>`      | Drive a running VSCode window. See [Agent CLI & RPC server](./agent-cli.md). |

## Global flags

These work on every command:

| Flag                 | What it does                                                                                    |
| --------------------- | -------------------------------------------------------------------------------------------------- |
| `-C <dir>`            | Run as if started in that folder, like `git -C`.                                                  |
| `-o, --output <mode>` | Output mode: `human` (default), `json`, `ndjson`, or `quiet`.                                     |
| `--json`              | Shorthand for `-o json`.                                                                           |
| `--non-interactive`   | Never prompt; missing choices become errors. Auto-enabled when `CI` is set.                        |
| `--gh-annotations`    | Emit GitHub Actions annotations for build/test errors. Not combinable with `-o json`/`ndjson`.     |
| `--developer-dir <dir>` | Pin the Xcode to use (same as the `DEVELOPER_DIR` environment variable).                          |
| `--no-color`          | Disable colored output (also honors `NO_COLOR`).                                                   |
| `-v, --verbose`       | Show raw tool output.                                                                              |
| `-q, --quiet`         | Suppress progress chatter (wins over `--verbose`).                                                 |

`-v` and `-q` are SweetPad's own flags. To pass `xcodebuild`'s `-verbose` or `-quiet`, put it after
`--`, as in `sweetpad build -- -quiet`. Swift Build has no such flags, so on that engine
`-- -verbose` and `-- -quiet` work like `-v` and `-q`. There, `-v` also prints each task's command
line and the output of tasks that report no warning or error, which is what `xcodebuild`'s log shows.

Commands that build or run also take targeting flags: `--workspace`, `--project`, `--scheme`,
`--configuration`, `--sdk`, and the two ways to say where: `--destination` (a raw specifier) or
`--on` (a human-friendly reference; the two are mutually exclusive).

## Environment variables

Every targeting flag has an environment-variable twin, so CI pipelines can set the context once:
`SWEETPAD_WORKSPACE`, `SWEETPAD_PROJECT`, `SWEETPAD_SCHEME`, `SWEETPAD_CONFIGURATION`,
`SWEETPAD_DESTINATION`, `SWEETPAD_ON`, `SWEETPAD_SDK`, and `SWEETPAD_IF_BUSY`. `SWEETPAD_NONINTERACTIVE=1` (or `CI=1`)
turns prompts into errors. `SWEETPAD_ASC_KEY_ID`, `SWEETPAD_ASC_ISSUER_ID`, `SWEETPAD_ASC_KEY_PATH`
and `SWEETPAD_ASC_KEY` supply the App Store Connect API key for `upload` and `notarize`. `NO_COLOR` and `CLICOLOR_FORCE` control color. Run
`sweetpad help environment` for the full story.

## Configuration files

Three layers, from personal to shared:

- **`~/.config/sweetpad/config.toml`**: your personal defaults. A `[defaults]` table for global
  values, plus `[projects."<path to .xcodeproj/.xcworkspace/Package.swift>"]` tables for per-project
  overrides. It's yours: the only thing SweetPad writes there is the `[feedback]` table, when you run
  `sweetpad feedback off` or `on`.
- **`sweetpad.toml`** next to the project: team defaults, meant to be committed. Same keys
  (`scheme`, `configuration`, `destination`, `sdk`), plus `developer_dir` and `[run]`, `[format]`,
  `[testing]`, and `[xcodebuild]` tables.
- **Remembered state**: the answers you gave to interactive prompts, stored per project. Inspect and
  change it with `sweetpad context`, not by editing files.

When the same value is set in several places, the most explicit one wins:

```
flag  >  environment variable  >  config.toml  >  sweetpad.toml  >  remembered answer  >  auto-detect
```

Typos are never silently ignored: unknown keys produce a warning on every run. See
`sweetpad help config` for every key.

## Destinations

`--on` accepts plain descriptions and resolves them against your live device list:

| You write                  | You get                                            |
| --------------------------- | ----------------------------------------------------- |
| `--on "iPhone 16 Pro"`      | The simulator or device with the closest name.       |
| `--on booted`               | Whatever simulator is already running.               |
| `--on mac`                  | Your Mac (for macOS schemes).                        |
| `--on device`               | Your connected physical device.                      |
| `--on ios` / `--on visionos` | The newest simulator of that platform. `watchos` and `tvos` work too. |
| `--on work-phone`           | An alias you created with `sweetpad context alias`.  |
| `--on <UDID>`               | That exact simulator or device.                      |

`--destination` takes the raw, exact form instead, such as
`platform=iOS Simulator,name=iPhone 16 Pro` or `platform=macOS`. That is handy in CI, where fuzzy
matching would be a liability. `sweetpad devices` prints a copy-paste-ready specifier for everything
it lists.

## Exit codes and JSON output

| Code | Meaning                                                            |
| ---- | -------------------------------------------------------------------- |
| 0    | Success.                                                             |
| 1    | Generic failure.                                                     |
| 2    | Usage error: bad flags or arguments.                                 |
| 3    | The build or the tests failed.                                       |
| 4    | Couldn't resolve a target: unknown scheme, destination, simulator…   |
| 5    | A required tool is missing (xcodebuild, simctl, …).                  |
| 6    | Cancelled by you: a declined prompt, or Ctrl-C during a run's build. |

With `-o json`, stdout contains one result envelope. Success uses `{"schema": 1, "ok": true, "data": …}`.
Errors use `{"schema": 1, "ok": false, "error": {"code", "message"}}` where the code mirrors the
exit-code taxonomy. `-o ndjson` streams one JSON event per line and ends with a result event, which helps
for long commands like builds where you want progress as it happens.

:::tip

A failed test suite exits with code 3. The JSON envelope and final NDJSON result both contain `ok: false`, the error, and the available test summary in `data`.

:::

## sweetpad project new

Scaffolds a minimal SwiftUI app. With no flags on a terminal it runs a short wizard; any flag you pass
skips its question.

| Flag                        | Default                | What it does                              |
| ---------------------------- | ---------------------- | -------------------------------------------- |
| `--platform <ios\|macos>`    | `ios`                  | Target platform.                            |
| `--bundle-id <id>`           | `com.example.<Name>`   | Bundle identifier.                          |
| `--deployment-target <ver>`  | iOS 17.0 / macOS 14.0  | Minimum OS version.                         |
| `--current-dir`              | off                    | Scaffold into the current folder instead of a new one. |
| `--no-git`                   | off                    | Skip the initial git init.                   |
| `--force`                    | off                    | Allow scaffolding into a non-empty folder.   |
