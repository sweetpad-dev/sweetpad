import path from "node:path";

import type * as sweetpadLib from "@sweetpad/native";
import { beforeEach, describe, expect, it, vi } from "vitest";
import * as vscode from "vscode";

import { getTestTargets } from "../common/cli/scripts";
import { errorReporting } from "../common/error-reporting";
import { TaskError } from "../common/errors";
import { commonLogger } from "../common/logger";
import { QuickPickCancelledError } from "../common/quick-pick";
import { runTask } from "../common/tasks/run";
import type { CommandOptions, TaskTerminal } from "../common/tasks/types";
import type { Destination } from "../destination/types";
import { TestingManager } from "./manager";
import { type BundleArgument, type BundleTest, readResultBundle } from "./result-bundle";

vi.mock("../common/logger", () => ({
  commonLogger: { log: vi.fn(), warn: vi.fn(), error: vi.fn(), debug: vi.fn() },
}));

vi.mock("../common/error-reporting", () => ({
  errorReporting: { captureException: vi.fn() },
}));

vi.mock("../common/cli/scripts", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  getTestTargets: vi.fn(),
}));

vi.mock("../common/tasks/run", () => ({ runTask: vi.fn() }));

vi.mock("./result-bundle", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  readResultBundle: vi.fn(),
}));

/** The debug sessions of a run, in the order things happened. */
const debugging: string[] = [];
/** Whether the debugger attaches. */
let isAttaching = true;
/** What the debugger can't start for. */
let undebuggable: string | undefined;

vi.mock("./debug", () => ({
  assertDebuggableDestination: vi.fn(),
  getTestExecutable: async (options: { target: string }) =>
    options.target === "Hostless" ? undefined : `/Products/${options.target}`,
  TestDebugSession: class {
    hasAttached = isAttaching;
    async start({ executable, run }: { executable: string; run: unknown }) {
      if (executable === undebuggable) {
        throw new Error("The debugger didn't start.");
      }
      debugging.push(`start ${executable}${run ? " with the run" : ""}`);
    }
    async stop() {
      debugging.push("stop");
    }
  },
}));

/** The files on disk. */
const disk: Record<string, string> = {};

vi.mock("node:fs", async (importOriginal) => {
  const original = await importOriginal<typeof import("node:fs")>();
  const existsSync = (file: string) => {
    if (file.startsWith("/Products/")) {
      return !file.endsWith("NotBuilt");
    }
    return file.startsWith("/repo/") ? file in disk : original.existsSync(file);
  };
  return { ...original, existsSync };
});

// The Swift parser is only part of the addon on macOS. This one reads a type or a function per line, and has no
// suites in other suites.
vi.mock("@sweetpad/native", async (importOriginal) => {
  const swiftDeclarations = (text: string): sweetpadLib.SwiftDeclarations => {
    const { types, suites, testFunctions }: sweetpadLib.SwiftDeclarations = {
      types: [],
      suites: [],
      testFunctions: [],
    };
    for (const [line, source] of text.split("\n").entries()) {
      const type = source.match(/^(class|extension) (\w+)(?:: (\w+))?/);
      const method = source.match(/^ {2}func (test\w+)\(\)/);
      const suite = source.match(/^(?:@Suite\("(.*)"\) )?struct (\w+)/);
      const test = source.match(/^( *)@Test(?:\("(.*)"\))? func (\w+\(.*\))/);
      if (type) {
        const [, keyword, name, superclass] = type;
        const isExtension = keyword === "extension";
        types.push({ name, superclass, isExtension, enclosingTypes: [], line, character: 0, testMethods: [] });
      } else if (method) {
        types.at(-1)?.testMethods.push({ name: method[1], line, character: 2 });
      } else if (suite) {
        suites.push({ path: [suite[2]], displayName: suite[1], line, character: 0 });
      } else if (test) {
        const [, indent, displayName, name] = test;
        const parent = indent === "" ? [] : (suites.at(-1)?.path ?? []);
        testFunctions.push({ suite: parent, name, displayName, line, character: indent.length });
      }
    }
    return { types, suites, testFunctions };
  };
  return {
    ...(await importOriginal<object>()),
    swiftDeclarations,
    swiftFileDeclarations: vi.fn(async (paths: string[]) =>
      paths.filter((file) => file in disk).map((file) => ({ path: file, declarations: swiftDeclarations(disk[file]) })),
    ),
  };
});

const PROJECT = "/repo/App.xcodeproj";

/** Editor and file events, by the name of the API that reports them. */
type Listeners = Record<string, (event: unknown) => void>;

/**
 * A started testing manager over a project with `targets`, whose files are on `disk`.
 */
async function startManager(targets: sweetpadLib.TestTarget[]) {
  const listeners: Listeners = {};
  const listen = (name: string) => (listener: (event: never) => void) => {
    listeners[name] = listener as Listeners[string];
    return { dispose: () => {} };
  };
  Object.assign(vscode.workspace, {
    textDocuments: [],
    asRelativePath: (uri: vscode.Uri) => path.relative("/repo", uri.fsPath),
    createFileSystemWatcher: () => ({
      onDidCreate: listen("create"),
      onDidChange: listen("change"),
      onDidDelete: listen("delete"),
      dispose: () => {},
    }),
    onDidOpenTextDocument: listen("open"),
    onDidChangeTextDocument: listen("edit"),
    onDidCloseTextDocument: listen("close"),
  });
  vi.mocked(getTestTargets).mockResolvedValue(targets);

  const manager = new TestingManager({
    workspaceState: { get: () => PROJECT },
    buildManager: { on: (name: string, listener: () => void) => listen(name)(listener) },
    progress: { updateText: () => {} },
  } as unknown as ConstructorParameters<typeof TestingManager>[0]);
  vi.spyOn(manager, "askTestingConfigurations").mockResolvedValue({
    xcworkspace: PROJECT,
    workspaceRoot: "/repo",
    scheme: "App",
    configuration: "Debug",
    destination: { type: "macOS", arch: "arm64" } as unknown as Destination,
  });
  await manager.start();
  return { manager, listeners };
}

function target(name: string, swiftFiles: string[], container = PROJECT): sweetpadLib.TestTarget {
  return { name, container, swiftFiles };
}

/** An open document with the text `text`, which isn't saved. */
function openDocument(fsPath: string, text: string): vscode.TextDocument {
  const document = {
    uri: { scheme: "file", fsPath },
    fileName: fsPath,
    isDirty: true,
    getText: () => text,
  } as unknown as vscode.TextDocument;
  (vscode.workspace.textDocuments as vscode.TextDocument[]).push(document);
  return document;
}

/** The tree of test items, by label. A method is a null. */
type Tree = { [label: string]: Tree | null };

function tree(items: vscode.TestItemCollection): Tree {
  return Object.fromEntries(
    [...items].map(([, item]) => [
      item.description ? `${item.label} (${item.description})` : item.label,
      item.children.size > 0 || !item.parent ? tree(item.children) : null,
    ]),
  );
}

/** The item at the end of `labels`, starting from the root. */
function find(manager: TestingManager, ...labels: string[]): vscode.TestItem {
  let items = manager.controller.items;
  let found: vscode.TestItem | undefined;
  for (const label of labels) {
    found = [...items].map(([, item]) => item).find((item) => item.label === label);
    if (!found) {
      throw new Error(`no test item ${labels.join("/")}`);
    }
    items = found.children;
  }
  return found as vscode.TestItem;
}

beforeEach(() => {
  vi.clearAllMocks();
  for (const file of Object.keys(disk)) {
    delete disk[file];
  }
});

describe("TestingManager test list", () => {
  it("lists the tests of every target, without any file open", async () => {
    disk["/repo/Tests/Foo.swift"] = "class FooTests: Base {\n  func testA()\n  func testB()";
    disk["/repo/Tests/Base.swift"] = "class Base: XCTestCase {";
    disk["/repo/UITests/Foo.swift"] = "class FooTests: XCTestCase {\n  func testUI()";
    disk["/repo/Helpers/Empty.swift"] = "class Helper: NSObject {";
    const { manager } = await startManager([
      target("AppTests", ["/repo/Tests/Base.swift", "/repo/Tests/Foo.swift"]),
      target("AppUITests", ["/repo/UITests/Foo.swift"]),
      target("EmptyTests", ["/repo/Helpers/Empty.swift"]),
    ]);

    expect(tree(manager.controller.items)).toEqual({
      AppTests: { Base: null, FooTests: { testA: null, testB: null } },
      AppUITests: { FooTests: { testUI: null } },
    });
    const method = find(manager, "AppTests", "FooTests", "testB");
    expect(method.uri?.fsPath).toBe("/repo/Tests/Foo.swift");
    expect(method.range?.start).toEqual({ line: 2, character: 2 });
  });

  it("lists the tests a class inherits, and runs them on that class", async () => {
    disk["/repo/Base.swift"] = "class Base: XCTestCase {\n  func testShared()";
    disk["/repo/Foo.swift"] = "class FooTests: Base {\n  func testA()";
    const { manager } = await startManager([target("AppTests", ["/repo/Base.swift", "/repo/Foo.swift"])]);
    expect(tree(manager.controller.items)).toEqual({
      AppTests: { Base: { testShared: null }, FooTests: { testA: null, "testShared (Base)": null } },
    });
    const inherited = find(manager, "AppTests", "FooTests", "testShared");
    expect(inherited.uri?.fsPath).toBe("/repo/Base.swift");
    expect(inherited.range?.start.line).toBe(1);
  });

  it("names the package or project of a target when there are several", async () => {
    disk["/repo/Tests/Foo.swift"] = "class FooTests: XCTestCase {\n  func testA()";
    const files = ["/repo/Tests/Foo.swift"];
    const { manager } = await startManager([
      target("Tests", files),
      target("Tests", files, "/repo/Packages/swift-kit-1.0"),
    ]);
    expect(Object.keys(tree(manager.controller.items))).toEqual(["Tests (App)", "Tests (swift-kit-1.0)"]);
  });

  it("follows edits as they are typed, keeping the items that stay", async () => {
    disk["/repo/Foo.swift"] = "class FooTests: XCTestCase {\n  func testA()";
    const { manager, listeners } = await startManager([target("AppTests", ["/repo/Foo.swift"])]);
    const before = find(manager, "AppTests", "FooTests", "testA");

    const document = openDocument("/repo/Foo.swift", "class FooTests: XCTestCase {\n\n  func testA()\n  func testB()");
    listeners.edit({ document });

    expect(tree(manager.controller.items)).toEqual({ AppTests: { FooTests: { testA: null, testB: null } } });
    expect(find(manager, "AppTests", "FooTests", "testA")).toBe(before);
    expect(before.range?.start.line).toBe(2);
  });

  it("follows files that are added, changed and deleted", async () => {
    vi.useFakeTimers();
    try {
      disk["/repo/Foo.swift"] = "class FooTests: XCTestCase {\n  func testA()";
      const { manager, listeners } = await startManager([target("AppTests", ["/repo/Foo.swift"])]);

      disk["/repo/Foo.swift"] = "class FooTests: XCTestCase {\n  func testChanged()";
      listeners.change({ fsPath: "/repo/Foo.swift" });
      await vi.runAllTimersAsync();
      expect(tree(manager.controller.items)).toEqual({ AppTests: { FooTests: { testChanged: null } } });
      expect(getTestTargets).toHaveBeenCalledTimes(1);

      disk["/repo/Bar.swift"] = "class BarTests: XCTestCase {\n  func testB()";
      vi.mocked(getTestTargets).mockResolvedValue([target("AppTests", ["/repo/Foo.swift", "/repo/Bar.swift"])]);
      listeners.create({ fsPath: "/repo/Bar.swift" });
      await vi.runAllTimersAsync();
      expect(tree(manager.controller.items)).toEqual({
        AppTests: { FooTests: { testChanged: null }, BarTests: { testB: null } },
      });

      // A project lists a file until it is removed from there too
      delete disk["/repo/Foo.swift"];
      listeners.delete({ fsPath: "/repo/Foo.swift" });
      await vi.runAllTimersAsync();
      expect(tree(manager.controller.items)).toEqual({ AppTests: { BarTests: { testB: null } } });
    } finally {
      vi.useRealTimers();
    }
  });

  it("keeps what it has while the project can't be read", async () => {
    vi.useFakeTimers();
    try {
      disk["/repo/Foo.swift"] = "class FooTests: XCTestCase {\n  func testA()";
      const { manager, listeners } = await startManager([target("AppTests", ["/repo/Foo.swift"])]);
      vi.mocked(getTestTargets).mockRejectedValue(new Error("invalid manifest"));
      listeners.refreshSchemesCompleted(undefined);
      await vi.runAllTimersAsync();
      expect(tree(manager.controller.items)).toEqual({ AppTests: { FooTests: { testA: null } } });
    } finally {
      vi.useRealTimers();
    }
  });

  it("lists an open file that is in no target on its own, until it is in one", async () => {
    vi.useFakeTimers();
    try {
      const text = "class FooTests: XCTestCase {\n  func testA()";
      disk["/repo/Foo.swift"] = text;
      const { manager, listeners } = await startManager([]);
      listeners.open(openDocument("/repo/Foo.swift", text));
      expect(tree(manager.controller.items)).toEqual({ FooTests: { testA: null } });

      vi.mocked(getTestTargets).mockResolvedValue([target("AppTests", ["/repo/Foo.swift"])]);
      listeners.refreshSchemesCompleted(undefined);
      await vi.runAllTimersAsync();
      expect(tree(manager.controller.items)).toEqual({ AppTests: { FooTests: { testA: null } } });
    } finally {
      vi.useRealTimers();
    }
  });
});

describe("TestingManager Swift Testing list", () => {
  const text = '@Test func free()\n@Suite("Math") struct MathTests {\n  @Test("Adds") func adds(_:to:)';

  it("lists suites and tests next to test classes, by display name", async () => {
    disk["/repo/Foo.swift"] = "class FooTests: XCTestCase {\n  func testA()";
    disk["/repo/Math.swift"] = text;
    const { manager } = await startManager([target("AppTests", ["/repo/Foo.swift", "/repo/Math.swift"])]);
    expect(tree(manager.controller.items)).toEqual({
      AppTests: {
        FooTests: { testA: null },
        "Math (MathTests)": { "Adds (adds(_:to:))": null },
        "free()": null,
      },
    });
    expect(find(manager, "AppTests", "Math", "Adds").range?.start).toEqual({ line: 2, character: 2 });
  });

  it("lists the tests of an open file that is in no target", async () => {
    disk["/repo/Math.swift"] = text;
    const { manager, listeners } = await startManager([]);
    listeners.open(openDocument("/repo/Math.swift", text));
    expect(tree(manager.controller.items)).toEqual({
      "Math (MathTests)": { "Adds (adds(_:to:))": null },
      "free()": {},
    });
  });
});

describe("TestingManager deleted files", () => {
  it.each(["in a target", "in no target"])("drops the tests of an open file %s", async (place) => {
    vi.useFakeTimers();
    try {
      const text = "class FooTests: XCTestCase {\n  func testA()";
      disk["/repo/Foo.swift"] = text;
      const { manager, listeners } = await startManager(
        place === "in a target" ? [target("AppTests", ["/repo/Foo.swift"])] : [],
      );
      listeners.open(openDocument("/repo/Foo.swift", text));
      expect(manager.controller.items.size).toBe(1);

      delete disk["/repo/Foo.swift"];
      vi.mocked(getTestTargets).mockResolvedValue([]);
      listeners.delete({ fsPath: "/repo/Foo.swift" });
      await vi.runAllTimersAsync();
      expect(tree(manager.controller.items)).toEqual({});
    } finally {
      vi.useRealTimers();
    }
  });
});

/** A test in a result bundle, by its path: `Target/Suite/function()`. */
function bundleTest(id: string, result: BundleTest["result"]): BundleTest {
  const [targetName, ...identifier] = id.split("/");
  return {
    target: targetName,
    identifier: identifier.join("/"),
    result,
    duration: undefined,
    failures: [],
    arguments: [],
    framework: undefined,
  };
}

function getArgumentUrl(id: string): string {
  return `test://com.apple.xcode/App/AppTests/MathTests/even(n:)?args=${id}`;
}

describe("TestingManager test run", () => {
  /** Whether each `xcodebuild` call of the last run was for code coverage. */
  let coverageFlags: boolean[] = [];

  /** Runs `select`'s items, or everything, and returns the test arguments of each `xcodebuild` call. */
  async function runTests(
    manager: TestingManager,
    options: {
      include?: vscode.TestItem[];
      exclude?: vscode.TestItem[];
      /** What `xcodebuild` prints. */
      output?: string[];
      /** What it fails with. */
      error?: Error;
      /** What the result bundle has. */
      bundle?: BundleTest[];
      /** When the run is canceled, if it is. */
      cancel?: "before the task" | "as the task starts";
      debug?: boolean;
      coverage?: boolean;
      /** The targets that the scheme doesn't test. */
      leftOut?: string[];
      /** Whether the test task is stopped from outside. */
      isTerminated?: boolean;
    },
  ) {
    const calls: string[][] = [];
    coverageFlags = [];
    const token = {
      isCancellationRequested: options.cancel === "before the task",
      onCancellationRequested: () => ({ dispose: () => {} }),
    };
    vi.mocked(readResultBundle).mockResolvedValue(options.bundle);
    vi.mocked(runTask).mockClear();
    vi.mocked(runTask).mockImplementation(async (_, { callback }) => {
      token.isCancellationRequested ||= options.cancel === "as the task starts";
      let isBuild = false;
      let leftOut: string | undefined;
      const execute = async ({ args, onOutputLine }: CommandOptions) => {
        isBuild = args?.includes("build-for-testing") ?? false;
        coverageFlags.push(args?.join(" ").includes("-enableCodeCoverage YES") ?? false);
        calls.push(
          (args ?? []).filter((arg) => arg !== null && /^(-(only|skip|parallel)-testing|NO$)/.test(arg)) as string[],
        );
        const bundleLines = ["Test session results, code coverage, and logs:", "\t/DerivedData/Logs/Test/App.xcresult"];
        if (options.isTerminated && !isBuild) {
          await new Promise(() => {});
        }
        leftOut = options.leftOut?.find((name) => args?.includes(`-only-testing:${name}`));
        if (leftOut) {
          const value = `xcodebuild: error: “${leftOut}” isn’t a member of the specified test plan or scheme.`;
          await onOutputLine?.({ value, type: "stdout" });
        }
        for (const value of [...(options.output ?? []), ...(options.bundle ? bundleLines : [])]) {
          await onOutputLine?.({ value, type: "stdout" });
        }
      };
      const command = callback({ execute } as unknown as TaskTerminal);
      if (options.isTerminated && !isBuild) {
        throw new TaskError("Error running task", { name: "sweetpad.build.test", errorCode: -1 });
      }
      await command;
      if (leftOut) {
        throw new Error("Command returned non-zero exit code");
      }
      if (options.error && !isBuild) {
        throw options.error;
      }
    });

    const results: Record<string, string> = {};
    const record =
      (state: string) => (item: vscode.TestItem, details?: vscode.TestMessage | vscode.TestMessage[] | number) => {
        const labels = [];
        for (let current: vscode.TestItem | undefined = item; current; current = current.parent) {
          labels.unshift(current.label);
        }
        const messages = typeof details === "object" ? [details].flat() : [];
        results[labels.join("/")] = [state, ...messages.map(({ message }) => message as string)].join(": ");
      };
    const end = vi.fn();
    vi.mocked(manager.controller.createTestRun).mockReturnValue({
      started: record("started"),
      passed: record("passed"),
      failed: record("failed"),
      errored: record("errored"),
      skipped: record("skipped"),
      appendOutput: () => {},
      end,
    } as unknown as vscode.TestRun);

    const request = new vscode.TestRunRequest(options.include, options.exclude);
    const run = options.debug
      ? manager.debugTests
      : options.coverage
        ? manager.runTestsWithCoverage
        : manager.runTestsWithoutBuilding;
    await run.bind(manager)(request, token as unknown as vscode.CancellationToken);
    expect(end).toHaveBeenCalledTimes(1);
    return { calls, results };
  }

  beforeEach(() => {
    disk["/repo/Foo.swift"] = "class FooTests: XCTestCase {\n  func testA()\n  func testB()";
    disk["/repo/Bar.swift"] = "class BarTests: XCTestCase {\n  func testC()";
  });

  const targets = [target("AppTests", ["/repo/Foo.swift", "/repo/Bar.swift"]), target("KitTests", ["/repo/Foo.swift"])];

  it("builds and runs for code coverage", async () => {
    const { manager } = await startManager(targets);
    await runTests(manager, { include: [find(manager, "AppTests")], coverage: true });
    expect(coverageFlags).toEqual([true, true]);
    await runTests(manager, { include: [find(manager, "AppTests")] });
    expect(coverageFlags).toEqual([false]);
  });

  it("runs a target in one call", async () => {
    const { manager } = await startManager(targets);
    const { calls, results } = await runTests(manager, {
      include: [find(manager, "AppTests"), find(manager, "AppTests", "FooTests")],
      output: [
        "Test Case '-[AppTests.FooTests testA]' passed (0.001 seconds).",
        "Test Case '-[AppTests.BarTests testC]' passed (0.001 seconds).",
      ],
    });
    expect(calls).toEqual([["-only-testing:AppTests"]]);
    expect(results).toEqual({
      "AppTests/FooTests/testA": "passed",
      "AppTests/FooTests/testB": "skipped",
      "AppTests/BarTests/testC": "passed",
    });
  });

  it("runs classes and methods from several targets in one call", async () => {
    const { manager } = await startManager(targets);
    const { calls } = await runTests(manager, {
      include: [find(manager, "AppTests", "BarTests"), find(manager, "KitTests", "FooTests", "testA")],
    });
    expect(calls).toEqual([["-only-testing:AppTests/BarTests", "-only-testing:KitTests/FooTests/testA"]]);
  });

  it("splits classes of the same name between calls", async () => {
    const { manager } = await startManager(targets);
    const { calls } = await runTests(manager, { include: [find(manager, "AppTests"), find(manager, "KitTests")] });
    expect(calls).toEqual([["-only-testing:AppTests"], ["-only-testing:KitTests"]]);
  });

  it("runs everything the scheme has, and leaves other targets alone", async () => {
    const { manager } = await startManager(targets);
    const { calls, results } = await runTests(manager, {
      exclude: [find(manager, "KitTests", "FooTests", "testB")],
      output: ["Test Case '-[KitTests.FooTests testA]' passed (0.001 seconds)."],
    });
    expect(calls).toEqual([["-skip-testing:KitTests/FooTests/testB", "-parallel-testing-enabled", "NO"]]);
    expect(results).toEqual({ "KitTests/FooTests/testA": "passed" });
  });

  it("leaves parallel testing to the scheme when no class name repeats", async () => {
    const { manager } = await startManager([
      target("AppTests", ["/repo/Foo.swift"]),
      target("KitTests", ["/repo/Bar.swift"]),
    ]);
    const { calls } = await runTests(manager, {});
    expect(calls).toEqual([[]]);
  });

  it("reads why a test failed from the bundle only when the output doesn't say", async () => {
    const { manager } = await startManager(targets);
    const include = [find(manager, "AppTests", "FooTests", "testA")];
    const failed = bundleTest("AppTests/FooTests/testA()", "failed");
    const bundle = [{ ...failed, failures: [{ text: "XCTAssertTrue failed", location: undefined }] }];

    const parallel = ["Test case 'FooTests.testA()' failed on 'My Mac - xctest (1)' (0.001 seconds)"];
    const { results } = await runTests(manager, { include, output: parallel, bundle });
    expect(results).toEqual({ "AppTests/FooTests/testA": "failed: XCTAssertTrue failed" });

    vi.mocked(readResultBundle).mockClear();
    const serial = [
      "/repo/Foo.swift:2: error: -[AppTests.FooTests testA] : XCTAssertTrue failed",
      "Test Case '-[AppTests.FooTests testA]' failed (0.001 seconds).",
    ];
    await runTests(manager, { include, output: serial, bundle });
    expect(readResultBundle).not.toHaveBeenCalled();
  });

  it("doesn't add an error to tests that failed", async () => {
    const { manager } = await startManager(targets);
    const { results } = await runTests(manager, {
      include: [find(manager, "AppTests", "FooTests")],
      output: ["Test Case '-[AppTests.FooTests testA]' failed (0.001 seconds)."],
      error: new Error("Command returned non-zero exit code"),
    });
    expect(results).toEqual({
      "AppTests/FooTests/testA": "failed: Test failed.",
      "AppTests/FooTests/testB": "skipped",
    });
  });

  it("shows why no test ran on what was selected", async () => {
    const { manager } = await startManager(targets);
    const { results } = await runTests(manager, {
      include: [find(manager, "AppTests", "FooTests", "testA")],
      output: ["xcodebuild: error: No such scheme."],
      error: new Error("Command returned non-zero exit code"),
    });
    expect(results).toEqual({ "AppTests/FooTests/testA": "errored: xcodebuild: error: No such scheme." });
  });

  it.each([
    { cancel: "before the task", tasks: 0 },
    { cancel: "as the task starts", tasks: 1 },
  ] as const)("doesn't start xcodebuild when canceled $cancel", async ({ cancel, tasks }) => {
    const { manager } = await startManager(targets);
    const { calls, results } = await runTests(manager, {
      include: [find(manager, "AppTests"), find(manager, "KitTests")],
      cancel,
    });
    expect(calls).toEqual([]);
    expect(runTask).toHaveBeenCalledTimes(tasks);
    expect(new Set(Object.values(results))).toEqual(new Set(["skipped"]));
  });

  it("runs Swift Testing tests, with their results from the bundle", async () => {
    const math = "struct MathTests {\n  @Test func adds(_:to:)\n  @Test func works()\n@Test func works()";
    disk["/repo/Math.swift"] = math;
    const { manager } = await startManager([
      target("AppTests", ["/repo/Foo.swift", "/repo/Math.swift"]),
      target("KitTests", ["/repo/Math.swift"]),
    ]);
    const include = [
      find(manager, "AppTests", "MathTests"),
      find(manager, "KitTests", "MathTests", "adds(_:to:)"),
      find(manager, "KitTests", "works()"),
      find(manager, "AppTests", "FooTests", "testA"),
    ];
    const { calls, results } = await runTests(manager, {
      include,
      output: ["Test Case '-[AppTests.FooTests testA]' passed (0.001 seconds)."],
      bundle: [
        bundleTest("AppTests/MathTests/adds(_:to:)", "passed"),
        bundleTest("AppTests/MathTests/works()", "failed"),
        bundleTest("KitTests/MathTests/adds(_:to:)", "skipped"),
        bundleTest("KitTests/works()", "passed"),
      ],
      error: new Error("Command returned non-zero exit code"),
    });
    expect(calls).toEqual([
      [
        "-only-testing:AppTests/MathTests",
        "-only-testing:KitTests/MathTests/adds(_:to:)",
        "-only-testing:KitTests/works()",
        "-only-testing:AppTests/FooTests/testA",
      ],
    ]);
    expect(results).toEqual({
      "AppTests/FooTests/testA": "passed",
      "AppTests/MathTests/adds(_:to:)": "passed",
      "AppTests/MathTests/works()": "failed: Test failed.",
      "KitTests/MathTests/adds(_:to:)": "skipped",
      "KitTests/works()": "passed",
    });
  });

  describe("with a test that takes arguments", () => {
    function argument(id: string, name: string, result: BundleArgument["result"]): BundleArgument {
      const failures = result === "failed" ? [{ text: `${name}: No`, location: undefined }] : [];
      return { id, name, urls: [getArgumentUrl(id)], result, duration: undefined, failures };
    }

    /** Runs the suite, whose test takes 1 and 2, of which 2 fails. */
    async function startAndRun() {
      disk["/repo/Math.swift"] = "struct MathTests {\n  @Test func even(n:)\n  @Test func works()";
      const { manager, listeners } = await startManager([target("AppTests", ["/repo/Math.swift"])]);
      const even = bundleTest("AppTests/MathTests/even(n:)", "failed");
      const { results } = await runTests(manager, {
        include: [find(manager, "AppTests", "MathTests")],
        bundle: [
          { ...even, arguments: [argument("a1", "1", "passed"), argument("a2", "2", "failed")] },
          bundleTest("AppTests/MathTests/works()", "passed"),
        ],
      });
      return { manager, listeners, results, even };
    }

    it("lists the arguments once it ran", async () => {
      const { manager, listeners, results } = await startAndRun();
      expect(results).toEqual({
        "AppTests/MathTests/even(n:)": "failed",
        "AppTests/MathTests/even(n:)/1": "passed",
        "AppTests/MathTests/even(n:)/2": "failed: 2: No",
        "AppTests/MathTests/works()": "passed",
      });

      // They stay, and follow their test
      const text = `\n${disk["/repo/Math.swift"]}`;
      listeners.edit({ document: openDocument("/repo/Math.swift", text) });
      expect(tree(manager.controller.items)).toEqual({
        AppTests: { MathTests: { "even(n:)": { "1": null, "2": null }, "works()": null } },
      });
      expect(find(manager, "AppTests", "MathTests", "even(n:)", "2").range?.start.line).toBe(2);
    });

    it.each([false, true])("runs it with one argument (debug: %s)", async (debug) => {
      const { manager, even } = await startAndRun();
      const two = find(manager, "AppTests", "MathTests", "even(n:)", "2");
      const { calls, results } = await runTests(manager, {
        include: [two],
        bundle: [{ ...even, result: "passed", arguments: [argument("a2", "2", "passed")] }],
        debug,
      });
      expect(calls.at(-1)?.[0]).toBe(`-only-testing:${getArgumentUrl("a2")}`);
      expect(results).toEqual({ "AppTests/MathTests/even(n:)/2": "passed" });
      expect(find(manager, "AppTests", "MathTests", "even(n:)").children.size).toBe(2);
      expect(find(manager, "AppTests", "MathTests", "even(n:)", "2")).toBe(two);
    });

    it("runs the whole test when an argument is selected along with it, or excluded", async () => {
      const { manager } = await startAndRun();
      const test = find(manager, "AppTests", "MathTests", "even(n:)");
      const two = find(manager, "AppTests", "MathTests", "even(n:)", "2");
      const only = ["-only-testing:AppTests/MathTests/even(n:)"];
      expect((await runTests(manager, { include: [test, two] })).calls).toEqual([only]);
      // `-skip-testing` would skip all arguments
      expect((await runTests(manager, { include: [test], exclude: [two] })).calls).toEqual([only]);
    });

    it("doesn't take the word of the bundle for a test that passed before another one crashed", async () => {
      const { manager, even } = await startAndRun();
      const { results } = await runTests(manager, {
        include: [find(manager, "AppTests")],
        output: [
          "◇ Test even(n:) started.",
          "✔ Test even(n:) with 2 test cases passed after 0.001 seconds.",
          "◇ Test works() started.",
          "Restarting after unexpected exit, crash, or test timeout; summary will include totals from previous launches.",
          "◇ Test even(n:) started.",
        ],
        // It can leave out arguments too
        bundle: [{ ...even, arguments: [argument("a1", "1", "failed")] }],
      });
      expect(results).toMatchObject({
        "AppTests/MathTests/even(n:)": "passed",
        "AppTests/MathTests/even(n:)/1": "passed",
        "AppTests/MathTests/even(n:)/2": "skipped",
        "AppTests/MathTests/works()": "failed: The test didn't finish. It may have crashed.",
      });
    });

    it("leaves a test that a crash cut short to the bundle, though the rest of its arguments pass", async () => {
      const { manager, even } = await startAndRun();
      const restart = "Restarting after unexpected exit, crash, or test timeout; summary will include totals.";
      const { results } = await runTests(manager, {
        include: [find(manager, "AppTests")],
        output: [
          "◇ Test even(n:) started.",
          restart,
          "◇ Test even(n:) started.",
          "✔ Test even(n:) with 1 test case passed after 0.001 seconds.",
          restart,
        ],
        bundle: [{ ...even, arguments: [argument("a2", "2", "failed")] }],
      });
      expect(results["AppTests/MathTests/even(n:)/2"]).toBe("failed: 2: No");
    });

    it("leaves an overload that hadn't ended before a crash to the bundle", async () => {
      const { manager, even } = await startAndRun();
      const { results } = await runTests(manager, {
        include: [find(manager, "AppTests")],
        output: [
          "◇ Test even(n:) started.",
          "◇ Test even(n:) started.",
          "✔ Test even(n:) with 2 test cases passed after 0.001 seconds.",
          "Restarting after unexpected exit, crash, or test timeout; summary will include totals from previous launches.",
        ],
        bundle: [{ ...even, arguments: [argument("a2", "2", "failed")] }],
      });
      expect(results["AppTests/MathTests/even(n:)/2"]).toBe("failed: 2: No");
    });

    it("says so when the test doesn't have the argument anymore, and drops it with the next full run", async () => {
      const { manager, even } = await startAndRun();
      const two = find(manager, "AppTests", "MathTests", "even(n:)", "2");
      // What a serial run prints for it, and a parallel one
      const serial = ["◇ Test even(n:) started.", "✔ Test even(n:) with 0 test cases passed after 0.001 seconds."];
      for (const output of [serial, []]) {
        const { results } = await runTests(manager, { include: [two], output, bundle: [] });
        expect(results["AppTests/MathTests/even(n:)/2"]).toMatch(/^errored: The test didn't run with this argument/);
      }

      await runTests(manager, {
        include: [find(manager, "AppTests")],
        bundle: [{ ...even, result: "passed", arguments: [argument("a3", "3", "passed")] }],
      });
      expect(Object.keys(tree(find(manager, "AppTests", "MathTests", "even(n:)").children))).toEqual(["3"]);
    });
  });

  it("debugs one target after the other, each with a session that waits for it", async () => {
    const { manager } = await startManager(targets);
    debugging.length = 0;
    const serial = ["-parallel-testing-enabled", "NO", "NO"];

    const one = await runTests(manager, { include: [find(manager, "AppTests", "FooTests", "testA")], debug: true });
    // The first call builds
    expect(one.calls).toEqual([[], ["-only-testing:AppTests/FooTests/testA", ...serial]]);
    expect(debugging).toEqual(["start /Products/AppTests with the run", "stop"]);

    debugging.length = 0;
    const include = [find(manager, "AppTests", "BarTests"), find(manager, "KitTests")];
    const two = await runTests(manager, { include, debug: true });
    expect(two.calls.slice(1)).toEqual([
      ["-only-testing:AppTests/BarTests", ...serial],
      ["-only-testing:KitTests", ...serial],
    ]);
    expect(debugging).toEqual(["start /Products/AppTests", "stop", "start /Products/KitTests", "stop"]);
  });

  it("skips a target that isn't built when debugging everything", async () => {
    const { manager } = await startManager([
      target("NotBuilt", ["/repo/Foo.swift"]),
      target("AppTests", ["/repo/Bar.swift"]),
    ]);
    const exclude = [find(manager, "NotBuilt", "FooTests", "testA")];
    const { calls } = await runTests(manager, { exclude, debug: true });
    expect(calls.slice(1)).toEqual([["-only-testing:AppTests", "-parallel-testing-enabled", "NO", "NO"]]);
  });

  it("leaves it to Xcode to refuse a target that has no app on a device", async () => {
    const { manager } = await startManager([target("Hostless", ["/repo/Foo.swift"])]);
    debugging.length = 0;
    const include = [find(manager, "Hostless")];
    const { calls } = await runTests(manager, { include, debug: true });
    expect(calls.slice(1)).toEqual([["-only-testing:Hostless", "-parallel-testing-enabled", "NO", "NO"]]);
    expect(debugging).toEqual(["stop"]);

    await expect(runTests(manager, { debug: true, leftOut: ["Hostless"] })).rejects.toThrow(
      "tests none of the targets",
    );
  });

  it("goes on after a selected target that isn't built", async () => {
    const { manager } = await startManager([
      target("NotBuilt", ["/repo/Foo.swift"]),
      target("AppTests", ["/repo/Bar.swift"]),
    ]);
    const include = [find(manager, "NotBuilt"), find(manager, "AppTests")];
    const { calls, results } = await runTests(manager, { include, debug: true });
    expect(calls.slice(1)).toEqual([["-only-testing:AppTests", "-parallel-testing-enabled", "NO", "NO"]]);
    expect(results.NotBuilt).toMatch(/^errored: .*\/Products\/NotBuilt.*\n\nRun .* to pick a scheme that includes it/);
  });

  it("goes on after a target that the debugger doesn't start for", async () => {
    const { manager } = await startManager(targets);
    undebuggable = "/Products/AppTests";
    try {
      const include = [find(manager, "AppTests"), find(manager, "KitTests")];
      const { calls, results } = await runTests(manager, { include, debug: true });
      expect(calls.slice(1)).toEqual([["-only-testing:KitTests", "-parallel-testing-enabled", "NO", "NO"]]);
      expect(results.AppTests).toBe("errored: The debugger didn't start.");
    } finally {
      undebuggable = undefined;
    }
  });

  it("says so when the scheme builds none of the tests", async () => {
    const { manager } = await startManager([target("NotBuilt", ["/repo/Foo.swift"])]);
    await expect(runTests(manager, { debug: true })).rejects.toThrow("tests none of the targets");
  });

  it("warns when the debugger missed the tests, unless the scheme leaves them out", async () => {
    const { manager } = await startManager(targets);
    const warn = vi.mocked(vscode.window.showWarningMessage);
    isAttaching = false;
    try {
      warn.mockClear();
      await runTests(manager, { debug: true });
      expect(warn).toHaveBeenCalledTimes(2);

      warn.mockClear();
      await runTests(manager, { debug: true, leftOut: ["AppTests"] });
      expect(warn).toHaveBeenCalledTimes(1);
      warn.mockClear();

      // The tests have that error, and didn't run
      const { results } = await runTests(manager, {
        include: [find(manager, "AppTests")],
        debug: true,
        error: new Error("Scheme App is not currently configured for the test-without-building action."),
      });
      expect(results.AppTests).toMatch(/^errored: Scheme App is not/);
      expect(warn).not.toHaveBeenCalled();
    } finally {
      isAttaching = true;
    }
  });

  it("stops when the task of a target is taken over by a build", async () => {
    const { manager } = await startManager(targets);
    const { calls } = await runTests(manager, {
      include: [find(manager, "AppTests"), find(manager, "KitTests")],
      debug: true,
      isTerminated: true,
    });
    expect(calls).toHaveLength(2);
  });

  it("leaves out targets that the scheme doesn't test when debugging everything", async () => {
    const { manager } = await startManager(targets);
    const { calls, results } = await runTests(manager, { debug: true, leftOut: ["AppTests"] });
    expect(calls).toHaveLength(3);
    expect(results).toEqual({});

    const leftOut = ["AppTests", "KitTests"];
    await expect(runTests(manager, { debug: true, leftOut })).rejects.toThrow("tests none of the targets");
  });

  it("runs a test that was listed anew since it was picked", async () => {
    const { manager, listeners } = await startManager([]);
    listeners.open(openDocument("/repo/Foo.swift", disk["/repo/Foo.swift"]));
    const picked = find(manager, "FooTests", "testB");

    // Reading the project puts the class under its target
    vi.mocked(getTestTargets).mockResolvedValue(targets);
    listeners.refreshSchemesCompleted(undefined);
    const { calls } = await runTests(manager, { include: [picked] });
    expect(calls).toEqual([["-only-testing:AppTests/FooTests/testB"]]);
    expect(vi.mocked(manager.controller.createTestRun).mock.calls[0][0].include).toEqual([
      find(manager, "AppTests", "FooTests", "testB"),
    ]);
  });
});

describe("TestingManager.createRunProfile", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  /** Registers a profile whose run fails with `error`, and calls the handler VS Code receives. */
  async function runFailingProfile(error: Error): Promise<unknown> {
    const manager = new TestingManager({} as ConstructorParameters<typeof TestingManager>[0]);
    manager.createRunProfile({
      name: "Build and Run Tests",
      kind: 1 satisfies vscode.TestRunProfileKind.Run,
      run: async () => {
        throw error;
      },
    });
    const handler = vi.mocked(manager.controller.createRunProfile).mock.calls[0][2];
    return await handler({} as vscode.TestRunRequest, {} as vscode.CancellationToken);
  }

  it("ends the run quietly when a picker is dismissed", async () => {
    await expect(runFailingProfile(new QuickPickCancelledError())).resolves.toBeUndefined();
    expect(commonLogger.error).not.toHaveBeenCalled();
    expect(errorReporting.captureException).not.toHaveBeenCalled();
  });

  it("logs, reports and rethrows any other error", async () => {
    const error = new Error("xcodebuild failed");
    await expect(runFailingProfile(error)).rejects.toBe(error);
    expect(commonLogger.error).toHaveBeenCalledWith("xcodebuild failed", { error: error });
    expect(errorReporting.captureException).toHaveBeenCalledWith(error);
  });
});
