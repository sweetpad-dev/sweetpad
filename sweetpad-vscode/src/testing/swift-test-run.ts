import { existsSync } from "node:fs";
import path from "node:path";

import * as sweetpadLib from "@sweetpad/native";
import * as vscode from "vscode";

import { exec } from "../common/exec.js";
import { commonLogger } from "../common/logger.js";

/**
 * What Swift Testing runs: a test, or the suite or target it is in.
 */
export type SwiftTestItem = {
  item: vscode.TestItem;
  target: string;
  /** Its name, after the suites it is in, outermost first. Empty for a target. */
  path: string[];
  isTest: boolean;
};

/** Why a test failed. */
export type TestFailure = {
  text: string;
  /** The file, with its full path or only by name, and a zero-based line. */
  location: { file: string; line: number } | undefined;
};

type Result = "passed" | "failed" | "skipped";

/** A Swift Testing test in a result bundle. */
export type BundleTest = {
  target: string;
  /** As `-only-testing:` takes it, without the target: `Suite/function()`. */
  identifier: string;
  result: Result;
  failures: TestFailure[];
  /** Bundles of older Xcode versions don't tell an XCTest method from a Swift Testing function. */
  mayBeXCTest: boolean;
};

/** A node of what `xcresulttool get test-results tests` prints. */
type BundleNode = {
  name?: string;
  nodeType?: string;
  nodeIdentifier?: string;
  nodeIdentifierURL?: string;
  result?: string;
  sourceLocation?: { filePath: string; lineNumber: number };
  children?: BundleNode[];
};

// How Xcode puts the location in a message when it doesn't give it on its own
// "MathTests.swift:12: Expectation failed: 1 == 2"
const LOCATION_REGEXP = /^([^/:]+\.swift):(\d+): ([\s\S]*)$/;

/** The failures in `node`, each with the argument it is about if the test takes any. */
function getFailures(node: BundleNode, argument: string | undefined): TestFailure[] {
  return (node.children ?? []).flatMap((child) => {
    const name = child.name ?? "";
    if (child.nodeType === "Failure Message") {
      const [, fileName, lineNumber, rest] = name.match(LOCATION_REGEXP) ?? [];
      const text = rest ?? name;
      const { filePath, lineNumber: line } = child.sourceLocation ?? {
        filePath: fileName,
        lineNumber: Number.parseInt(lineNumber, 10),
      };
      return [
        {
          text: argument === undefined ? text : `${argument}: ${text}`,
          location: filePath === undefined ? undefined : { file: filePath, line: line - 1 },
        },
      ];
    }
    return getFailures(child, child.nodeType === "Arguments" ? name : argument);
  });
}

/** The result of a test case. Undefined when it has none, as when the test process died on it. */
function getResult(node: BundleNode): Result | undefined {
  switch (node.result) {
    case "Passed":
    case "Expected Failure":
      return "passed";
    case "Failed":
      return "failed";
    case "Skipped":
      return "skipped";
    default:
      return undefined;
  }
}

/**
 * The Swift Testing tests in the output of `xcresulttool get test-results tests`
 */
export function parseResultBundle(json: string): BundleTest[] {
  const tests = new Map<string, BundleTest>();

  const visit = (node: BundleNode, target: string | undefined) => {
    if (node.nodeType === "Test Case") {
      const { nodeIdentifier: identifier, nodeIdentifierURL: url } = node;
      const result = getResult(node);
      // Only the URL of an XCTest method is without parentheses
      if (target === undefined || !identifier || !result || (url !== undefined && !url.endsWith(")"))) {
        return;
      }
      // What went wrong outside of any test, such as a crash of the test process, never has a URL
      const mayBeXCTest = url === undefined && identifier.endsWith(")");
      const failures = getFailures(node, undefined);
      const key = `${target}/${identifier}`;
      // Overloads share an identifier
      const overload = tests.get(key);
      if (overload) {
        overload.failures.push(...failures);
        if (result === "failed" || overload.result === "skipped") {
          overload.result = result;
        }
      } else {
        tests.set(key, { target, identifier, result, failures, mayBeXCTest });
      }
      return;
    }
    const isBundle = node.nodeType === "Unit test bundle" || node.nodeType === "UI test bundle";
    for (const child of node.children ?? []) {
      visit(child, isBundle ? node.name : target);
    }
  };

  const { testNodes } = JSON.parse(json) as { testNodes?: BundleNode[] };
  for (const node of testNodes ?? []) {
    visit(node, undefined);
  }
  return [...tests.values()];
}

/**
 * The Swift Testing tests in the result bundle at `bundlePath`. Undefined when it can't be read, as when
 * `xcodebuild` stopped before it ran anything.
 */
export async function readResultBundle(bundlePath: string): Promise<BundleTest[] | undefined> {
  if (!existsSync(bundlePath)) {
    return undefined;
  }
  try {
    const output = await exec({
      command: "xcrun",
      args: ["xcresulttool", "get", "test-results", "tests", "--path", bundlePath, "--compact"],
      cwd: null,
    });
    return parseResultBundle(output);
  } catch (error) {
    commonLogger.error("Failed to read the test results", { error: error, bundlePath: bundlePath });
    return undefined;
  }
}

// An issue fails its test. When a test is repeated, a serial run says no more than that of a repetition that failed.
// "✘ Test adds() recorded an issue at MathTests.swift:9:5: Expectation failed: 1 == 2"
// "✘ Test "Adds numbers" recorded an issue with 1 argument value → 2 at MathTests.swift:9:5: Expectation failed: value == 1"
const ISSUE_REGEXP = / Test (?:"(.*?)"|(\S+)) recorded an issue /;

/**
 * Follow the output of an `xcodebuild` test run for the tests of Swift Testing, and report each one's result to
 * VS Code.
 *
 * A serial run's output names a test without its suite and target, and a parallel run's without its target. So
 * the output only serves to show progress, for the tests it can't confuse, and the rest comes from the result
 * bundle. That has the full paths of failures too, which the output doesn't.
 */
export class SwiftTestReporter {
  private readonly run: vscode.TestRun;
  private readonly items: SwiftTestItem[];
  /** By function name, and by display name. */
  private readonly testsByName = new Map<string, SwiftTestItem[]>();
  private readonly startedItems = new Set<vscode.TestItem>();
  private readonly results = new Map<vscode.TestItem, Result>();
  /** What the output said that is up to the result bundle. */
  private readonly unsettledResults: { candidates: SwiftTestItem[]; result: Result }[] = [];
  /** Tests that failed at least once. They can run again and pass, and the result bundle knows what that makes. */
  private readonly failedItems = new Set<vscode.TestItem>();
  /** How many tests of a name that several share have started and not ended, by what the output calls them. */
  private readonly sharedNames = new Map<string, { candidates: SwiftTestItem[]; running: number }>();

  constructor(options: { run: vscode.TestRun; items: SwiftTestItem[] }) {
    this.run = options.run;
    this.items = options.items;
    for (const test of options.items.filter(({ isTest }) => isTest)) {
      const functionName = test.path.at(-1) ?? "";
      // The label is the display name, if there is one. A raw identifier counts as one in a serial run.
      const rawName = functionName.match(/^`(.*)`\(/)?.[1] ?? functionName;
      for (const name of new Set([functionName, rawName, test.item.label])) {
        this.testsByName.set(name, [...(this.testsByName.get(name) ?? []), test]);
      }
    }
  }

  /**
   * Read one line of the output
   */
  readLine(line: string): void {
    if (!line.includes("Test ")) {
      return;
    }

    const issue = line.match(ISSUE_REGEXP);
    if (issue) {
      this.recordFailure(this.testsByName.get(issue[1] ?? issue[2]) ?? []);
      return;
    }

    const marker = sweetpadLib.testCaseMarker(line);
    // An XCTest method has a class, and no parentheses
    if (!marker || (marker.className !== undefined && marker.className !== null && !marker.name.endsWith(")"))) {
      return;
    }
    const suite = marker.className;
    const candidates = (this.testsByName.get(marker.name) ?? []).filter(
      (test) => !suite || test.path.slice(0, -1).join("/") === suite,
    );
    const { status } = marker;
    const item = candidates.length === 1 ? candidates[0].item : undefined;
    if (status === "started") {
      // After a crash, the tests that had ended start again too
      if (item && !this.results.has(item)) {
        this.startedItems.add(item);
        this.run.started(item);
      } else if (!item) {
        this.countShared(marker, candidates, 1);
      }
      return;
    }
    if (!item) {
      this.countShared(marker, candidates, -1);
    }
    // A parallel run has a line for each argument of a test. Overloads have one each in any run, and differ only
    // in the types of their arguments.
    if (status === "failed") {
      this.recordFailure(candidates);
    } else if (item && candidates[0].path.at(-1)?.endsWith("()") && !this.failedItems.has(item)) {
      this.report(candidates[0], status, []);
    } else {
      this.unsettledResults.push({ candidates, result: status });
    }
  }

  private recordFailure(candidates: SwiftTestItem[]): void {
    this.unsettledResults.push({ candidates, result: "failed" });
    if (candidates.length === 1) {
      const [{ item }] = candidates;
      this.failedItems.add(item);
      this.results.delete(item);
    }
  }

  private countShared(marker: sweetpadLib.TestCaseMarker, candidates: SwiftTestItem[], change: 1 | -1): void {
    const name = `${marker.className ?? ""}/${marker.name}`;
    const running = (this.sharedNames.get(name)?.running ?? 0) + change;
    this.sharedNames.set(name, { candidates, running });
  }

  private report(test: SwiftTestItem, result: Result, failures: TestFailure[]): void {
    const { item } = test;
    this.results.set(item, result);
    if (result === "passed") {
      this.run.passed(item);
    } else if (result === "skipped") {
      this.run.skipped(item);
    } else {
      const messages = failures.map(({ text, location }) => {
        const message = new vscode.TestMessage(text);
        const isFullPath = location !== undefined && path.isAbsolute(location.file);
        const uri = isFullPath ? vscode.Uri.file(location.file) : item.uri;
        if (location && uri && path.basename(uri.fsPath) === path.basename(location.file)) {
          message.location = new vscode.Location(uri, new vscode.Position(location.line, 0));
        }
        return message;
      });
      this.run.failed(item, messages.length > 0 ? messages : new vscode.TestMessage("Test failed."));
    }
  }

  hasFailures(): boolean {
    return [...this.results.values()].includes("failed");
  }

  /**
   * Report what the output left open, from `results` of the result bundle when there are any. `isEverything` is
   * a run of whatever the scheme has, in which a target that never came up is one the scheme leaves out.
   */
  end(options: { results: BundleTest[] | undefined; isCancelled: boolean; isEverything: boolean }): void {
    const { results, isCancelled, isEverything } = options;
    // Two projects can have a target of the same name, and the bundle doesn't say which one it is about
    const itemsByPath = new Map<string, SwiftTestItem[]>();
    for (const test of this.items) {
      const itemPath = [test.target, ...test.path].join("/");
      itemsByPath.set(itemPath, [...(itemsByPath.get(itemPath) ?? []), test]);
    }
    const unlisted = new Map<SwiftTestItem, TestFailure[]>();

    for (const { target, identifier, result, failures, mayBeXCTest } of results ?? []) {
      const tests = itemsByPath.get(`${target}/${identifier}`);
      if (tests) {
        // After a crash, the bundle can have tests that passed as crashed, or not at all
        for (const test of tests.filter(({ item }) => !this.results.has(item))) {
          this.report(test, result, failures);
        }
      } else if (result === "failed" && !mayBeXCTest) {
        // The suite or the target stands in for a test that isn't listed
        let parentPath = `${target}/${identifier}`;
        while (parentPath.includes("/") && !itemsByPath.has(parentPath)) {
          parentPath = parentPath.slice(0, parentPath.lastIndexOf("/"));
        }
        const text = identifier.endsWith(")") ? `${identifier} failed.` : identifier;
        for (const parent of itemsByPath.get(parentPath) ?? []) {
          unlisted.set(parent, [...(unlisted.get(parent) ?? []), { text, location: undefined }, ...failures]);
        }
      }
    }
    for (const [parent, failures] of unlisted) {
      this.report(parent, "failed", failures);
    }

    // Without a word from the bundle, a failure counts for every test it can be about, as long as all of them ran.
    // A pass counts when it can be about one test, and that one had the time to run with all of its arguments.
    const leftOver = this.unsettledResults
      .filter(({ candidates }) => !candidates.some(({ item }) => this.results.has(item)))
      .filter(({ candidates, result }) =>
        isCancelled ? candidates.length === 1 && result === "failed" : candidates.length === 1 || result === "failed",
      )
      .toSorted((a, b) => Number(b.result === "failed") - Number(a.result === "failed"));
    for (const { candidates, result } of leftOver) {
      for (const test of candidates) {
        if (!this.results.has(test.item)) {
          this.report(test, result, []);
        }
      }
    }
    for (const { candidates, running } of this.sharedNames.values()) {
      for (const { item } of running > 0 ? candidates : []) {
        this.startedItems.add(item);
      }
    }

    const seenTargets = new Set([
      ...(results ?? []).map(({ target }) => target),
      ...this.items
        .filter(({ item }) => this.startedItems.has(item) || this.results.has(item))
        .map((test) => test.target),
    ]);
    for (const test of this.items) {
      const { item, target, isTest } = test;
      if (!isTest || this.results.has(item) || (isEverything && !seenTargets.has(target))) {
        continue;
      }
      if (this.startedItems.has(item) && !isCancelled) {
        this.results.set(item, "failed");
        this.run.failed(item, new vscode.TestMessage("The test didn't finish. It may have crashed."));
      } else {
        this.run.skipped(item);
      }
    }
  }
}
