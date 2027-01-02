import path from "node:path";

import * as sweetpadLib from "@sweetpad/native";
import * as vscode from "vscode";

import { detectWorkspaceType, getXcodeBuildDestinationString } from "../build/utils.js";
import {
  getDeveloperDir,
  getTestTargetSettingsViaXcodebuild,
  getXcodeBuildCommand,
  isXcodeBuildCommandCustomized,
} from "../common/cli/scripts.js";
import { getWorkspaceConfig } from "../common/config.js";
import { ExtensionError } from "../common/errors.js";
import { exec } from "../common/exec.js";
import { commonLogger } from "../common/logger.js";
import { getShellDeveloperDir } from "../common/tasks/shell-env.js";
import { TEST_SESSION_FIELD } from "../debugger/provider.js";
import { quoteLldbArgument, quotePythonString } from "../debugger/utils.js";
import type { Destination } from "../destination/types.js";

/** What lldb-dap prints once it waits for the process. */
const WAITING_REGEXP = /Waiting to attach/;
/** What CodeLLDB prints once it has attached. */
const ATTACHED_REGEXP = /Attached to process (\d+)/;
/** How long CodeLLDB, which doesn't say when it waits, has to get there, in milliseconds. */
const CODELLDB_TIMEOUT = 3000;
/** How long to wait for lldb-dap to say so before running the tests anyway, in milliseconds. */
const LLDB_DAP_TIMEOUT = 60_000;
/** How long CodeLLDB has to start its server, in milliseconds. */
const CODELLDB_SERVER_TIMEOUT = 1000;
/** How long CodeLLDB has to quit without its server, in milliseconds. */
const CODELLDB_EXIT_TIMEOUT = 1000;
/** How long the debugger waits for the tests to start on a device, in seconds. The end of the run ends it too. */
const DEVICE_ATTACH_TIMEOUT = 24 * 60 * 60;

/**
 * The platform folder in Xcode with the process that runs tests without an app on the destination. Devices have none.
 */
function getPlatformName(destination: Destination): string | undefined {
  switch (destination.type) {
    case "macOS":
      return "MacOSX";
    case "iOSSimulator":
      return "iPhoneSimulator";
    case "watchOSSimulator":
      return "WatchSimulator";
    case "tvOSSimulator":
      return "AppleTVSimulator";
    case "visionOSSimulator":
      return "XRSimulator";
    case "iOSDevice":
      return undefined;
    default:
      throw new ExtensionError("Tests can be debugged on this Mac, on simulators and on iPhones and iPads.");
  }
}

/**
 * Fail when tests can't be debugged on `destination`
 */
export function assertDebuggableDestination(destination: Destination): void {
  getPlatformName(destination);
  if (destination.type === "iOSDevice" && !destination.supportsDevicectl) {
    throw new ExtensionError(
      `Tests can be debugged on devices with iOS 17 and later. ${destination.name} has iOS ${destination.osVersion}.`,
    );
  }
}

/**
 * The fields of a debug configuration that attach to the next process of `executable` on a device. LLDB's own
 * `waitFor` only looks at this Mac.
 */
function getDeviceAttachFields(options: { executable: string; udid: string }): Partial<vscode.DebugConfiguration> {
  const { executable, udid } = options;
  const attachCommands = [
    `device select ${udid}`,
    `device process attach --waitfor --name ${quoteLldbArgument(path.basename(executable))}`,
  ].map((command) => `script lldb.debugger.HandleCommand(${quotePythonString(command)})`);
  // What lldb-dap prints itself when it's the one that waits
  attachCommands.splice(1, 0, `script print("Waiting to attach to the tests")`);
  return {
    initCommands: [
      "platform select remote-ios",
      // Without Xcode's copy of the system libraries, LLDB reads their symbols from the device, for minutes
      "settings set target.memory-module-load-level minimal",
    ],
    attachCommands: attachCommands,
    // The stop that comes with attaching, which would show up as one of the tests
    postRunCommands: ["process handle SIGSTOP --pass false --stop false --notify false"],
    // For lldb-dap, in seconds. It gives up after 30, and installing a large app takes longer.
    timeout: DEVICE_ATTACH_TIMEOUT,
  };
}

/**
 * The settings of `target` that say what runs its tests
 */
async function getTargetSettings(options: {
  target: string;
  project: string | undefined;
  scheme: string;
  xcworkspace: string;
  workspaceRoot: string;
  configuration: string;
  destination: Destination;
  /** The Xcode of a custom `xcodebuild`. */
  developerDir: string | undefined;
}): Promise<Record<string, string>> {
  const { target, project, xcworkspace, workspaceRoot, developerDir } = options;
  const destination = getXcodeBuildDestinationString({ destination: options.destination });
  const viaXcodebuild = async () =>
    (await getTestTargetSettingsViaXcodebuild({ ...options, destination }))?.settings ?? {};

  // A script can build somewhere else, unlike the `xcodebuild` of another Xcode
  if (isXcodeBuildCommandCustomized() && !developerDir) {
    return await viaXcodebuild();
  }
  try {
    const targets = sweetpadLib.buildSettings({
      // Several projects of a workspace can have a target of the same name
      ...(xcworkspace.endsWith(".xcworkspace") ? { workspace: xcworkspace, project } : { project: xcworkspace }),
      target: target,
      configuration: options.configuration,
      destination: destination,
      workingDirectory: workspaceRoot,
      keys: ["TEST_HOST", "PRODUCT_TYPE", "PRODUCT_NAME", "BUILT_PRODUCTS_DIR"],
      xcode: developerDir ?? (await getShellDeveloperDir(workspaceRoot)),
    });
    return targets[0]?.settings ?? {};
  } catch (error) {
    if (getWorkspaceConfig("system.xcodebuildFallback")) {
      commonLogger.warn("Failed to read the settings of a test target, asking xcodebuild", { target, error });
      return await viaXcodebuild();
    }
    const message = error instanceof Error ? error.message : String(error);
    throw new ExtensionError(`The app that runs the tests of ${target} can't be found: ${message}`);
  }
}

/**
 * The executable that runs the tests of `target`: its app, the runner that Xcode makes for UI tests, or Xcode's
 * own `xctest`. Undefined on a device when the tests have no app, which Xcode then refuses to run. `container` is the
 * project or the package that the target is in, if it's known.
 */
export async function getTestExecutable(options: {
  target: string;
  container: string | undefined;
  scheme: string;
  xcworkspace: string;
  workspaceRoot: string;
  configuration: string;
  destination: Destination;
}): Promise<string | undefined> {
  const { container, xcworkspace, destination } = options;

  // `xcodebuild` can be set to that of another Xcode
  let developerDir = /^(.+\/Contents\/Developer)\/usr\/bin\/xcodebuild$/.exec(getXcodeBuildCommand())?.[1];

  // The container of a project that was opened on its own ends with a slash
  const isInProject = container === undefined || path.basename(container).endsWith(".xcodeproj");
  if (isInProject && detectWorkspaceType(xcworkspace) === "xcode") {
    const settings = await getTargetSettings({ ...options, project: container, developerDir });
    if (settings.PRODUCT_TYPE === "com.apple.product-type.bundle.ui-testing") {
      const runner = `${settings.PRODUCT_NAME}-Runner`;
      const directory = destination.type === "macOS" ? path.join("Contents", "MacOS") : "";
      return path.join(settings.BUILT_PRODUCTS_DIR, `${runner}.app`, directory, runner);
    }
    if (settings.TEST_HOST) {
      return path.normalize(settings.TEST_HOST);
    }
    developerDir ??= settings.DEVELOPER_DIR;
  }

  const platform = getPlatformName(destination);
  if (platform === undefined) {
    return undefined;
  }
  developerDir ??= await getDeveloperDir({ workspaceRoot: options.workspaceRoot });
  // `DEVELOPER_DIR` can name the app
  if (developerDir?.replace(/\/$/, "").endsWith(".app")) {
    developerDir = path.join(developerDir, "Contents", "Developer");
  }
  if (!developerDir) {
    throw new ExtensionError("Xcode was not found. Select it with 'xcode-select'.");
  }
  return path.join(developerDir, "Platforms", `${platform}.platform`, "Developer/Library/Xcode/Agents/xctest");
}

type Process = { pid: number; parentPid: number; executable: string };

async function getProcesses(): Promise<Process[]> {
  // Without the arguments, which can have secrets that end up in the log
  const output = await exec({ command: "ps", args: ["-axwwo", "pid=,ppid=,comm="], cwd: null });
  return [...output.matchAll(/^ *(\d+) +(\d+) +(.*)$/gm)].map(([, pid, parentPid, executable]) => ({
    pid: Number.parseInt(pid, 10),
    parentPid: Number.parseInt(parentPid, 10),
    executable: executable,
  }));
}

/** The processes of CodeLLDB's sessions in this window. Its extension starts them in the process SweetPad is in. */
async function getCodelldbPids(): Promise<number[]> {
  const processes = await getProcesses();
  return processes
    .filter(({ parentPid, executable }) => parentPid === process.pid && path.basename(executable) === "codelldb")
    .map(({ pid }) => pid);
}

/**
 * Resolves once CodeLLDB has its server, or after a while. Stopped before that it hangs, and ending it then makes
 * VS Code show an error.
 */
async function waitForCodelldbServer(pid: number): Promise<void> {
  const end = Date.now() + CODELLDB_SERVER_TIMEOUT;
  while (Date.now() < end) {
    const processes = await getProcesses();
    if (processes.some((server) => isServerOf(server, pid))) {
      return;
    }
    await new Promise((resolve) => setTimeout(resolve, 50));
  }
}

function isServerOf(server: Process, codelldbPid: number): boolean {
  return server.parentPid === codelldbPid && path.basename(server.executable) === "debugserver";
}

/**
 * End CodeLLDB when it still waits for a process. It doesn't on its own when its session is stopped, and would
 * attach to the next test run and make that fail.
 */
async function endWaitingCodelldb(pid: number): Promise<void> {
  // Without its server CodeLLDB quits quietly. VS Code shows an error when CodeLLDB itself is ended.
  for (const server of await getProcesses()) {
    if (isServerOf(server, pid)) {
      process.kill(server.pid, "SIGTERM");
    }
  }
  await new Promise((resolve) => setTimeout(resolve, CODELLDB_EXIT_TIMEOUT));
  if ((await getCodelldbPids()).includes(pid)) {
    process.kill(pid, "SIGTERM");
  }
}

/**
 * A debug session that attaches to the process of a test run as soon as there is one
 */
export class TestDebugSession {
  private static lastId = 0;

  private readonly id = `${++TestDebugSession.lastId}`;
  private session: vscode.DebugSession | undefined;
  /** Resolves once there is a session, or there won't be one. */
  private isSettled: Promise<unknown> = Promise.resolve();
  /** The process of this session, if it's one of CodeLLDB. */
  private codelldbPid: Promise<number | undefined> = Promise.resolve(undefined);
  private executable: string | undefined;
  private isOnDevice = false;
  /** The process that runs the tests, once the debugger has attached to it. */
  private testPid: number | undefined;
  private isStopped = false;
  private isAttached = false;
  private readonly subscriptions: vscode.Disposable[] = [];

  /** Whether the debugger attached to the tests. */
  get hasAttached(): boolean {
    return this.isAttached;
  }

  /**
   * Resolves once the debugger waits for `executable`, or the run is canceled. The former is before the session
   * has started, which takes the process that only comes with the test run.
   */
  async start(options: {
    executable: string;
    destination: Destination;
    name: string;
    folder: vscode.WorkspaceFolder | undefined;
    /** The run to cancel when the session is stopped. */
    run: vscode.TestRun | undefined;
    token: vscode.CancellationToken;
  }): Promise<void> {
    const { executable, destination, name, folder, run, token } = options;
    if (destination.type === "macOS") {
      try {
        sweetpadLib.checkExecutableAhead(executable);
      } catch (error) {
        // The debugger may still attach in time
        commonLogger.warn("Failed to have macOS check the app of the tests", { error });
      }
    }

    this.executable = executable;
    this.isOnDevice = destination.type === "iOSDevice";
    const otherCodelldbPids = await getCodelldbPids();
    if (token.isCancellationRequested) {
      return;
    }
    let onSession: (() => void) | undefined;
    const hasSession = new Promise<void>((resolve) => (onSession = resolve));
    const isWaiting = new Promise<void>((resolve) => {
      this.watch({ otherCodelldbPids, onSession: () => onSession?.(), onWaiting: resolve });
      this.subscriptions.push(token.onCancellationRequested(() => resolve()));
    });
    const configuration: vscode.DebugConfiguration = {
      type: "sweetpad-lldb",
      request: "attach",
      name: name,
      program: executable,
      ...(destination.type === "iOSDevice"
        ? getDeviceAttachFields({ executable, udid: destination.udid })
        : { waitFor: true }),
      [TEST_SESSION_FIELD]: this.id,
    };
    // `testRun` is newer than the oldest VS Code that SweetPad supports, which ignores it
    const sessionOptions = { testRun: run } as vscode.DebugSessionOptions;
    const isStarted = vscode.debug.startDebugging(folder, configuration, sessionOptions);
    const isFailed = (async () => {
      if (await isStarted) {
        this.isAttached = true;
        return;
      }
      // VS Code or the provider has said why, unless it is that the run has ended
      throw new ExtensionError("The debugger didn't start.");
    })();
    this.isSettled = Promise.race([hasSession, isFailed.catch(() => {})]);
    isFailed.catch((error: unknown) => commonLogger.debug("The test debug session ended early", { error }));
    await Promise.race([isWaiting, isFailed]);
  }

  /** Follow what VS Code and the debugger say to each other. */
  private watch(options: { otherCodelldbPids: number[]; onSession: () => void; onWaiting: () => void }): void {
    const { otherCodelldbPids, onSession, onWaiting } = options;
    let timer: NodeJS.Timeout | undefined;
    this.subscriptions.push(
      { dispose: () => clearTimeout(timer) },
      vscode.debug.registerDebugAdapterTrackerFactory("*", {
        createDebugAdapterTracker: (session) => {
          if (session.configuration[TEST_SESSION_FIELD] !== this.id) {
            return undefined;
          }
          this.session = session;
          onSession();
          return {
            onWillReceiveMessage: (message: { type?: string; command?: string }) => {
              if (message.type === "request" && message.command === "attach") {
                timer = setTimeout(onWaiting, session.type === "lldb" ? CODELLDB_TIMEOUT : LLDB_DAP_TIMEOUT);
                if (session.type === "lldb") {
                  this.codelldbPid = getCodelldbPids().then(
                    (pids) => {
                      const added = pids.filter((pid) => !otherCodelldbPids.includes(pid));
                      // With another session that started meanwhile, there is no telling which one is this
                      return added.length === 1 ? added[0] : undefined;
                    },
                    () => undefined,
                  );
                }
              }
            },
            onDidSendMessage: (message: { event?: string; body?: { output?: string; systemProcessId?: number } }) => {
              const output = message.event === "output" ? (message.body?.output ?? "") : "";
              const attached = ATTACHED_REGEXP.exec(output);
              if (WAITING_REGEXP.test(output)) {
                onWaiting();
              } else if (attached) {
                this.testPid = Number.parseInt(attached[1], 10);
              } else if (message.event === "process") {
                this.testPid = message.body?.systemProcessId;
              }
            },
          };
        },
      }),
      vscode.debug.onDidTerminateDebugSession((session) => {
        if (session.id === this.session?.id) {
          this.isStopped = true;
        }
      }),
    );
  }

  /**
   * End the session, and the tests in it, if they haven't on their own. Call it once the run is over. A session that
   * still waits would attach to the next test run.
   */
  async stop(): Promise<void> {
    // A run can be canceled before VS Code has made the session, which it then still does
    await this.isSettled;
    const codelldbPid = this.isAttached ? undefined : await this.codelldbPid;
    if (this.session && !this.isStopped) {
      if (codelldbPid !== undefined) {
        await waitForCodelldbServer(codelldbPid).catch((error: unknown) => {
          commonLogger.warn("Failed to look for CodeLLDB's server", { error });
        });
      }
      await vscode.debug.stopDebugging(this.session);
    }
    if (codelldbPid !== undefined && !this.isAttached) {
      try {
        await endWaitingCodelldb(codelldbPid);
      } catch (error) {
        // It may have quit in the meantime
        commonLogger.warn("Failed to end CodeLLDB", { error });
      }
    }
    await this.endTests();
    for (const subscription of this.subscriptions) {
      subscription.dispose();
    }
  }

  /**
   * End the process of the tests if the run has left it behind. One that was at a breakpoint stays suspended, and
   * the next session could attach to it instead of the new tests.
   */
  private async endTests(): Promise<void> {
    // On a device the number means nothing here, and the tests end with the session
    if (this.testPid === undefined || this.executable === undefined || this.isOnDevice) {
      return;
    }
    try {
      const processes = await getProcesses();
      const test = processes.find(({ pid }) => pid === this.testPid);
      // Something else can have the number by now
      if (!test || path.basename(test.executable) !== path.basename(this.executable)) {
        return;
      }
      // The debugger goes by the name, and could have got one that another command still runs. Without its
      // `xcodebuild`, that of this run belongs to `launchd`, which is a simulator's own there.
      const parent = processes.find(({ pid }) => pid === test.parentPid);
      if (test.parentPid === 1 || (parent && path.basename(parent.executable).startsWith("launchd"))) {
        process.kill(test.pid, "SIGKILL");
      }
    } catch (error) {
      // It may have quit in the meantime
      commonLogger.warn("Failed to end the tests", { error });
    }
  }
}
