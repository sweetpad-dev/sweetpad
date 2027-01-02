import * as sweetpadLib from "@sweetpad/native";
import { beforeEach, describe, expect, it, vi } from "vitest";
import * as vscode from "vscode";

import {
  type XcodeBuildSettings,
  getTestTargetSettingsViaXcodebuild,
  getXcodeBuildCommand,
} from "../common/cli/scripts";
import { getWorkspaceConfig } from "../common/config";
import { exec } from "../common/exec";
import type { Destination } from "../destination/types";
import { TestDebugSession, assertDebuggableDestination, getTestExecutable } from "./debug";

vi.mock("../common/logger", () => ({
  commonLogger: { log: vi.fn(), warn: vi.fn(), error: vi.fn(), debug: vi.fn() },
}));

vi.mock("../common/cli/scripts", () => ({
  getDeveloperDir: async () => "/Xcode/Contents/Developer",
  getXcodeBuildCommand: vi.fn(() => "xcodebuild"),
  isXcodeBuildCommandCustomized: () => getXcodeBuildCommand() !== "xcodebuild",
  getTestTargetSettingsViaXcodebuild: vi.fn(),
}));
vi.mock("../common/tasks/shell-env", () => ({ getShellDeveloperDir: async () => undefined, getShellEnv: vi.fn() }));
vi.mock("../common/config", () => ({ getWorkspaceConfig: vi.fn() }));
vi.mock("../common/exec", () => ({ exec: vi.fn(async () => "") }));
vi.mock("@sweetpad/native", () => ({ buildSettings: vi.fn(), checkExecutableAhead: vi.fn() }));

const MAC = { type: "macOS", name: "My Mac", arch: "arm64" } as unknown as Destination;
const SIMULATOR = { type: "iOSSimulator", udid: "1234", name: "iPhone 17" } as unknown as Destination;
const DEVICE = {
  type: "iOSDevice",
  udid: "1234",
  name: "My iPhone",
  osVersion: "27.2",
  supportsDevicectl: true,
} as unknown as Destination;

const XCTEST = "Developer/Library/Xcode/Agents/xctest";

describe("getTestExecutable", () => {
  function resolve(options: {
    settings?: Record<string, string>;
    destination?: Destination;
    container?: string;
    xcworkspace?: string;
  }) {
    vi.mocked(sweetpadLib.buildSettings).mockReturnValue([{ target: "AppTests", settings: options.settings ?? {} }]);
    return getTestExecutable({
      target: "AppTests",
      container: options.container ?? "/repo/App.xcodeproj",
      xcworkspace: options.xcworkspace ?? "/repo/App.xcworkspace",
      scheme: "App",
      workspaceRoot: "/repo",
      configuration: "Debug",
      destination: options.destination ?? MAC,
    });
  }

  beforeEach(() => vi.mocked(sweetpadLib.buildSettings).mockClear());

  it("is the app the tests are hosted in", async () => {
    const settings = { TEST_HOST: "/Products/Debug/App.app//App" };
    await expect(resolve({ settings, destination: SIMULATOR })).resolves.toBe("/Products/Debug/App.app/App");
    expect(sweetpadLib.buildSettings).toHaveBeenCalledWith(
      expect.objectContaining({
        workspace: "/repo/App.xcworkspace",
        project: "/repo/App.xcodeproj",
        target: "AppTests",
        configuration: "Debug",
      }),
    );
  });

  it("is the app in a project that was opened on its own", async () => {
    const result = resolve({
      settings: { TEST_HOST: "/Products/Debug/App.app/App" },
      container: "/repo/App.xcodeproj/",
      xcworkspace: "/repo/App.xcodeproj/project.xcworkspace",
    });
    await expect(result).resolves.toBe("/Products/Debug/App.app/App");
  });

  it("is the runner of UI tests", async () => {
    const settings = {
      PRODUCT_TYPE: "com.apple.product-type.bundle.ui-testing",
      PRODUCT_NAME: "AppUITests",
      BUILT_PRODUCTS_DIR: "/Products/Debug",
    };
    const app = "/Products/Debug/AppUITests-Runner.app";
    await expect(resolve({ settings })).resolves.toBe(`${app}/Contents/MacOS/AppUITests-Runner`);
    await expect(resolve({ settings, destination: SIMULATOR })).resolves.toBe(`${app}/AppUITests-Runner`);
  });

  it("is Xcode's xctest without an app, and in a package", async () => {
    const platforms = "/Xcode/Contents/Developer/Platforms";
    await expect(resolve({})).resolves.toBe(`${platforms}/MacOSX.platform/${XCTEST}`);
    vi.mocked(sweetpadLib.buildSettings).mockClear();
    await expect(resolve({ container: "/repo/Kit", destination: SIMULATOR })).resolves.toBe(
      `${platforms}/iPhoneSimulator.platform/${XCTEST}`,
    );
    expect(sweetpadLib.buildSettings).not.toHaveBeenCalled();
  });

  it("is in the Xcode that `xcodebuild` is set to", async () => {
    vi.mocked(getXcodeBuildCommand).mockReturnValue("/Xcode-beta.app/Contents/Developer/usr/bin/xcodebuild");
    try {
      await expect(resolve({})).resolves.toBe(`/Xcode-beta.app/Contents/Developer/Platforms/MacOSX.platform/${XCTEST}`);
      expect(sweetpadLib.buildSettings).toHaveBeenCalledWith(
        expect.objectContaining({ xcode: "/Xcode-beta.app/Contents/Developer" }),
      );
    } finally {
      vi.mocked(getXcodeBuildCommand).mockReturnValue("xcodebuild");
    }
  });

  it("asks a script that stands for `xcodebuild`, which can build elsewhere", async () => {
    vi.mocked(getXcodeBuildCommand).mockReturnValue("/repo/build.sh");
    const ask = vi.mocked(getTestTargetSettingsViaXcodebuild);
    const answer = (settings: Record<string, string>) => ({ target: "AppTests", settings }) as XcodeBuildSettings;
    try {
      ask.mockResolvedValueOnce(answer({ TEST_HOST: "/tmp/dd/App.app/App" }));
      await expect(resolve({})).resolves.toBe("/tmp/dd/App.app/App");
      expect(sweetpadLib.buildSettings).not.toHaveBeenCalled();
      expect(ask).toHaveBeenCalledWith(
        expect.objectContaining({ scheme: "App", target: "AppTests", project: "/repo/App.xcodeproj" }),
      );

      ask.mockResolvedValueOnce(answer({ DEVELOPER_DIR: "/Other.app/Contents/Developer" }));
      await expect(resolve({})).resolves.toBe(`/Other.app/Contents/Developer/Platforms/MacOSX.platform/${XCTEST}`);
    } finally {
      vi.mocked(getXcodeBuildCommand).mockReturnValue("xcodebuild");
    }
  });

  it("only asks `xcodebuild` about a project that can't be read when that is on", async () => {
    const fail = () => {
      vi.mocked(sweetpadLib.buildSettings).mockImplementationOnce(() => {
        throw new Error("no target named AppTests");
      });
    };
    const options = {
      target: "AppTests",
      container: undefined,
      scheme: "App",
      xcworkspace: "/repo/App.xcworkspace",
      workspaceRoot: "/repo",
      configuration: "Debug",
      destination: MAC,
    };
    fail();
    await expect(getTestExecutable(options)).rejects.toThrow("can't be found: no target named AppTests");

    fail();
    vi.mocked(getWorkspaceConfig).mockReturnValueOnce(true);
    const settings = { TEST_HOST: "/Products/App.app/App" };
    vi.mocked(getTestTargetSettingsViaXcodebuild).mockResolvedValueOnce({ settings } as unknown as XcodeBuildSettings);
    await expect(getTestExecutable(options)).resolves.toBe("/Products/App.app/App");
  });

  it("is an app on a device, which has no xctest", async () => {
    const settings = { TEST_HOST: "/Products/Debug-iphoneos/App.app/App" };
    await expect(resolve({ settings, destination: DEVICE })).resolves.toBe("/Products/Debug-iphoneos/App.app/App");
    await expect(resolve({ destination: DEVICE })).resolves.toBeUndefined();
  });
});

describe("assertDebuggableDestination", () => {
  it("takes this Mac, simulators, and devices that devicectl reaches", () => {
    for (const destination of [MAC, SIMULATOR, DEVICE]) {
      expect(() => assertDebuggableDestination(destination)).not.toThrow();
    }
    const old = { ...DEVICE, osVersion: "16.7", supportsDevicectl: false } as unknown as Destination;
    expect(() => assertDebuggableDestination(old)).toThrow("iOS 17 and later. My iPhone has iOS 16.7.");
    const watch = { type: "watchOSDevice" } as unknown as Destination;
    expect(() => assertDebuggableDestination(watch)).toThrow("on simulators and on iPhones and iPads");
  });
});

describe("TestDebugSession", () => {
  /** Starts a session, and returns what stands for VS Code's side of it. */
  async function startSession(executable: string, type = "sweetpad-lldb", destination = MAC, isLate = false) {
    let cancel: (() => void) | undefined;
    const token = {
      isCancellationRequested: false,
      onCancellationRequested: (listener: () => void) => {
        cancel = listener;
        return { dispose: vi.fn() };
      },
    } as unknown as vscode.CancellationToken;
    let tracker: vscode.DebugAdapterTracker | undefined;
    let debugSession: vscode.DebugSession | undefined;
    let settle: ((isStarted: boolean) => void) | undefined;
    let terminated: ((session: vscode.DebugSession) => void) | undefined;
    vi.mocked(vscode.debug.onDidTerminateDebugSession).mockImplementation((listener) => {
      terminated = listener;
      return { dispose: vi.fn() };
    });
    let factory: vscode.DebugAdapterTrackerFactory | undefined;
    vi.mocked(vscode.debug.registerDebugAdapterTrackerFactory).mockImplementation((_, value) => {
      factory = value;
      return { dispose: vi.fn() };
    });
    vi.mocked(vscode.debug.stopDebugging).mockClear();
    vi.mocked(vscode.debug.startDebugging).mockClear();
    vi.mocked(vscode.debug.startDebugging).mockImplementation((_, configuration) => {
      debugSession = { id: "session", type, configuration } as unknown as vscode.DebugSession;
      const other = { id: "other", configuration: {} } as unknown as vscode.DebugSession;
      expect(factory?.createDebugAdapterTracker(other)).toBeUndefined();
      if (!isLate) {
        createSession();
      }
      return new Promise((resolve) => (settle = resolve));
    });
    const createSession = () => {
      tracker = factory?.createDebugAdapterTracker(debugSession!) as vscode.DebugAdapterTracker;
    };
    const session = new TestDebugSession();
    const onStart = vi.fn();
    const started = session
      .start({ executable, destination, name: "Tests", folder: undefined, run: undefined, token })
      .then(onStart) as Promise<void>;
    // Listing the processes comes first
    await vi.waitFor(() => expect(vscode.debug.startDebugging).toHaveBeenCalled());
    return {
      session,
      started,
      onStart,
      createSession,
      cancel: () => cancel?.(),
      send: (message: object) => tracker?.onDidSendMessage?.(message),
      receive: (message: object) => tracker?.onWillReceiveMessage?.(message),
      settle: (isStarted: boolean) => settle?.(isStarted),
      terminate: () => debugSession && terminated?.(debugSession),
    };
  }

  it("is ready once the debugger waits, before there is a process", async () => {
    const { session, started, onStart, send } = await startSession("/xctest");
    send({ type: "event", event: "output", body: { output: "Starting" } });
    await Promise.resolve();
    expect(onStart).not.toHaveBeenCalled();
    send({ type: "event", event: "output", body: { output: 'Waiting to attach to "xctest"...' } });
    await started;
    expect(session.hasAttached).toBe(false);
    await session.stop();
    expect(vscode.debug.stopDebugging).toHaveBeenCalledTimes(1);
  });

  it("has macOS check a new app before the debugger waits for it", async () => {
    const check = vi.mocked(sweetpadLib.checkExecutableAhead).mockClear();
    check.mockImplementationOnce(() => {
      expect(vscode.debug.startDebugging).not.toHaveBeenCalled();
      throw new Error("Permission denied");
    });
    vi.mocked(vscode.debug.startDebugging).mockClear();
    await startSession("/App.app/Contents/MacOS/App");
    expect(check).toHaveBeenCalledWith("/App.app/Contents/MacOS/App");

    check.mockClear();
    await startSession("/App.app/App", "sweetpad-lldb", SIMULATOR);
    expect(check).not.toHaveBeenCalled();
  });

  it("has the debugger wait on the device that the tests run on", async () => {
    const kill = vi.spyOn(process, "kill").mockReturnValue(true);
    try {
      const { session, started, settle, send } = await startSession("/App.app/My App", "sweetpad-lldb", DEVICE);
      const configuration = vi.mocked(vscode.debug.startDebugging).mock.calls[0][1] as vscode.DebugConfiguration;
      expect(configuration).toMatchObject({
        program: "/App.app/My App",
        initCommands: ["platform select remote-ios", "settings set target.memory-module-load-level minimal"],
        attachCommands: [
          "script lldb.debugger.HandleCommand('device select 1234')",
          `script print("Waiting to attach to the tests")`,
          `script lldb.debugger.HandleCommand('device process attach --waitfor --name "My App"')`,
        ],
      });
      expect(configuration.waitFor).toBeUndefined();
      send({ type: "event", event: "output", body: { output: "Waiting to attach to the tests\n" } });
      await started;

      // A process of this Mac can have the same number
      send({ type: "event", event: "process", body: { systemProcessId: 30 } });
      settle(true);
      vi.mocked(exec).mockResolvedValue("   30 1 /App.app/My App");
      await session.stop();
      expect(kill).not.toHaveBeenCalled();
    } finally {
      kill.mockRestore();
      vi.mocked(exec).mockResolvedValue("");
    }
  });

  it("doesn't wait for the debugger of a canceled run", async () => {
    const { started, cancel } = await startSession("/xctest");
    cancel();
    await started;
  });

  it("gives CodeLLDB, which doesn't say that it waits, some time", async () => {
    vi.useFakeTimers();
    try {
      const { started, onStart, receive } = await startSession("/xctest", "lldb");
      receive({ type: "request", command: "attach" });
      await vi.advanceTimersByTimeAsync(1000);
      expect(onStart).not.toHaveBeenCalled();
      await vi.advanceTimersByTimeAsync(2000);
      await started;
    } finally {
      vi.useRealTimers();
    }
  });

  it("doesn't start for a run that is already canceled", async () => {
    vi.mocked(vscode.debug.startDebugging).mockClear();
    const session = new TestDebugSession();
    const token = { isCancellationRequested: true } as vscode.CancellationToken;
    await session.start({
      executable: "/xctest",
      destination: MAC,
      name: "Tests",
      folder: undefined,
      run: undefined,
      token,
    });
    await session.stop();
    expect(vscode.debug.startDebugging).not.toHaveBeenCalled();
  });

  it("stops a session that only comes after the run was canceled", async () => {
    const { session, started, cancel, createSession } = await startSession("/xctest", "sweetpad-lldb", MAC, true);
    cancel();
    await started;
    const stopped = session.stop();
    await Promise.resolve();
    expect(vscode.debug.stopDebugging).not.toHaveBeenCalled();
    createSession();
    await stopped;
    expect(vscode.debug.stopDebugging).toHaveBeenCalledTimes(1);
  });

  it.each([false, true])("ends the server of a CodeLLDB that still waits (session stopped: %s)", async (isStopped) => {
    const lines = [
      `${process.pid} 1 /Applications/Visual Studio Code.app/Code Helper`,
      `  10 ${process.pid} /extensions/vadimcn.vscode-lldb/adapter/codelldb`,
      "  11 10 /Xcode/LLDB.framework/Resources/debugserver",
    ];
    const own = [
      `  20 ${process.pid} /extensions/vadimcn.vscode-lldb/adapter/codelldb`,
      "  21 20 /Xcode/LLDB.framework/Resources/debugserver",
    ];
    vi.mocked(exec).mockResolvedValue(lines.join("\n"));
    const kill = vi.spyOn(process, "kill").mockImplementation(() => {
      vi.mocked(exec).mockResolvedValue(lines.join("\n"));
      return true;
    });
    try {
      const { session, started, cancel, receive, terminate } = await startSession("/xctest", "lldb");
      vi.mocked(exec).mockResolvedValue([...lines, ...own].join("\n"));
      receive({ type: "request", command: "attach" });
      await Promise.resolve();
      // A session that was started later
      const later = `  40 ${process.pid} /extensions/vadimcn.vscode-lldb/adapter/codelldb`;
      const servers = ["  41 40 /Xcode/LLDB.framework/Resources/debugserver"];
      vi.mocked(exec).mockResolvedValue([...lines, ...own, later, ...servers].join("\n"));
      cancel();
      await started;
      if (isStopped) {
        terminate();
      }
      await session.stop();
      expect(kill.mock.calls).toEqual([[21, "SIGTERM"]]);
    } finally {
      kill.mockRestore();
      vi.mocked(exec).mockResolvedValue("");
    }
  });

  it("only stops a CodeLLDB session once that has its server", async () => {
    const { session, started, cancel, receive } = await startSession("/xctest", "lldb");
    const codelldb = `20 ${process.pid} /adapter/codelldb`;
    vi.mocked(exec).mockResolvedValue(codelldb);
    receive({ type: "request", command: "attach" });
    cancel();
    await started;
    const kill = vi.spyOn(process, "kill").mockReturnValue(true);
    try {
      const stopped = session.stop();
      await new Promise((resolve) => setTimeout(resolve, 120));
      expect(vscode.debug.stopDebugging).not.toHaveBeenCalled();
      vi.mocked(exec).mockResolvedValue(`${codelldb}\n21 20 /debugserver`);
      await vi.waitFor(() => expect(vscode.debug.stopDebugging).toHaveBeenCalledTimes(1));
      vi.mocked(exec).mockResolvedValue("");
      await stopped;
    } finally {
      kill.mockRestore();
      vi.mocked(exec).mockResolvedValue("");
    }
  });

  it("leaves CodeLLDB alone when it can't tell which session is which", async () => {
    const kill = vi.spyOn(process, "kill").mockReturnValue(true);
    try {
      const { session, started, cancel, receive } = await startSession("/xctest", "lldb");
      const pids = [20, 30];
      const lines = pids.flatMap((pid) => [
        `${pid} ${process.pid} /adapter/codelldb`,
        `${pid + 1} ${pid} /debugserver`,
      ]);
      vi.mocked(exec).mockResolvedValue(lines.join("\n"));
      receive({ type: "request", command: "attach" });
      cancel();
      await started;
      await session.stop();
      expect(kill).not.toHaveBeenCalled();
    } finally {
      kill.mockRestore();
      vi.mocked(exec).mockResolvedValue("");
    }
  });

  it.each([
    ["sweetpad-lldb", { type: "event", event: "process", body: { systemProcessId: 30 } }],
    ["lldb", { type: "event", event: "output", body: { output: "Attached to process 30\n" } }],
  ])("ends the tests that a stopped %s session leaves behind", async (type, message) => {
    const kill = vi.spyOn(process, "kill").mockReturnValue(true);
    try {
      const { session, started, settle, send } = await startSession("/Agents/xctest", type);
      send(message);
      settle(true);
      await started;
      vi.mocked(exec).mockResolvedValue("   30 1 /Agents/xctest\n   31 1 /Agents/xctest");
      await session.stop();
      expect(kill.mock.calls).toEqual([[30, "SIGKILL"]]);

      kill.mockClear();
      vi.mocked(exec).mockResolvedValue("   30 9 /Agents/xctest\n    9 1 /Runtimes/iOS.simruntime/sbin/launchd_sim");
      await session.stop();
      expect(kill.mock.calls).toEqual([[30, "SIGKILL"]]);

      kill.mockClear();
      for (const other of ["   30 1 /Applications/Else", "   30 9 /Agents/xctest\n    9 1 /usr/bin/swift-test", ""]) {
        vi.mocked(exec).mockResolvedValue(other);
        await session.stop();
      }
      expect(kill).not.toHaveBeenCalled();
    } finally {
      kill.mockRestore();
      vi.mocked(exec).mockResolvedValue("");
    }
  });

  it("leaves a session that has ended alone", async () => {
    const { session, started, settle, terminate } = await startSession("/xctest");
    settle(true);
    await started;
    expect(session.hasAttached).toBe(true);
    terminate();
    await session.stop();
    expect(vscode.debug.stopDebugging).not.toHaveBeenCalled();
  });

  it("fails when the session can't start", async () => {
    const { started, settle } = await startSession("/xctest");
    settle(false);
    await expect(started).rejects.toThrow("The debugger didn't start.");
  });
});
