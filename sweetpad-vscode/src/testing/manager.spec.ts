import path from "node:path";

import { beforeEach, describe, expect, it, vi } from "vitest";
import type * as vscode from "vscode";

import { errorReporting } from "../common/error-reporting";
import { exec } from "../common/exec";
import { isFileExists } from "../common/files";
import { commonLogger } from "../common/logger";
import { QuickPickCancelledError } from "../common/quick-pick";
import { TestingManager, extractCodeBlock, findTestClasses } from "./manager";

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
  return findTestClasses(src, bases).map((match) => match.className);
}

describe("findTestClasses", () => {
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

  it("skips a declaration with no body", () => {
    expect(names("class FooTests: XCTestCase")).toEqual([]);
  });

  it("finds every test class in a file, leaving other classes out", () => {
    const src = ["class Helper: NSObject {}", "class FooTests: XCTestCase {}", "class BarTests: BaseTestCase {}"].join(
      "\n",
    );
    expect(names(src, new Set(["XCTestCase", "BaseTestCase"]))).toEqual(["FooTests", "BarTests"]);
  });

  it("reports the declaration and body offsets", () => {
    const src = "// header\nclass FooTests: XCTestCase, Sendable {\n}";
    expect(findTestClasses(src, DEFAULT_BASES)).toEqual([
      {
        className: "FooTests",
        declarationIndex: src.indexOf("class FooTests"),
        bodyIndex: src.indexOf("{"),
      },
    ]);
  });
});

describe("extractCodeBlock", () => {
  /** Checks that the block opening `body` ends where `body` does, with another class right after it. */
  function expectWholeBlock(body: string) {
    const src = `class FooTests: XCTestCase ${body}\nclass BarTests: XCTestCase {}`;
    expect(extractCodeBlock(src, src.indexOf("{"))).toBe(body);
  }

  it("keeps nested blocks", () => {
    expectWholeBlock("{\n  func testA() { if true { run() } }\n}");
  });

  it("is not thrown off by an apostrophe in a comment", () => {
    expectWholeBlock("{\n  // this doesn't work yet\n  func testA() {}\n}");
  });

  it("is not thrown off by an apostrophe in a string", () => {
    expectWholeBlock('{\n  let message = "doesn\'t {"\n  func testA() {}\n}');
  });

  it("ignores braces and quotes in comments", () => {
    expectWholeBlock('{\n  // } "\n  /* } /* " */ } */\n  func testA() {}\n}');
  });

  it("ignores braces after an escaped quote", () => {
    expectWholeBlock('{\n  let json = "\\"}"\n  func testA() {}\n}');
  });

  it("ignores braces in multi-line and raw strings", () => {
    expectWholeBlock('{\n  let a = """\n  } " }\n  """\n  let b = #"\\" }"#\n  func testA() {}\n}');
  });

  it("reads strings nested in an interpolation", () => {
    expectWholeBlock('{\n  let a = "\\(names.map { "}\\($0)" }) }"\n  func testA() {}\n}');
  });

  it("returns null for a block that never closes", () => {
    expect(extractCodeBlock("{ func testA() {}", 0)).toBeNull();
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
