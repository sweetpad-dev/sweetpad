import * as sweetpadLib from "@sweetpad/native";
import * as vscode from "vscode";

import { type BundleTest, type TestFailure, createTestMessage } from "./result-bundle.js";

/**
 * A test class in a run, with the methods of it that are to run.
 */
export type TestRunClass = {
  item: vscode.TestItem;
  name: string;
  /** The target it belongs to, undefined when SweetPad doesn't know it. */
  target: string | undefined;
  methods: Map<string, vscode.TestItem>;
};

/**
 * The module a target's classes are in, unless the target names it otherwise: its name, with everything that
 * can't be in an identifier replaced.
 */
function getModuleName(target: string): string {
  return target.replaceAll(/[^\p{L}\p{N}_]/gu, "_").replace(/^\p{N}/u, "_");
}

/**
 * What `xcodebuild` calls a test class: its name, or the mangled one the Objective-C runtime has for a class
 * nested in other types, such as `_TtCO8AppTests5Outer10InnerTests` for `Outer.InnerTests`.
 */
export function getRuntimeClassName(options: {
  target: string;
  name: string;
  enclosingTypes: sweetpadLib.SwiftEnclosingType[];
}): string {
  const { target, name, enclosingTypes } = options;
  if (enclosingTypes.length === 0) {
    return name;
  }
  const kinds = enclosingTypes.map(({ kind }) => ({ class: "C", struct: "V", enum: "O" })[kind]).toReversed();
  const names = [getModuleName(target), ...enclosingTypes.map((type) => type.name), name];
  return `_TtC${kinds.join("")}${names.map((part) => `${part.length}${part}`).join("")}`;
}

/**
 * The module and the name without enclosing types of a class in the output
 */
function parseClassName(marker: { module?: string; className: string }): { module?: string; name: string } {
  const mangled = marker.className.match(/^_Tt[COV]+(\d.*)/)?.[1];
  if (mangled === undefined) {
    return { module: marker.module, name: marker.className.slice(marker.className.lastIndexOf(".") + 1) };
  }

  const names: string[] = [];
  let rest = mangled;
  while (rest !== "") {
    // `P` is in front of the file's own identifier, which comes with a private type
    const length = rest.match(/^P?(\d+)/);
    if (!length) {
      break;
    }
    const end = length[0].length + Number.parseInt(length[1], 10);
    names.push(rest.slice(length[0].length, end));
    rest = rest.slice(end);
  }
  return { module: names[0], name: names.at(-1) ?? marker.className };
}

/**
 * The classes among `classes` that a test in the output can be of. There are several when they share a name and
 * the output doesn't say which target it is about.
 */
export function findRunClasses(
  classes: TestRunClass[],
  marker: { module?: string; className: string },
): TestRunClass[] {
  const { module, name } = parseClassName(marker);
  const found = classes.filter((testClass) => testClass.name === name);
  const inModule = found.filter(({ target }) => target !== undefined && getModuleName(target) === module);
  return inModule.length > 0 ? inModule : found;
}

/**
 * How long a test took by the line of the output that ends it, in milliseconds
 */
export function getDuration(marker: sweetpadLib.TestCaseMarker): number | undefined {
  return typeof marker.seconds === "number" ? marker.seconds * 1000 : undefined;
}

// Assertion failures, printed before the "failed" line of their test. A parallel run doesn't print them.
// Example output:
// "/Users/username/Projects/ControlRoom/ControlRoomTests/SimCtlSubCommandsTests.swift:10: error: -[ControlRoomTests.SimCtlSubCommandsTests testDeleteUnavailable] : failed: caught "NSInternalInconsistencyException", "Failed to delete unavailable device with UDID '00000000-0000-0000-0000-000000000000'."
// "/Users/hyzyla/Developer/sweetpad-examples/ControlRoom/ControlRoomTests/Controllers/SimCtl+SubCommandsTests.swift:76: error: -[ControlRoomTests.SimCtlSubCommandsTests testDefaultsForApp] : XCTAssertEqual failed: ("1") is not equal to ("2")"
// {filePath}:{lineNumber}: error: -[{moduleAndClassName} {methodName}] : {errorMessage}
const INLINE_ERROR_REGEXP = /^(.*?):(\d+): error: -\[(\S+ \S+)\] : (.*)/;

// Why the process of a serial run crashed. Neither a parallel run's output nor the result bundle has it.
// "AppTests/CrashTests.swift:7: Fatal error: Index out of range"
const CRASH_REGEXP = /^(?:(.+):(\d+): )?(Fatal error: .*)/;

// Why `xcodebuild` ran no tests, or stopped halfway. The reason can go on for a few lines, up to an empty one.
// Example output:
// "xcodebuild: error: Failed to build project App with scheme App.: Cannot test target “AppTests” on “My Mac”: ..."
// "Testing failed:"
const RUN_ERROR_REGEXP = /^(xcodebuild: error: |Testing failed:)/;

/**
 * Follow the output of an `xcodebuild` test run and report each test's result to VS Code.
 *
 * Classes and targets get no result of their own: VS Code works it out from the tests inside.
 */
export class TestRunReporter {
  private readonly run: vscode.TestRun;
  private readonly classes: TestRunClass[];
  /** Assertion failures of the tests that haven't ended yet. */
  private readonly messages = new Map<string, vscode.TestMessage[]>();
  private readonly startedItems = new Set<vscode.TestItem>();
  private readonly finishedItems = new Set<vscode.TestItem>();
  private readonly failedItems = new Set<vscode.TestItem>();
  /** Failed tests the output gave no reason for, which leaves it to the result bundle. */
  private readonly unexplainedFailures = new Map<
    vscode.TestItem,
    { testClass: TestRunClass; name: string; duration: number | undefined }[]
  >();
  /** Why the process crashed, by the test that had started last. */
  private readonly crashes = new Map<vscode.TestItem, TestFailure>();
  private lastStartedItem: vscode.TestItem | undefined;
  private readonly seenTargets = new Set<string | undefined>();
  private readonly errorLines: string[] = [];
  private isReadingError = false;

  constructor(options: { run: vscode.TestRun; classes: TestRunClass[] }) {
    this.run = options.run;
    this.classes = options.classes;
  }

  /**
   * Read one line of the output
   */
  readLine(rawLine: string): void {
    const line = rawLine.trim();

    const marker = line.startsWith("Test ") ? sweetpadLib.testCaseMarker(line) : null;
    if (marker?.className) {
      // A name with parentheses is a Swift Testing function, and its suite can share its name with a class
      if (!marker.name.endsWith(")")) {
        this.report({ ...marker, className: marker.className, duration: getDuration(marker) });
      }
      return;
    }

    const inlineError = line.match(INLINE_ERROR_REGEXP);
    if (inlineError) {
      const [, filePath, lineNumber, testId, errorMessage] = inlineError;
      const message = new vscode.TestMessage(errorMessage);
      message.location = new vscode.Location(
        vscode.Uri.file(filePath),
        new vscode.Position(Number.parseInt(lineNumber, 10) - 1, 0),
      );
      this.messages.set(testId, [...(this.messages.get(testId) ?? []), message]);
      return;
    }

    const crash = line.match(CRASH_REGEXP);
    if (crash && this.lastStartedItem) {
      const [, file, lineNumber, text] = crash;
      const location = file === undefined ? undefined : { file, line: Number.parseInt(lineNumber, 10) - 1 };
      this.crashes.set(this.lastStartedItem, { text, location });
      return;
    }

    if (RUN_ERROR_REGEXP.test(line)) {
      this.isReadingError = true;
    } else if (line === "") {
      this.isReadingError = false;
    }
    if (this.isReadingError) {
      this.errorLines.push(line);
    }
  }

  private report(marker: {
    status: sweetpadLib.TestCaseMarker["status"];
    module?: string;
    className: string;
    name: string;
    duration: number | undefined;
  }): void {
    const { status, className, name, duration } = marker;

    const candidates = findRunClasses(this.classes, marker);

    const testId = `${marker.module === undefined ? "" : `${marker.module}.`}${className} ${name}`;
    const messages = this.messages.get(testId) ?? [];
    if (status !== "started") {
      this.messages.delete(testId);
    }

    for (const testClass of candidates) {
      this.seenTargets.add(testClass.target);

      const item = testClass.methods.get(name);
      if (!item) {
        this.reportUnlisted({ testClass, name, status, messages });
      } else if (status === "started") {
        this.startedItems.add(item);
        this.lastStartedItem = item;
        this.run.started(item);
      } else if (status === "failed") {
        this.finishedItems.add(item);
        this.failedItems.add(item);
        this.run.failed(item, messages, duration);
        if (messages.length === 0) {
          this.unexplainedFailures.set(item, [{ testClass, name, duration }]);
        }
      } else if (candidates.length > 1 && this.failedItems.has(item)) {
        // The output doesn't say whose test this is, and the one of the same name has failed
      } else if (status === "passed") {
        this.finishedItems.add(item);
        this.failedItems.delete(item);
        this.unexplainedFailures.delete(item);
        this.run.passed(item, duration);
      } else {
        this.finishedItems.add(item);
        this.run.skipped(item);
      }
    }
  }

  /**
   * A test that isn't listed under its class, such as one it inherits from a class in another module. The class itself
   * stands in for it.
   */
  private reportUnlisted(options: {
    testClass: TestRunClass;
    name: string;
    status: sweetpadLib.TestCaseMarker["status"];
    messages: vscode.TestMessage[];
  }): void {
    const { testClass, name, status, messages } = options;
    if (status === "failed") {
      this.finishedItems.add(testClass.item);
      this.failedItems.add(testClass.item);
      this.run.failed(testClass.item, [new vscode.TestMessage(`${name} failed.`), ...messages]);
      if (messages.length === 0) {
        const others = this.unexplainedFailures.get(testClass.item) ?? [];
        this.unexplainedFailures.set(testClass.item, [...others, { testClass, name, duration: undefined }]);
      }
    } else if (status === "passed" && testClass.methods.size === 0 && !this.failedItems.has(testClass.item)) {
      this.finishedItems.add(testClass.item);
      this.run.passed(testClass.item);
    }
  }

  hasFailures(): boolean {
    return this.failedItems.size > 0;
  }

  /**
   * The reason `xcodebuild` gave for not running the tests
   */
  getError(): string | undefined {
    return this.errorLines.length > 0 ? this.errorLines.join("\n") : undefined;
  }

  /**
   * Whether the output left something open that the result bundle may know
   */
  needsResults(): boolean {
    return (
      this.unexplainedFailures.size > 0 ||
      this.classes.some(({ methods }) => [...methods.values()].some((item) => !this.finishedItems.has(item)))
    );
  }

  /**
   * Settle what the output left open, from `results` of the result bundle when there are any. `isEverything` is
   * a run of whatever the scheme has, in which a target that never came up is one the scheme leaves out.
   */
  end(options: { results: BundleTest[] | undefined; isCancelled: boolean; isEverything: boolean }): void {
    const resultsByName = new Map<string, BundleTest[]>();
    for (const result of options.results ?? []) {
      const separator = result.identifier.lastIndexOf("/");
      if (result.framework !== "Swift Testing" && separator !== -1) {
        const { name } = parseClassName({ className: result.identifier.slice(0, separator).replaceAll("/", ".") });
        const key = `${name}/${result.identifier.slice(separator + 1).replace(/\(\)$/, "")}`;
        resultsByName.set(key, [...(resultsByName.get(key) ?? []), result]);
      }
    }
    const findResult = (testClass: TestRunClass, method: string): BundleTest | undefined => {
      const results = (resultsByName.get(`${testClass.name}/${method}`) ?? []).filter(
        ({ target }) => testClass.target === undefined || testClass.target === target,
      );
      // Classes nested in different types can have the same name
      return results.find(({ result }) => result === "failed") ?? results[0];
    };

    for (const [item, failures] of this.unexplainedFailures) {
      for (const { testClass, name, duration } of failures) {
        const messages = findResult(testClass, name)?.failures.map((failure) => createTestMessage(failure, item)) ?? [];
        // VS Code adds them to the messages it has
        this.run.failed(item, messages.length > 0 ? messages : new vscode.TestMessage("Test failed."), duration);
      }
    }

    for (const testClass of this.classes) {
      if (options.isEverything && !this.seenTargets.has(testClass.target)) {
        continue;
      }
      if (testClass.methods.size === 0) {
        this.settle(testClass.item, undefined, options);
      }
      for (const [name, item] of testClass.methods) {
        this.settle(item, findResult(testClass, name), options);
      }
    }
  }

  private settle(item: vscode.TestItem, result: BundleTest | undefined, options: { isCancelled: boolean }): void {
    if (this.finishedItems.has(item)) {
      return;
    }
    if (result?.result === "passed") {
      this.run.passed(item, result.duration);
    } else if (result?.result === "skipped") {
      this.run.skipped(item);
    } else if (result?.result === "failed" || (this.startedItems.has(item) && !options.isCancelled)) {
      this.failedItems.add(item);
      this.run.failed(item, this.getUnfinishedMessages(item, result), result?.duration);
    } else {
      this.run.skipped(item);
    }
  }

  /** Why a test failed that the output doesn't say the end of. */
  private getUnfinishedMessages(item: vscode.TestItem, result: BundleTest | undefined): vscode.TestMessage[] {
    const crash = this.crashes.get(item);
    if (crash) {
      return [createTestMessage(crash, item)];
    }
    const messages = result?.failures.map((failure) => createTestMessage(failure, item)) ?? [];
    return this.startedItems.has(item)
      ? [new vscode.TestMessage("The test didn't finish. It may have crashed."), ...messages]
      : messages;
  }
}
