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

/**
 * The Swift Testing tests in the output of `xcresulttool get test-results tests`
 */
export function parseResultBundle(json: string): BundleTest[] {
  const tests = new Map<string, BundleTest>();

  const visit = (node: BundleNode, target: string | undefined) => {
    if (node.nodeType === "Test Case") {
      // Only the URL of an XCTest method is without parentheses. What went wrong outside of any test, such as a
      // crash of the test process, has no URL.
      const isSwiftTest = node.nodeIdentifierURL === undefined || node.nodeIdentifierURL.endsWith(")");
      if (target === undefined || !node.nodeIdentifier || !isSwiftTest) {
        return;
      }
      const result = node.result === "Failed" ? "failed" : node.result === "Skipped" ? "skipped" : "passed";
      const failures = getFailures(node, undefined);
      const key = `${target}/${node.nodeIdentifier}`;
      // Overloads share an identifier
      const overload = tests.get(key);
      if (overload) {
        overload.failures.push(...failures);
        if (result === "failed" || overload.result === "skipped") {
          overload.result = result;
        }
      } else {
        tests.set(key, { target, identifier: node.nodeIdentifier, result, failures });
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
      }
      return;
    }
    // A parallel run has a line for each argument of a test. Overloads have one each in any run, and differ only
    // in the types of their arguments.
    if (item && status !== "failed" && candidates[0].path.at(-1)?.endsWith("()")) {
      this.report(candidates[0], status, []);
    } else {
      // A test can run several times, and have passed before
      if (item) {
        this.results.delete(item);
      }
      this.unsettledResults.push({ candidates, result: status });
    }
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
    const itemsByPath = new Map(this.items.map((test) => [[test.target, ...test.path].join("/"), test]));
    const unlisted = new Map<SwiftTestItem, TestFailure[]>();

    for (const { target, identifier, result, failures } of results ?? []) {
      const test = itemsByPath.get(`${target}/${identifier}`);
      if (test) {
        // After a crash, the bundle can have tests that passed as crashed, or not at all
        if (!this.results.has(test.item)) {
          this.report(test, result, failures);
        }
      } else if (result === "failed") {
        // The suite or the target stands in for a test that isn't listed
        let parentPath = `${target}/${identifier}`;
        while (parentPath.includes("/") && !itemsByPath.has(parentPath)) {
          parentPath = parentPath.slice(0, parentPath.lastIndexOf("/"));
        }
        const parent = itemsByPath.get(parentPath);
        if (parent) {
          const failure = {
            text: identifier.endsWith(")") ? `${identifier} failed.` : identifier,
            location: undefined,
          };
          unlisted.set(parent, [...(unlisted.get(parent) ?? []), failure, ...failures]);
        }
      }
    }
    for (const [parent, failures] of unlisted) {
      this.report(parent, "failed", failures);
    }

    // Without a word from the bundle, a failure counts for every test it can be about
    const leftOver = this.unsettledResults
      .filter(({ candidates }) => !candidates.some(({ item }) => this.results.has(item)))
      .toSorted((a, b) => Number(b.result === "failed") - Number(a.result === "failed"));
    for (const { candidates, result } of leftOver) {
      for (const test of candidates) {
        if (!this.results.has(test.item)) {
          this.report(test, result, []);
        }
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
