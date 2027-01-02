import { describe, expect, it } from "vitest";
import type * as vscode from "vscode";

import type { SwiftTestItem } from "./swift-test-run";
import { TestOutput } from "./test-output";
import type { TestRunClass } from "./test-run";

const item = (id: string, label = id) => ({ id, label }) as vscode.TestItem;

function testClass(target: string, name: string, methods: string[]): TestRunClass {
  return {
    item: item(name),
    name,
    target,
    methods: new Map(methods.map((method) => [method, item(`${target}/${name}/${method}`)])),
  };
}

function swiftTest(target: string, name: string, argumentItems?: vscode.TestItem[]): SwiftTestItem {
  return { item: item(`${target}/${name}`, name), target, path: [name], isTest: true, argumentItems };
}

/** Each line that the run was given, after the id of its test if it has one. */
function record(options: { classes?: TestRunClass[]; swiftItems?: SwiftTestItem[] }) {
  const lines: string[] = [];
  const run = {
    appendOutput: (text: string, _: undefined, test?: vscode.TestItem) => {
      expect(text.endsWith("\r\n")).toBe(true);
      lines.push(`${test?.id ?? "-"}: ${text.slice(0, -2)}`);
    },
  } as unknown as vscode.TestRun;
  const output = new TestOutput({ run, classes: options.classes ?? [], swiftItems: options.swiftItems ?? [] });
  return { output, lines };
}

const FOO = testClass("AppTests", "FooTests", ["testA", "testB"]);
const FOO_LOG = [
  "Test Suite 'FooTests' started at 2027-01-02 01:15:39.426.",
  "Test Case '-[AppTests.FooTests testA]' started.",
  "hello",
  "Test Case '-[AppTests.FooTests testA]' passed (0.001 seconds).",
  "between",
  "Test Case '-[AppTests.FooTests testB]' started.",
  "no line breakTest Case '-[AppTests.FooTests testB]' passed (0.001 seconds).",
];
const FOO_LINES = [
  "-: Test Suite 'FooTests' started at 2027-01-02 01:15:39.426.",
  "AppTests/FooTests/testA: Test Case '-[AppTests.FooTests testA]' started.",
  "AppTests/FooTests/testA: hello",
  "AppTests/FooTests/testA: Test Case '-[AppTests.FooTests testA]' passed (0.001 seconds).",
  "-: between",
  "AppTests/FooTests/testB: Test Case '-[AppTests.FooTests testB]' started.",
  "AppTests/FooTests/testB: no line break",
  "AppTests/FooTests/testB: Test Case '-[AppTests.FooTests testB]' passed (0.001 seconds).",
];

describe("TestOutput", () => {
  it("gives an XCTest test what comes between its start and its end", () => {
    const { output, lines } = record({ classes: [FOO] });
    FOO_LOG.forEach((line) => output.readLine(line));
    expect(lines).toEqual(FOO_LINES);
    expect(output.needsProcessOutputs()).toBe(false);
  });

  it("gives a Swift Testing test what is printed while no other one runs", () => {
    const { output, lines } = record({
      swiftItems: [swiftTest("AppTests", "one()"), swiftTest("AppTests", "two(_:)")],
    });
    for (const line of [
      "◇ Test run started.",
      "\u200B◇ Test one() started.",
      "\u200Balone\u200B",
      "◇ Test two(_:) started.",
      "either",
      "◇ Test case passing 1 argument value → 5 to two(_:) started.",
      "✘ Test one() recorded an issue at A.swift:9:5: Expectation failed: 1 == 2",
      "↳ Comment",
      "✘ Test one() failed after 0.3 seconds with 1 issue.",
      "◇ Test case passing 1 argument value → 10 to two(_:) started.",
      "value 30◇ Test case passing 1 argument value → 20 to two(_:) started.",
      "✔ Test two(_:) with 2 test cases passed after 0.001 seconds.",
      "after",
    ]) {
      output.readLine(line);
    }
    expect(lines).toEqual([
      "-: ◇ Test run started.",
      "AppTests/one(): ◇ Test one() started.",
      "AppTests/one(): alone",
      "AppTests/two(_:): ◇ Test two(_:) started.",
      "-: either",
      "AppTests/two(_:): ◇ Test case passing 1 argument value → 5 to two(_:) started.",
      "AppTests/one(): ✘ Test one() recorded an issue at A.swift:9:5: Expectation failed: 1 == 2",
      "AppTests/one(): ↳ Comment",
      "AppTests/one(): ✘ Test one() failed after 0.3 seconds with 1 issue.",
      "AppTests/two(_:): ◇ Test case passing 1 argument value → 10 to two(_:) started.",
      "AppTests/two(_:): value 30",
      "AppTests/two(_:): ◇ Test case passing 1 argument value → 20 to two(_:) started.",
      "AppTests/two(_:): ✔ Test two(_:) with 2 test cases passed after 0.001 seconds.",
      "-: after",
    ]);
  });

  it("gives the output to the argument that the test was run with", () => {
    const { output, lines } = record({ swiftItems: [swiftTest("AppTests", "two(_:)", [item("argument")])] });
    output.readLine("◇ Test two(_:) started.");
    output.readLine("value");
    expect(lines).toEqual(["argument: ◇ Test two(_:) started.", "argument: value"]);
  });

  it("has no test for output after a crash", () => {
    const { output, lines } = record({ classes: [FOO], swiftItems: [swiftTest("AppTests", "one()")] });
    output.readLine("Test Case '-[AppTests.FooTests testA]' started.");
    output.readLine("Restarting after unexpected exit, crash, or test timeout; summary will include totals");
    output.readLine("later");
    expect(lines.at(-1)).toBe("-: later");
  });

  it("takes the output of a parallel run from the result bundle", () => {
    // Without the target, nothing says which test of the two this is
    const swiftItems = [swiftTest("AppTests", "one()"), swiftTest("KitTests", "one()")];
    const { output, lines } = record({ classes: [FOO], swiftItems });
    output.readLine("Test case 'FooTests.testA()' passed on 'My Mac - xctest (87762)' (0.000 seconds)");
    expect(output.needsProcessOutputs()).toBe(true);
    lines.length = 0;

    output.addProcessOutputs([
      { target: "AppTests", text: `${FOO_LOG.join("\n")}\n` },
      { target: "KitTests", text: "◇ Test one() started.\nhi\n" },
    ]);
    expect(lines).toEqual([...FOO_LINES, "KitTests/one(): ◇ Test one() started.", "KitTests/one(): hi"]);
  });

  it("doesn't repeat a target of a parallel run that was serial", () => {
    const { output, lines } = record({ classes: [FOO], swiftItems: [swiftTest("KitTests", "one()")] });
    output.readLine("Test case 'Suite/one()' passed on 'My Mac - xctest (87762)' (0.000 seconds)");
    FOO_LOG.forEach((line) => output.readLine(line));
    lines.length = 0;
    output.addProcessOutputs([
      { target: "AppTests", text: FOO_LOG.join("\n") },
      { target: "KitTests", text: "◇ Test one() started." },
    ]);
    expect(lines).toEqual(["KitTests/one(): ◇ Test one() started."]);
  });
});
