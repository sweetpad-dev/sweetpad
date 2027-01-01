import path from "node:path";

import { beforeEach, describe, expect, it, vi } from "vitest";
import type * as vscode from "vscode";

import { errorReporting } from "../common/error-reporting";
import { exec } from "../common/exec";
import { isFileExists } from "../common/files";
import { commonLogger } from "../common/logger";
import { QuickPickCancelledError } from "../common/quick-pick";
import { TestingManager, findTestClasses } from "./manager";

vi.mock("../common/logger", () => ({
  commonLogger: { log: vi.fn(), warn: vi.fn(), error: vi.fn(), debug: vi.fn() },
}));

vi.mock("../common/error-reporting", () => ({
  errorReporting: { captureException: vi.fn() },
}));

vi.mock("../common/exec", () => ({ exec: vi.fn() }));

vi.mock("../common/files", () => ({ isFileExists: vi.fn() }));

const DEFAULT_BASES = new Set(["XCTestCase"]);

/** Class names found in `src`, in source order. */
function names(src: string, bases: Set<string> = DEFAULT_BASES): string[] {
  return findTestClasses(src, bases).map((testClass) => testClass.name);
}

// The Swift parser is only part of the addon on macOS, the one platform the extension ships for.
describe.runIf(process.platform === "darwin")("findTestClasses", () => {
  it("finds a class inheriting from XCTestCase directly", () => {
    expect(names("class FooTests: XCTestCase {\n}")).toEqual(["FooTests"]);
  });

  it("finds a class inheriting from a configured base class", () => {
    const src = "class FooTests: BaseTestCase {\n}";
    expect(names(src)).toEqual([]);
    expect(names(src, new Set(["XCTestCase", "BaseTestCase"]))).toEqual(["FooTests"]);
  });

  it("ignores a class inheriting from an unknown type", () => {
    expect(names("class ViewModel: ObservableObject {\n}")).toEqual([]);
  });

  it("finds a class that also conforms to protocols", () => {
    expect(names("final class FooTests: XCTestCase, Sendable {\n}")).toEqual(["FooTests"]);
  });

  it("finds a class whose inheritance clause is wrapped across lines", () => {
    expect(names("class FooTests:\n    XCTestCase\n{\n}")).toEqual(["FooTests"]);
  });

  it("finds a generic test class", () => {
    expect(names("class FooTests<Subject>: XCTestCase {\n}")).toEqual(["FooTests"]);
  });

  it("accepts a module-qualified base class", () => {
    expect(names("class FooTests: XCTest.XCTestCase {\n}")).toEqual(["FooTests"]);
  });

  it("looks past attributes and access modifiers", () => {
    expect(names("@MainActor\npublic final class FooTests: XCTestCase {\n}")).toEqual(["FooTests"]);
  });

  it("does not match a type whose name merely ends in 'class'", () => {
    expect(names("let subclass: XCTestCase\n")).toEqual([]);
  });

  it("finds every test class in a file, leaving other classes out", () => {
    const src = ["class Helper: NSObject {}", "class FooTests: XCTestCase {}", "class BarTests: BaseTestCase {}"].join(
      "\n",
    );
    expect(names(src, new Set(["XCTestCase", "BaseTestCase"]))).toEqual(["FooTests", "BarTests"]);
  });

  it("follows a chain of classes within the file", () => {
    const src = "class FooTests: Middle {}\nclass Middle: Base {}\nclass Base: XCTestCase {}\nclass Other: Thing {}";
    expect(names(src)).toEqual(["FooTests", "Middle", "Base"]);
  });

  it("ignores a commented-out class", () => {
    expect(names("// class FooTests: XCTestCase {}\n/* class BarTests: XCTestCase {} */")).toEqual([]);
  });

  it("finds a class nested in another type", () => {
    expect(names("enum Suite {\n  final class FooTests: XCTestCase {}\n}")).toEqual(["FooTests"]);
  });

  it("keeps reading past code that doesn't parse yet", () => {
    expect(names("class FooTests: XCTestCase {\n  func testA() { let x = }\n}\nclass BarTests: XCTestCase {")).toEqual([
      "FooTests",
      "BarTests",
    ]);
  });

  it("reports where the class and its methods are, in UTF-16 units", () => {
    const src = '// 😀 é\nfinal class FooTests: XCTestCase {\n  let a = "😀"\n  @MainActor func testA() {}\n}';
    expect(findTestClasses(src, DEFAULT_BASES)).toEqual([
      {
        name: "FooTests",
        offset: src.indexOf("class"),
        methods: [{ name: "testA", offset: src.indexOf("func") }],
      },
    ]);
  });

  /** Names of the methods found in a test class with the given body. */
  function methods(body: string, rest = ""): string[] {
    const [testClass] = findTestClasses(`class FooTests: XCTestCase {\n${body}\n}\n${rest}`, DEFAULT_BASES);
    return testClass.methods.map((method) => method.name);
  }

  it("is not thrown off by braces and quotes in comments and strings", () => {
    const body = [
      "// doesn't } work",
      '/* } /* " */ } */',
      'let a = #"\\" }"#',
      'let b = "\\(f("}")) }"',
      "func testA() {}",
    ];
    expect(methods(body.join("\n"))).toEqual(["testA"]);
  });

  it("lists only the methods XCTest runs", () => {
    const body = [
      "func testA() async throws { func testInner() {} }",
      "func testB() -> Void {}",
      "// func testCommented() {}",
      "func testWithArgument(_ value: Int) {}",
      "func testResult() -> Int { 1 }",
      "static func testStatic() {}",
      "private func testPrivate() {}",
      "func helper() {}",
    ];
    expect(methods(body.join("\n"))).toEqual(["testA", "testB"]);
  });

  it("lists methods in every #if branch", () => {
    expect(methods("#if DEBUG\nfunc testA() {}\n#else\nfunc testB() {}\n#endif")).toEqual(["testA", "testB"]);
  });

  it("adds methods from the class's extensions in the file", () => {
    expect(methods("func testA() {}", "extension FooTests {\n  func testB() {}\n}")).toEqual(["testA", "testB"]);
  });
});

describe("TestingManager.resolveSPMTestingTarget", () => {
  /** Test targets in each package's manifest, by package folder. Null stands for a manifest that fails to load. */
  let manifests: Record<string, { name: string; type: string; path?: string }[] | null>;

  beforeEach(() => {
    vi.clearAllMocks();
    manifests = {};
    vi.mocked(isFileExists).mockImplementation(async (file) => path.dirname(file) in manifests);
    vi.mocked(exec).mockImplementation(async ({ cwd }) => {
      const targets = manifests[cwd ?? ""];
      if (!targets) {
        throw new Error("invalid manifest");
      }
      return JSON.stringify({ targets });
    });
  });

  /** Resolves one class per file in a single run, and returns the target each one got. */
  async function resolve(files: string[]): Promise<(string | undefined)[]> {
    const manager = new TestingManager({} as ConstructorParameters<typeof TestingManager>[0]);
    const queue = files.map((fsPath) => ({ id: fsPath, uri: { fsPath } }) as vscode.TestItem);
    for (const item of queue) {
      manager.testItems.set(item, { type: "class" });
    }
    await manager.resolveSPMTestingTarget({ queue, workspaceRoot: "/repo" });
    return queue.map((item) => manager.testItems.get(item)?.spmTarget);
  }

  it("resolves every test in the run, across packages", async () => {
    manifests["/repo/A"] = [{ name: "ATests", type: "test" }];
    manifests["/repo/B"] = [{ name: "BTests", type: "test" }];
    expect(await resolve(["/repo/A/Tests/ATests/One.swift", "/repo/B/Tests/BTests/Two.swift"])).toEqual([
      "ATests",
      "BTests",
    ]);
  });

  it("tells apart the targets of one package, reading its manifest once", async () => {
    manifests["/repo"] = [
      { name: "App", type: "regular" },
      { name: "AppTests", type: "test" },
      { name: "AppTestsUI", type: "test" },
      { name: "Custom", type: "test", path: "Checks/" },
    ];
    expect(
      await resolve(["/repo/Tests/AppTests/One.swift", "/repo/Tests/AppTestsUI/Two.swift", "/repo/Checks/Three.swift"]),
    ).toEqual(["AppTests", "AppTestsUI", "Custom"]);
    expect(exec).toHaveBeenCalledTimes(1);
  });

  it("falls back to the folder name for each test when the manifest fails to load", async () => {
    manifests["/repo"] = null;
    expect(await resolve(["/repo/Tests/ATests/One.swift", "/repo/Tests/BTests/Two.swift"])).toEqual([
      "ATests",
      "BTests",
    ]);
    expect(exec).toHaveBeenCalledTimes(1);
  });

  it("leaves a test outside any package without a target", async () => {
    manifests["/repo/A"] = [{ name: "ATests", type: "test" }];
    expect(await resolve(["/repo/AppTests/One.swift", "/repo/A/Tests/ATests/Two.swift"])).toEqual([
      undefined,
      "ATests",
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
