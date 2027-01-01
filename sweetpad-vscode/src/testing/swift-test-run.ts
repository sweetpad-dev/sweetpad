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

type Result = "passed" | "failed" | "skipped";

/** A Swift Testing test in a result bundle. */
export type BundleTest = {
  target: string;
  /** As `-only-testing:` takes it, without the target: `Suite/function()`. */
  identifier: string;
  result: Result;
  messages: string[];
};

/** A node of what `xcresulttool get test-results tests` prints. */
type BundleNode = {
  name?: string;
  nodeType?: string;
  nodeIdentifier?: string;
  nodeIdentifierURL?: string;
  result?: string;
  children?: BundleNode[];
};

/** The failures in `node`, each with the argument it is about if the test takes any. */
function getFailureMessages(node: BundleNode, argument: string | undefined): string[] {
  return (node.children ?? []).flatMap((child) => {
    const name = child.name ?? "";
    if (child.nodeType === "Failure Message") {
      return [argument === undefined ? name : `${argument}: ${name}`];
    }
    return getFailureMessages(child, child.nodeType === "Arguments" ? name : argument);
  });
}

/**
 * The Swift Testing tests in the output of `xcresulttool get test-results tests`
 */
export function parseResultBundle(json: string): BundleTest[] {
  const tests = new Map<string, BundleTest>();

  const visit = (node: BundleNode, target: string | undefined) => {
    if (node.nodeType === "Test Case") {
      // Only the URL of an XCTest method is without parentheses
      if (target === undefined || !node.nodeIdentifier || !node.nodeIdentifierURL?.endsWith(")")) {
        return;
      }
      const result = node.result === "Failed" ? "failed" : node.result === "Skipped" ? "skipped" : "passed";
      const messages = getFailureMessages(node, undefined);
      const key = `${target}/${node.nodeIdentifier}`;
      // Overloads share an identifier
      const overload = tests.get(key);
      if (overload) {
        overload.messages.push(...messages);
        if (result === "failed" || overload.result === "skipped") {
          overload.result = result;
        }
      } else {
        tests.set(key, { target, identifier: node.nodeIdentifier, result, messages });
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

// Issues, which a serial run prints before the "failed" line of their test. A parallel run doesn't print them.
// Example output:
// "✘ Test adds() recorded an issue at MathTests.swift:9:5: Expectation failed: 2 * 2 == 5"
// "✘ Test "Adds numbers" recorded an issue with 1 argument value → 2 at MathTests.swift:9:5: Expectation failed: value == 1"
// {symbol} Test {functionOrDisplayName} recorded an issue[ with {arguments}] at {fileName}:{lineNumber}:{column}: {errorMessage}
const ISSUE_REGEXP = /^\P{L}* Test (?:"(.*?)"|(\S+)) recorded an issue (?:with .*? )?at (.+?):(\d+):\d+: (.*)/u;

type Issue = { fileName: string; line: number; text: string };

/**
 * Follow the output of an `xcodebuild` test run for the tests of Swift Testing, and report each one's result to
 * VS Code.
 *
 * A serial run's output names a test without its suite and target, and a parallel run's without its target and
 * its failures. So a result is reported as it comes when it can only be about one test, and the rest once the
 * result bundle is there.
 */
export class SwiftTestReporter {
  private readonly run: vscode.TestRun;
  private readonly items: SwiftTestItem[];
  /** By function name, and by display name. */
  private readonly testsByName = new Map<string, SwiftTestItem[]>();
  private readonly startedItems = new Set<vscode.TestItem>();
  private readonly results = new Map<vscode.TestItem, Result>();
  /** What the output said of tests that share a name. */
  private readonly ambiguousResults: { candidates: SwiftTestItem[]; result: Result }[] = [];
  /** By the name that the output has for the test. */
  private readonly issues = new Map<string, Issue[]>();

  constructor(options: { run: vscode.TestRun; items: SwiftTestItem[] }) {
    this.run = options.run;
    this.items = options.items;
    for (const test of options.items.filter(({ isTest }) => isTest)) {
      // The label is the display name, if there is one
      for (const name of new Set([test.path.at(-1) ?? "", test.item.label])) {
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

    const issue = line.trim().match(ISSUE_REGEXP);
    if (issue) {
      const [, displayName, functionName, fileName, lineNumber, text] = issue;
      const name = displayName ?? functionName;
      const found = { fileName, line: Number.parseInt(lineNumber, 10) - 1, text };
      this.issues.set(name, [...(this.issues.get(name) ?? []), found]);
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
    if (candidates.length !== 1) {
      if (status !== "started") {
        this.ambiguousResults.push({ candidates, result: status });
      }
      return;
    }

    const [test] = candidates;
    if (status === "started") {
      this.startedItems.add(test.item);
      this.run.started(test.item);
    } else if (status !== "failed") {
      this.report(test, status, []);
    } else if (this.getIssues(test).length > 0) {
      const texts = this.getIssues(test).map(({ text }) => text);
      this.report(test, status, texts);
    }
  }

  private getIssues(test: SwiftTestItem): Issue[] {
    return this.issues.get(test.item.label) ?? this.issues.get(test.path.at(-1) ?? "") ?? [];
  }

  private report(test: SwiftTestItem, result: Result, texts: string[]): void {
    const { item } = test;
    if (this.results.get(item) === result) {
      return;
    }
    this.results.set(item, result);
    if (result === "passed") {
      this.run.passed(item);
    } else if (result === "skipped") {
      this.run.skipped(item);
    } else {
      const issues = [...this.getIssues(test)];
      const messages = texts.map((text) => this.createMessage(item, text, issues));
      this.run.failed(item, messages.length > 0 ? messages : new vscode.TestMessage("Test failed."));
    }
  }

  /**
   * The message for a failure, where the output said it happened. Takes that out of `issues`.
   */
  private createMessage(item: vscode.TestItem, text: string, issues: Issue[]): vscode.TestMessage {
    const message = new vscode.TestMessage(text);
    const [firstLine] = text.split("\n");
    const index = issues.findIndex((issue) => issue.text === firstLine || firstLine.endsWith(`: ${issue.text}`));
    if (index !== -1) {
      const [issue] = issues.splice(index, 1);
      // The output has only the name of the file
      const uri = [item, ...this.items.map((other) => other.item)].find(
        (other) => other.uri && path.basename(other.uri.fsPath) === issue.fileName,
      )?.uri;
      if (uri) {
        message.location = new vscode.Location(uri, new vscode.Position(issue.line, 0));
      }
    }
    return message;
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
    const unlisted = new Map<SwiftTestItem, string[]>();

    for (const { target, identifier, result, messages } of results ?? []) {
      const test = itemsByPath.get(`${target}/${identifier}`);
      if (test) {
        this.report(test, result, messages);
      } else if (result === "failed") {
        // The suite or the target stands in for a test that isn't listed
        let parentPath = `${target}/${identifier}`;
        while (parentPath.includes("/") && !itemsByPath.has(parentPath)) {
          parentPath = parentPath.slice(0, parentPath.lastIndexOf("/"));
        }
        const parent = itemsByPath.get(parentPath);
        if (parent) {
          unlisted.set(parent, [...(unlisted.get(parent) ?? []), `${identifier} failed.`, ...messages]);
        }
      }
    }
    for (const [parent, messages] of unlisted) {
      this.report(parent, "failed", messages);
    }

    if (!results) {
      // Without the bundle, a failure counts for every test it can be about
      const byFailure = this.ambiguousResults.toSorted(
        (a, b) => Number(b.result === "failed") - Number(a.result === "failed"),
      );
      for (const { candidates, result } of byFailure) {
        for (const test of candidates) {
          if (!this.results.has(test.item)) {
            const texts = this.getIssues(test).map(({ text }) => text);
            this.report(test, result, texts);
          }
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
