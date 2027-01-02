import * as sweetpadLib from "@sweetpad/native";
import * as vscode from "vscode";

import {
  type BundleArgument,
  type BundleTest,
  type TestFailure,
  type TestResult,
  createTestMessage,
  getAllFailures,
} from "./result-bundle.js";
import { getDuration } from "./test-run.js";

/**
 * What Swift Testing runs: a test, or the suite or target it is in.
 */
export type SwiftTestItem = {
  item: vscode.TestItem;
  target: string;
  /** Its name, after the suites it is in, outermost first. Empty for a target. */
  path: string[];
  isTest: boolean;
  /** The items of the arguments to run the test with. Undefined when it runs with all it has, known or not. */
  argumentItems: vscode.TestItem[] | undefined;
};

/**
 * Lists the arguments a test ran with under its item, and returns their items in the same order. `isComplete` is
 * whether these are all it has.
 */
export type ListArguments = (
  test: SwiftTestItem,
  testArguments: BundleArgument[],
  isComplete: boolean,
) => vscode.TestItem[];

// An issue fails its test. When a test is repeated, a serial run says no more than that of a repetition that failed.
// "✘ Test adds() recorded an issue at MathTests.swift:9:5: Expectation failed: 1 == 2"
// "✘ Test "Adds numbers" recorded an issue with 1 argument value → 2 at MathTests.swift:9:5: Expectation failed: value == 1"
export const ISSUE_REGEXP = / Test (?:"(.*?)"|(\S+)) recorded an issue /;

// The test process is gone, and another one runs what is left.
// "Restarting after unexpected exit, crash, or test timeout; summary will include totals from previous launches."
export const RESTART_REGEXP = /^\s*Restarting after unexpected exit, crash, or test timeout/;

const MISSING_ARGUMENT_MESSAGE =
  "The test didn't run with this argument. Run the whole test to list the arguments it has now.";

/**
 * What the output can call a test: its function, or its display name
 */
export function getTestNames(test: SwiftTestItem): string[] {
  const functionName = test.path.at(-1) ?? "";
  // The label is the display name, if there is one. A raw identifier counts as one in a serial run.
  const rawName = functionName.match(/^`(.*)`\(/)?.[1] ?? functionName;
  return [...new Set([functionName, rawName, test.item.label])];
}

/** Of `arguments`, there are only those the test is known to have run with. */
type ResultDetails = Pick<BundleTest, "failures" | "duration" | "arguments">;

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
  private readonly listArguments: ListArguments;
  /** By function name, and by display name. */
  private readonly testsByName = new Map<string, SwiftTestItem[]>();
  private readonly startedItems = new Set<vscode.TestItem>();
  private readonly results = new Map<vscode.TestItem, TestResult>();
  /** What the output said that is up to the result bundle. */
  private readonly unsettledResults: { candidates: SwiftTestItem[]; result: TestResult }[] = [];
  /** Tests that failed at least once. They can run again and pass, and the result bundle knows what that makes. */
  private readonly failedItems = new Set<vscode.TestItem>();
  /** How many tests of a name that several share have started and not ended, by what the output calls them. */
  private readonly sharedNames = new Map<string, { candidates: SwiftTestItem[]; running: number }>();

  /**
   * How often each test started and passed, with all of its arguments. Overloads are one test here. A test that a
   * crash cut short may be what crashed, so passing with the rest of its arguments afterwards doesn't even this out.
   */
  private readonly serialCounts = new Map<vscode.TestItem, { started: number; passed: number }>();
  /** Tests that were done when another one crashed. The result bundle can blame the crash on them. */
  private readonly passedBeforeCrash = new Set<vscode.TestItem>();
  private hasCrashed = false;

  constructor(options: { run: vscode.TestRun; items: SwiftTestItem[]; listArguments: ListArguments }) {
    this.run = options.run;
    this.listArguments = options.listArguments;
    this.items = options.items;
    for (const test of options.items.filter(({ isTest }) => isTest)) {
      for (const name of getTestNames(test)) {
        this.testsByName.set(name, [...(this.testsByName.get(name) ?? []), test]);
      }
    }
  }

  /**
   * Read one line of the output
   */
  readLine(line: string): void {
    if (RESTART_REGEXP.test(line)) {
      this.hasCrashed = true;
      for (const [item, { started, passed }] of this.serialCounts) {
        if (passed > 0 && passed === started && !this.failedItems.has(item)) {
          this.passedBeforeCrash.add(item);
        }
      }
      return;
    }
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
    if (item) {
      const counts = this.serialCounts.get(item) ?? { started: 0, passed: 0 };
      this.serialCounts.set(item, counts);
      counts.started += status === "started" ? 1 : 0;
      counts.passed += status === "passed" ? 1 : 0;
    }
    if (status === "started") {
      // After a crash, the tests that had ended start again too
      if (item && !this.results.has(item)) {
        this.startedItems.add(item);
        for (const started of candidates[0].argumentItems ?? [item]) {
          this.run.started(started);
        }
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
      this.report(candidates[0], status, { failures: [], duration: getDuration(marker), arguments: [] });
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

  private report(test: SwiftTestItem, result: TestResult, details: ResultDetails): void {
    const { failures, duration, arguments: testArguments } = details;
    this.results.set(test.item, result);

    const argumentItems = testArguments.length > 0 ? this.listArguments(test, testArguments, !this.hasCrashed) : [];
    if (!test.argumentItems) {
      const hasReason = testArguments.some((argument) => argument.result === "failed");
      this.reportItem(test.item, result, { failures, duration, hasReason });
      this.skipArguments(test, argumentItems);
    } else if (testArguments.length === 0) {
      for (const item of test.argumentItems) {
        this.reportItem(item, result, { failures, duration, hasReason: false });
      }
    }
    for (const [i, argument] of testArguments.entries()) {
      // What went wrong outside of any argument has no other place when the test itself isn't part of the run
      const ownFailures = test.argumentItems && result === "failed" ? failures : [];
      this.reportItem(argumentItems[i], ownFailures.length > 0 ? "failed" : argument.result, {
        failures: [...ownFailures, ...argument.failures],
        duration: argument.duration,
        hasReason: false,
      });
    }
    if (test.argumentItems && testArguments.length > 0) {
      this.reportMissing(test.argumentItems.filter((item) => !argumentItems.includes(item)));
    }
  }

  /** `xcodebuild` says nothing about an argument that the test doesn't have anymore. */
  private reportMissing(items: vscode.TestItem[]): void {
    for (const item of items) {
      this.run.errored(item, new vscode.TestMessage(MISSING_ARGUMENT_MESSAGE));
    }
  }

  /** Arguments listed by an earlier run that this one says nothing about must not keep their old results. */
  private skipArguments(test: SwiftTestItem, reported: vscode.TestItem[]): void {
    for (const [, item] of test.isTest ? test.item.children : []) {
      if (!reported.includes(item)) {
        this.run.skipped(item);
      }
    }
  }

  private reportItem(
    item: vscode.TestItem,
    result: TestResult,
    details: {
      failures: TestFailure[];
      duration: number | undefined;
      /** Whether something else already says why it failed. */
      hasReason: boolean;
    },
  ): void {
    const { failures, duration, hasReason } = details;
    if (result === "passed") {
      this.run.passed(item, duration);
    } else if (result === "skipped") {
      this.run.skipped(item);
    } else {
      const messages = failures.map((failure) => createTestMessage(failure, item));
      const isExplained = messages.length > 0 || hasReason;
      this.run.failed(item, isExplained ? messages : new vscode.TestMessage("Test failed."), duration);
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
    const swiftResults = (results ?? []).filter(({ framework }) => framework !== "XCTest");
    const unlisted = new Map<SwiftTestItem, TestFailure[]>();

    for (const bundleTest of swiftResults) {
      const { target, identifier, result, framework } = bundleTest;
      const tests = itemsByPath.get(`${target}/${identifier}`);
      if (tests) {
        // After a crash, the bundle can have tests that passed as crashed, or not at all
        for (const test of tests.filter(({ item }) => !this.results.has(item))) {
          if (this.passedBeforeCrash.has(test.item)) {
            const passed = bundleTest.arguments.map((argument) => ({ ...argument, result: "passed" as const }));
            this.report(test, "passed", { ...bundleTest, arguments: passed });
          } else {
            this.report(test, result, bundleTest);
          }
        }
      } else if (result === "failed" && (framework !== undefined || !identifier.endsWith(")"))) {
        // The suite or the target stands in for a test that isn't listed
        let parentPath = `${target}/${identifier}`;
        while (parentPath.includes("/") && !itemsByPath.has(parentPath)) {
          parentPath = parentPath.slice(0, parentPath.lastIndexOf("/"));
        }
        const text = identifier.endsWith(")") ? `${identifier} failed.` : identifier;
        for (const parent of itemsByPath.get(parentPath) ?? []) {
          unlisted.set(parent, [
            ...(unlisted.get(parent) ?? []),
            { text, location: undefined },
            ...getAllFailures(bundleTest),
          ]);
        }
      }
    }
    for (const [parent, failures] of unlisted) {
      this.report(parent, "failed", { failures, duration: undefined, arguments: [] });
    }

    // A test also passes without the arguments to run it with, when it doesn't have them anymore.
    const isWithoutArguments = (test: SwiftTestItem) =>
      test.argumentItems !== undefined &&
      results !== undefined &&
      !this.hasCrashed &&
      !this.results.has(test.item) &&
      !this.failedItems.has(test.item) &&
      this.unsettledResults.some(({ candidates, result }) => result === "passed" && candidates.includes(test));
    const withoutArguments = isCancelled ? [] : this.items.filter(isWithoutArguments);
    for (const test of withoutArguments) {
      this.results.set(test.item, "skipped");
      this.reportMissing(test.argumentItems ?? []);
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
          this.report(test, result, { failures: [], duration: undefined, arguments: [] });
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
        const failure = { text: "The test didn't finish. It may have crashed.", location: undefined };
        this.report(test, "failed", { failures: [failure], duration: undefined, arguments: [] });
      } else if (test.argumentItems && results && !isCancelled) {
        this.reportMissing(test.argumentItems);
      } else {
        for (const skipped of test.argumentItems ?? [item]) {
          this.run.skipped(skipped);
        }
        if (!test.argumentItems) {
          this.skipArguments(test, []);
        }
      }
    }
  }
}
