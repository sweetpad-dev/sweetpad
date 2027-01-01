import { describe, expect, it } from "vitest";
import * as vscode from "vscode";

import { type BundleTest, type SwiftTestItem, SwiftTestReporter, parseResultBundle } from "./swift-test-run";

/** A test, or with no `()` at the end a suite or a target, by its path: `Target/Suite/function()`. */
function item(id: string, label?: string): SwiftTestItem {
  const [target, ...path] = id.split("/");
  const name = path.at(-1) ?? target;
  const uri = vscode.Uri.file("/repo/Tests/MathTests.swift");
  return { item: { id, label: label ?? name, uri } as vscode.TestItem, target, path, isTest: name.endsWith(")") };
}

/** The last state of each test after a run that prints `output`, with the messages of a failure. */
function report(options: {
  items: SwiftTestItem[];
  output: string[];
  results?: BundleTest[];
  isCancelled?: boolean;
  isEverything?: boolean;
}): { states: Record<string, string | string[]>; reporter: SwiftTestReporter } {
  const states: Record<string, string | string[]> = {};
  const set = (state: string) => (test: vscode.TestItem) => {
    states[test.id] = state;
  };
  const run = {
    started: set("started"),
    passed: set("passed"),
    skipped: set("skipped"),
    failed: (test: vscode.TestItem, messages: vscode.TestMessage | vscode.TestMessage[]) => {
      // VS Code adds to the messages that it has
      expect(states[test.id]).not.toBeInstanceOf(Array);
      states[test.id] = [messages].flat().map(({ message, location }) => {
        const line = location && (location.range as unknown as vscode.Position).line;
        return `${location ? `${location.uri.fsPath}:${line}: ` : ""}${message as string}`;
      });
    },
  } as unknown as vscode.TestRun;
  const reporter = new SwiftTestReporter({ run, items: options.items });
  for (const line of options.output) {
    reporter.readLine(line);
  }
  reporter.end({
    results: options.results,
    isCancelled: options.isCancelled ?? false,
    isEverything: options.isEverything ?? false,
  });
  return { states, reporter };
}

function result(id: string, state: BundleTest["result"], failures: string[] = []): BundleTest {
  const [target, ...path] = id.split("/");
  return {
    target,
    identifier: path.join("/"),
    result: state,
    failures: failures.map((text) => ({ text, location: undefined })),
    mayBeXCTest: false,
  };
}

describe("SwiftTestReporter", () => {
  it("leaves tests that share a name to the result bundle", () => {
    const { states } = report({
      items: [item("AppTests/A/works()"), item("AppTests/B/works()"), item("KitTests/A/works()")],
      output: [
        "◇ Test works() started.",
        "✔ Test works() passed after 0.001 seconds.",
        "✘ Test works() failed after 0.001 seconds with 1 issue.",
      ],
      results: [
        result("AppTests/A/works()", "passed"),
        result("AppTests/B/works()", "failed", ["Expectation failed: a == b"]),
        result("KitTests/A/works()", "skipped"),
      ],
    });
    expect(states).toEqual({
      "AppTests/A/works()": "passed",
      "AppTests/B/works()": ["Expectation failed: a == b"],
      "KitTests/A/works()": "skipped",
    });
  });

  it("counts a failure for every test it can be about without the bundle", () => {
    const { states, reporter } = report({
      items: [item("AppTests/A/works()"), item("AppTests/B/works()"), item("AppTests/other()")],
      output: [
        "✔ Test works() passed after 0.001 seconds.",
        "✘ Test works() failed after 0.001 seconds with 1 issue.",
        "✔ Test other() passed after 0.001 seconds.",
      ],
    });
    expect(states).toEqual({
      "AppTests/A/works()": ["Test failed."],
      "AppTests/B/works()": ["Test failed."],
      "AppTests/other()": "passed",
    });
    expect(reporter.hasFailures()).toBe(true);
  });

  it("reads the suite in a parallel run", () => {
    const on = "on 'My Mac - xctest (1)' (0.001 seconds)";
    const { states } = report({
      items: [item("AppTests/A/Inner/works()"), item("AppTests/B/works()"), item("AppTests/works()")],
      output: [
        `Test case 'A/Inner/works()' passed ${on}`,
        `Test case 'B/works()' skipped ${on}`,
        // The function of a suite, and an XCTest method
        `Test case 'Other.works()' failed ${on}`,
      ],
      results: [result("AppTests/works()", "passed")],
    });
    expect(states).toEqual({
      "AppTests/A/Inner/works()": "passed",
      "AppTests/B/works()": "skipped",
      "AppTests/works()": "passed",
    });
  });

  it("waits for the bundle with tests that take arguments, and with failures", () => {
    const location = { file: "/repo/Tests/Helpers.swift", line: 7 };
    const { states } = report({
      items: [item("AppTests/param(n:)"), item("AppTests/named()", "A name")],
      output: [
        "Test case 'param(n:)' failed on 'My Mac - xctest (1)' (0.001 seconds)",
        "Test case 'param(n:)' passed on 'My Mac - xctest (1)' (0.001 seconds)",
        '\u200B✘ Test "A name" failed after 0.001 seconds with 1 issue.',
      ],
      results: [
        result("AppTests/param(n:)", "failed", ["1: No"]),
        { ...result("AppTests/named()", "failed"), failures: [{ text: "n == 1\nn → 2", location }] },
      ],
    });
    expect(states).toEqual({
      "AppTests/param(n:)": ["1: No"],
      "AppTests/named()": ["/repo/Tests/Helpers.swift:7: n == 1\nn → 2"],
    });
  });

  it("keeps what the output said when the bundle blames a crash on every test", () => {
    const { states } = report({
      items: [item("AppTests/fine()"), item("AppTests/crashes()"), item("AppTests/`raw name`()")],
      output: [
        "◇ Test fine() started.",
        "◇ Test crashes() started.",
        '✔ Test "raw name" passed after 0.001 seconds.',
        "✔ Test fine() passed after 0.001 seconds.",
        "Restarting after unexpected exit, crash, or test timeout; summary will include totals from previous launches.",
        "◇ Test fine() started.",
      ],
      results: [result("AppTests/fine()", "failed", ["Test crashed with signal trap."])],
    });
    expect(states).toEqual({
      "AppTests/fine()": "passed",
      "AppTests/`raw name`()": "passed",
      "AppTests/crashes()": ["The test didn't finish. It may have crashed."],
    });
  });

  it("leaves a test that failed and then passed to the bundle", () => {
    const options = {
      items: [item("AppTests/a()")],
      output: [
        "✘ Test a() failed after 0.001 seconds with 1 issue.",
        "◇ Test a() started.",
        "✔ Test a() passed after 0.001 seconds.",
      ],
    };
    const failed = result("AppTests/a()", "failed", ["No"]);
    expect(report({ ...options, results: [failed] }).states).toEqual({ "AppTests/a()": ["No"] });
    // A retry makes up for the failure
    const retried = result("AppTests/a()", "passed");
    expect(report({ ...options, results: [retried] }).states).toEqual({ "AppTests/a()": "passed" });
  });

  it("leaves a test that failed in one of its repetitions to the bundle", () => {
    // As a serial run with `-test-iterations 2` prints it
    const { states } = report({
      items: [item("AppTests/a()"), item("AppTests/b()", "Display name")],
      output: [
        "◇ Test a() started.",
        "✘ Test a() recorded an issue at MathTests.swift:20:9: Expectation failed: again",
        "◇ Test a() started (repetition 2).",
        "✔ Test a() passed after 0.001 seconds.",
        '✘ Test "Display name" recorded an issue with 1 argument n → 2 at MathTests.swift:9:5: Expectation failed: n',
        '✔ Test "Display name" passed after 0.001 seconds.',
      ],
      results: [result("AppTests/a()", "failed", ["No"]), result("AppTests/b()", "failed", ["No"])],
    });
    expect(states).toEqual({ "AppTests/a()": ["No"], "AppTests/b()": ["No"] });
  });

  it("doesn't pass a test for one of the same name, or for one argument, when canceled", () => {
    const { states } = report({
      items: [item("AppTests/A/works()"), item("AppTests/B/works()"), item("AppTests/param(n:)")],
      output: [
        "✔ Test works() passed after 0.001 seconds.",
        "Test case 'param(n:)' passed on 'My Mac - xctest (1)' (0.001 seconds)",
      ],
      isCancelled: true,
    });
    expect(new Set(Object.values(states))).toEqual(new Set(["skipped"]));
  });

  it("fails a test that never ends when another one of its name did", () => {
    const { states } = report({
      items: [item("AppTests/A/works()"), item("AppTests/B/works()")],
      output: ["◇ Test works() started.", "✔ Test works() passed after 0.001 seconds.", "◇ Test works() started."],
      results: [result("AppTests/A/works()", "passed")],
    });
    expect(states).toEqual({
      "AppTests/A/works()": "passed",
      "AppTests/B/works()": ["The test didn't finish. It may have crashed."],
    });
  });

  it("gives a result to the targets of the same name in every project", () => {
    const second = item("AppTests/a()");
    const { states } = report({
      items: [item("AppTests/a()"), { ...second, item: { ...second.item, id: "second" } as vscode.TestItem }],
      output: [],
      results: [result("AppTests/a()", "passed")],
    });
    expect(states).toEqual({ "AppTests/a()": "passed", second: "passed" });
  });

  it("doesn't take a method that may be XCTest's for an unlisted test", () => {
    const { states } = report({
      items: [item("AppTests"), item("AppTests/a()")],
      output: [],
      results: [
        result("AppTests/a()", "passed"),
        { ...result("AppTests/FooTests/testA()", "failed"), mayBeXCTest: true },
      ],
    });
    expect(states).toEqual({ "AppTests/a()": "passed" });
  });

  it("shows a crash outside of any test on the target", () => {
    const { states, reporter } = report({
      items: [item("AppTests"), item("AppTests/fine()")],
      output: [],
      results: [result("AppTests/xctest (1) encountered an error", "failed", ["Early unexpected exit"])],
      isEverything: true,
    });
    expect(states).toEqual({
      AppTests: ["xctest (1) encountered an error", "Early unexpected exit"],
      "AppTests/fine()": "skipped",
    });
    expect(reporter.hasFailures()).toBe(true);
  });

  it("finds the file of a failure that only has its name", () => {
    const at = { text: "No", location: { file: "MathTests.swift", line: 1 } };
    const elsewhere = { text: "No", location: { file: "Helpers.swift", line: 1 } };
    const { states } = report({
      items: [item("AppTests/a()"), item("AppTests/b()")],
      output: [],
      results: [
        { ...result("AppTests/a()", "failed"), failures: [at] },
        { ...result("AppTests/b()", "failed"), failures: [elsewhere] },
      ],
    });
    expect(states).toEqual({ "AppTests/a()": ["/repo/Tests/MathTests.swift:1: No"], "AppTests/b()": ["No"] });
  });

  it("shows a failure in a test that isn't listed on its suite", () => {
    const { states } = report({
      items: [item("AppTests"), item("AppTests/A"), item("AppTests/A/works()")],
      output: [],
      results: [result("AppTests/A/works()", "passed"), result("AppTests/A/Inner/generated()", "failed", ["No"])],
    });
    expect(states).toEqual({
      "AppTests/A/works()": "passed",
      "AppTests/A": ["A/Inner/generated() failed.", "No"],
    });
  });

  it("fails a test that never ends, unless the run was canceled", () => {
    const items = [item("AppTests/crashes()"), item("AppTests/waits()")];
    const output = ["◇ Test crashes() started."];
    expect(report({ items, output }).states).toEqual({
      "AppTests/crashes()": ["The test didn't finish. It may have crashed."],
      "AppTests/waits()": "skipped",
    });
    expect(report({ items, output, isCancelled: true }).states).toEqual({
      "AppTests/crashes()": "skipped",
      "AppTests/waits()": "skipped",
    });
  });

  it("leaves alone the targets that running everything didn't touch", () => {
    const { states } = report({
      items: [item("AppTests/a()"), item("AppTests/b()"), item("KitTests/c()")],
      output: [],
      results: [result("AppTests/a()", "passed")],
      isEverything: true,
    });
    expect(states).toEqual({ "AppTests/a()": "passed", "AppTests/b()": "skipped" });
  });
});

function failure(name: string) {
  return { name, nodeType: "Failure Message", sourceLocation: { filePath: "/repo/Tests.swift", lineNumber: 8 } };
}

function testCase(name: string, state: string, url?: string) {
  return { name, nodeType: "Test Case", nodeIdentifier: name, nodeIdentifierURL: url, result: state };
}

describe("parseResultBundle", () => {
  it("reads Swift Testing tests, and leaves XCTest's out", () => {
    // As Xcode 27 writes it, with fewer tests
    const url = "test://com.apple.xcode/App/AppTests";
    const json = JSON.stringify({
      testNodes: [
        {
          name: "App",
          nodeType: "Test Plan",
          children: [
            {
              name: "AppTests",
              nodeType: "Unit test bundle",
              nodeIdentifierURL: url,
              children: [
                {
                  name: "free()",
                  nodeType: "Test Case",
                  nodeIdentifier: "free()",
                  nodeIdentifierURL: `${url}/free()`,
                  result: "Passed",
                },
                {
                  name: "FooTests",
                  nodeType: "Test Suite",
                  children: [
                    {
                      name: "testA()",
                      nodeType: "Test Case",
                      nodeIdentifier: "FooTests/testA()",
                      nodeIdentifierURL: `${url}/FooTests/testA`,
                      result: "Failed",
                      children: [failure("XCTAssertTrue failed")],
                    },
                  ],
                },
                {
                  name: "Greeting",
                  nodeType: "Test Suite",
                  children: [
                    {
                      name: "A display name",
                      nodeType: "Test Case",
                      nodeIdentifier: "Greeting/named()",
                      nodeIdentifierURL: `${url}/Greeting/named()`,
                      result: "Failed",
                      children: [failure("Expectation failed: Bool(false)\nfalse → ()")],
                    },
                    {
                      name: "param(n:)",
                      nodeType: "Test Case",
                      nodeIdentifier: "Greeting/param(n:)",
                      nodeIdentifierURL: `${url}/Greeting/param(n:)`,
                      result: "Failed",
                      children: [
                        { name: "1", nodeType: "Arguments", result: "Passed" },
                        {
                          name: "2",
                          nodeType: "Arguments",
                          result: "Failed",
                          // Without the location of its own
                          children: [{ name: "Tests.swift:8: n == 1\nn → 2", nodeType: "Failure Message" }],
                        },
                      ],
                    },
                  ],
                },
              ],
            },
          ],
        },
      ],
    });
    const location = { file: "/repo/Tests.swift", line: 7 };
    expect(parseResultBundle(json)).toEqual([
      result("AppTests/free()", "passed"),
      {
        ...result("AppTests/Greeting/named()", "failed"),
        failures: [{ text: "Expectation failed: Bool(false)\nfalse → ()", location }],
      },
      {
        ...result("AppTests/Greeting/param(n:)", "failed"),
        failures: [{ text: "2: n == 1\nn → 2", location: { file: "Tests.swift", line: 7 } }],
      },
    ]);
  });

  it("leaves out tests without a result, and marks what it can't tell from XCTest", () => {
    const json = JSON.stringify({
      testNodes: [
        {
          name: "AppTests",
          nodeType: "Unit test bundle",
          children: [
            testCase("slow()", "unknown", "test://com.apple.xcode/App/AppTests/slow()"),
            testCase("known()", "Expected Failure", "test://com.apple.xcode/App/AppTests/known()"),
            testCase("old()", "Passed"),
            testCase("xctest (1) encountered an error", "Failed"),
          ],
        },
      ],
    });
    expect(parseResultBundle(json)).toEqual([
      result("AppTests/known()", "passed"),
      { ...result("AppTests/old()", "passed"), mayBeXCTest: true },
      result("AppTests/xctest (1) encountered an error", "failed"),
    ]);
  });
});
