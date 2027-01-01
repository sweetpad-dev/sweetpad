import { describe, expect, it } from "vitest";
import * as vscode from "vscode";

import { type TestRunClass, TestRunReporter, getRuntimeClassName } from "./test-run";

/** What a run told VS Code: the last state of each test, with the messages of a failure. */
class RecordedRun {
  readonly results: Record<string, string | string[]> = {};

  started(item: vscode.TestItem) {
    this.results[item.id] = "started";
  }
  passed(item: vscode.TestItem) {
    this.results[item.id] = "passed";
  }
  skipped(item: vscode.TestItem) {
    this.results[item.id] = "skipped";
  }
  failed(item: vscode.TestItem, messages: vscode.TestMessage | vscode.TestMessage[]) {
    this.results[item.id] = [messages].flat().map(({ message, location }) => {
      const line = location ? `${location.uri.fsPath}:${(location.range as unknown as vscode.Position).line}: ` : "";
      return `${line}${message as string}`;
    });
  }
}

function testClass(target: string | undefined, name: string, methods: string[]): TestRunClass {
  const id = `${target}/${name}`;
  const item = (itemId: string) => ({ id: itemId }) as vscode.TestItem;
  return {
    item: item(id),
    name,
    target,
    methods: new Map(methods.map((method) => [method, item(`${id}/${method}`)])),
  };
}

function report(options: {
  classes: TestRunClass[];
  output: string[];
  isCancelled?: boolean;
  isEverything?: boolean;
}): { results: RecordedRun["results"]; reporter: TestRunReporter } {
  const run = new RecordedRun();
  const reporter = new TestRunReporter({ run: run as unknown as vscode.TestRun, classes: options.classes });
  for (const line of options.output) {
    reporter.readLine(line);
  }
  reporter.end({ isCancelled: options.isCancelled ?? false, isEverything: options.isEverything ?? false });
  return { results: run.results, reporter };
}

describe("getRuntimeClassName", () => {
  it("mangles the name of a nested class", () => {
    const target = "AaTests";
    expect(getRuntimeClassName({ target, name: "FooTests", enclosingTypes: [] })).toBe("FooTests");
    // As Xcode 27.3 lists it
    expect(getRuntimeClassName({ target, name: "InnerTests", enclosingTypes: [{ kind: "enum", name: "Outer" }] })).toBe(
      "_TtCO7AaTests5Outer10InnerTests",
    );
    expect(
      getRuntimeClassName({
        target: "Aa-Tests",
        name: "InnerTests",
        enclosingTypes: [
          { kind: "enum", name: "Outer" },
          { kind: "struct", name: "Mid" },
        ],
      }),
    ).toBe("_TtCVO8Aa_Tests5Outer3Mid10InnerTests");
  });
});

describe("TestRunReporter", () => {
  it("reads the mangled name of a nested or a private class", () => {
    const { results } = report({
      classes: [testClass("AaTests", "InnerTests", ["testA"]), testClass("AaTests", "PrivateTests", ["testB"])],
      output: [
        "/repo/Foo.swift:12: error: -[_TtCO7AaTests5Outer10InnerTests testA] : XCTAssertTrue failed",
        "Test Case '-[_TtCO7AaTests5Outer10InnerTests testA]' failed (0.001 seconds).",
        "Test Case '-[_TtC7AaTestsP33_0123456789ABCDEF0123456789ABCDEF12PrivateTests testB]' passed (0.001 seconds).",
      ],
    });
    expect(results).toEqual({
      "AaTests/InnerTests/testA": ["/repo/Foo.swift:11: XCTAssertTrue failed"],
      "AaTests/PrivateTests/testB": "passed",
    });
  });

  it("tells classes of the same name apart by the module in the output", () => {
    const { results } = report({
      classes: [
        testClass("App-Tests", "FooTests", ["testA", "testB"]),
        testClass("KitTests", "FooTests", ["testA"]),
        testClass("KitTests", "BarTests", ["testC"]),
      ],
      output: [
        "Test Suite 'FooTests' started at 2027-01-01 12:00:00.000.",
        "Test Case '-[App_Tests.FooTests testA]' started.",
        "Test Case '-[App_Tests.FooTests testA]' passed (0.001 seconds).",
        "Test Case '-[App_Tests.FooTests testB]' started.",
        "Test Case '-[App_Tests.FooTests testB]' skipped (0.001 seconds).",
        "Test Case '-[KitTests.FooTests testA]' started.",
        "/repo/Foo.swift:12: error: -[KitTests.FooTests testA] : XCTAssertEqual failed: (1) is not equal to (2)",
        "/repo/Foo.swift:13: error: -[KitTests.FooTests testA] : XCTAssertTrue failed",
        "Test Case '-[KitTests.FooTests testA]' failed (0.100 seconds).",
      ],
    });
    expect(results).toEqual({
      "App-Tests/FooTests/testA": "passed",
      "App-Tests/FooTests/testB": "skipped",
      "KitTests/FooTests/testA": [
        "/repo/Foo.swift:11: XCTAssertEqual failed: (1) is not equal to (2)",
        "/repo/Foo.swift:12: XCTAssertTrue failed",
      ],
      // Nothing was said about it
      "KitTests/BarTests/testC": "skipped",
    });
  });

  it("reads the results of a parallel run", () => {
    const { results, reporter } = report({
      classes: [testClass("AppTests", "FooTests", ["testA", "testB"])],
      output: [
        "Test case 'FooTests.testA()' passed on 'Clone 1 of iPhone 14 - App (27767)' (0.000 seconds)",
        "Test case 'FooTests.testB()' failed on 'Clone 1 of iPhone 14 - App (27767)' (0.154 seconds)",
      ],
    });
    expect(results).toEqual({
      "AppTests/FooTests/testA": "passed",
      "AppTests/FooTests/testB": ["Test failed (error message is not extracted)."],
    });
    expect(reporter.hasFailures()).toBe(true);
  });

  it("leaves the tests of a Swift Testing suite with the name of a class alone", () => {
    const { results, reporter } = report({
      classes: [testClass("AppTests", "FooTests", ["testA"])],
      output: [
        "Test case 'FooTests.testA()' passed on 'My Mac - xctest (1)' (0.001 seconds)",
        "Test case 'FooTests/works()' failed on 'My Mac - xctest (2)' (0.001 seconds)",
      ],
    });
    expect(results).toEqual({ "AppTests/FooTests/testA": "passed" });
    expect(reporter.hasFailures()).toBe(false);
  });

  it("doesn't hide a failure behind a test of the same name in another target", () => {
    const { results } = report({
      classes: [testClass("A", "FooTests", ["testA"]), testClass("B", "FooTests", ["testA"])],
      output: [
        "Test case 'FooTests.testA()' failed on 'My Mac - xctest (1)' (0.154 seconds)",
        "Test case 'FooTests.testA()' passed on 'My Mac - xctest (2)' (0.000 seconds)",
      ],
    });
    expect(Object.values(results)).toEqual([expect.any(Array), expect.any(Array)]);
  });

  it("takes the last result of a test that is run again", () => {
    const { results, reporter } = report({
      classes: [testClass("AppTests", "FooTests", ["testA"])],
      output: [
        "Test Case '-[AppTests.FooTests testA]' failed (0.100 seconds).",
        "Test Case '-[AppTests.FooTests testA]' passed (0.100 seconds).",
      ],
    });
    expect(results).toEqual({ "AppTests/FooTests/testA": "passed" });
    expect(reporter.hasFailures()).toBe(false);
  });

  it("shows the result of a test the class doesn't list on the class", () => {
    const { results } = report({
      classes: [testClass("AppTests", "FooTests", ["testA"]), testClass("AppTests", "Specs", [])],
      output: [
        "Test Case '-[AppTests.FooTests testA]' passed (0.100 seconds).",
        "/repo/Base.swift:5: error: -[AppTests.FooTests testInherited] : XCTAssertTrue failed",
        "Test Case '-[AppTests.FooTests testInherited]' failed (0.100 seconds).",
        "Test Case '-[AppTests.Specs does_it_work]' passed (0.100 seconds).",
      ],
    });
    expect(results).toEqual({
      "AppTests/FooTests/testA": "passed",
      "AppTests/FooTests": ["testInherited failed.", "/repo/Base.swift:4: XCTAssertTrue failed"],
      "AppTests/Specs": "passed",
    });
  });

  it("fails a test that never ends, unless the run was canceled", () => {
    const classes = [testClass("AppTests", "FooTests", ["testA", "testB"])];
    const output = ["Test Case '-[AppTests.FooTests testA]' started."];
    expect(report({ classes, output }).results).toEqual({
      "AppTests/FooTests/testA": ["The test didn't finish. It may have crashed."],
      "AppTests/FooTests/testB": "skipped",
    });
    expect(report({ classes, output, isCancelled: true }).results).toEqual({
      "AppTests/FooTests/testA": "skipped",
      "AppTests/FooTests/testB": "skipped",
    });
  });

  it("leaves alone the targets that running everything didn't touch", () => {
    const { results } = report({
      classes: [testClass("AppTests", "FooTests", ["testA", "testB"]), testClass("KitTests", "BarTests", ["testC"])],
      output: ["Test Case '-[AppTests.FooTests testA]' passed (0.100 seconds)."],
      isEverything: true,
    });
    expect(results).toEqual({ "AppTests/FooTests/testA": "passed", "AppTests/FooTests/testB": "skipped" });
  });

  it("keeps the reason xcodebuild gives for not running", () => {
    const { reporter } = report({
      classes: [testClass("AppTests", "FooTests", ["testA"])],
      output: [
        "Command line invocation:",
        "",
        "xcodebuild: error: Failed to build project App with scheme App.: Tests in the target can't be run",
        "",
        "Something else",
      ],
    });
    expect(reporter.hasFailures()).toBe(false);
    expect(reporter.getError()).toBe(
      "xcodebuild: error: Failed to build project App with scheme App.: Tests in the target can't be run",
    );
  });
});
