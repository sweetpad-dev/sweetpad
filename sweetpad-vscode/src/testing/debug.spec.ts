import * as sweetpadLib from "@sweetpad/native";
import { beforeEach, describe, expect, it, vi } from "vitest";
import * as vscode from "vscode";

import { exec } from "../common/exec";
import type { Destination } from "../destination/types";
import { TestDebugSession, getTestExecutable } from "./debug";

vi.mock("../common/logger", () => ({
  commonLogger: { log: vi.fn(), warn: vi.fn(), error: vi.fn(), debug: vi.fn() },
}));

vi.mock("../common/cli/scripts", () => ({ getDeveloperDir: async () => "/Xcode/Contents/Developer" }));
vi.mock("../common/tasks/shell-env", () => ({ getShellDeveloperDir: async () => undefined, getShellEnv: vi.fn() }));
vi.mock("../common/exec", () => ({ exec: vi.fn(async () => "") }));
vi.mock("@sweetpad/native", () => ({ buildSettings: vi.fn(), checkExecutableAhead: vi.fn() }));
vi.mock("node:fs", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  existsSync: (file: string) => file !== "/missing",
}));

const MAC = { type: "macOS", name: "My Mac", arch: "arm64" } as unknown as Destination;
const SIMULATOR = { type: "iOSSimulator", udid: "1234", name: "iPhone 17" } as unknown as Destination;
const DEVICE = { type: "iOSDevice", udid: "1234", name: "My iPhone" } as unknown as Destination;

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
      expect.objectContaining({ workspace: "/repo/App.xcworkspace", target: "AppTests", configuration: "Debug" }),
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

  it("refuses a device", async () => {
    await expect(resolve({ destination: DEVICE })).rejects.toThrow("not on devices yet");
  });
});

describe("TestDebugSession", () => {
  /** Starts a session, and returns what stands for VS Code's side of it. */
  async function startSession(executable: string, type = "sweetpad-lldb", destination = MAC) {
    let cancel: (() => void) | undefined;
    const token = {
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
      tracker = factory?.createDebugAdapterTracker(debugSession) as vscode.DebugAdapterTracker;
      return new Promise((resolve) => (settle = resolve));
    });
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

  it("ends the server of a CodeLLDB that still waits, and no other one", async () => {
    const lines = [
      `${process.pid} 1 /Applications/Visual Studio Code.app/Code Helper`,
      `  10 ${process.pid} /extensions/vadimcn.vscode-lldb/adapter/codelldb --connect 1`,
      "  11 10 /Xcode/LLDB.framework/Resources/debugserver --fd=14",
    ];
    const own = [
      `  20 ${process.pid} /extensions/vadimcn.vscode-lldb/adapter/codelldb --connect 2`,
      "  21 20 /Xcode/LLDB.framework/Resources/debugserver --fd=14",
    ];
    vi.mocked(exec).mockResolvedValue(lines.join("\n"));
    const kill = vi.spyOn(process, "kill").mockImplementation(() => {
      vi.mocked(exec).mockResolvedValue(lines.join("\n"));
      return true;
    });
    try {
      const { session, started, cancel } = await startSession("/xctest", "lldb");
      vi.mocked(exec).mockResolvedValue([...lines, ...own].join("\n"));
      cancel();
      await started;
      await session.stop();
      expect(kill.mock.calls).toEqual([[21, "SIGTERM"]]);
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
      vi.mocked(exec).mockResolvedValue("   30 1 /Agents/xctest -XCTest\n   31 1 /Agents/xctest -XCTest");
      await session.stop();
      expect(kill.mock.calls).toEqual([[30, "SIGKILL"]]);

      kill.mockClear();
      vi.mocked(exec).mockResolvedValue("   30 1 /usr/bin/something-else");
      await session.stop();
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
    const missing = new TestDebugSession().start({
      executable: "/missing",
      destination: MAC,
      name: "Tests",
      folder: undefined,
      run: undefined,
      token: {} as vscode.CancellationToken,
    });
    await expect(missing).rejects.toThrow("/missing");
  });
});
